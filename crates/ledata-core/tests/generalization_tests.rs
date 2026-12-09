//! 方向与定位泛化（方案 P0.5）。
//! 同一份逻辑数据用不同的块布局 × 记录方向、光谱轴向、文件组织形式存放，解析结果必须相同。
//! 这些格式没有内置配置，测试直接把配置交给引擎。

mod common;

use std::path::{Path, PathBuf};

use common::*;
use ledata_core::engine::{self, DirEntry, FileContext};
use ledata_core::format::FormatConfig;
use ledata_core::Chip;

// ---------- 工具 ----------

type Json = serde_json::Value;

/// 用给定配置解析一个文件；Err 的文案只是给测试定位用
fn parse_with(config: &Json, path: &Path) -> Result<(Chip, Option<String>), String> {
    let config = FormatConfig::parse(&config.to_string()).unwrap_or_else(|e| panic!("测试配置不合法：{e}"));
    let parent = path.parent().unwrap();
    let mut dir: Vec<DirEntry> = std::fs::read_dir(parent)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| DirEntry { path: entry.path(), file_name: entry.file_name().to_string_lossy().into_owned() })
        .collect();
    dir.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
    let ctx = FileContext { path, file_name: file_name.clone(), stem: engine::stem_of(&file_name), dir: &dir };
    engine::parse(&ctx, std::slice::from_ref(&config)).map_err(|_| "配置不适用或数据不合该格式".to_string())
}

/// 基础配置：电子表格、行块布局、记录沿行、按下标定位字段、无光谱。
/// 每个数据块 = [名称, U, J, 亮度, EQE]，名称去掉前 4 个字符、取第 1 个字符作编号。
fn base_config() -> Json {
    serde_json::json!({
        "name": "t",
        "files": { "include": ["*.xlsx"] },
        "reader": { "kind": "spreadsheet" },
        "chip_name": { "source": "file_stem" },
        "performance": {
            "layout": { "type": "row_bands", "separator": { "type": "blank_line" } },
            "header": { "offset": 0, "size": 1 },
            "fields": { "locator": "by_index", "u": 1, "j": 2, "luminance": 3, "eqe": 4 },
            "transforms": ["clamp_nonneg", "eqe_gated_by_luminance"],
            "device_name": { "source": "block_first_cell", "strip_chars": 4, "template": "S{text}@{chip}" },
            "site_number": { "from": "rest_char", "index": 0 }
        },
        "device_slots": { "count": 8, "mapping": "site_minus_1", "tags": "letters" }
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Val {
    Text(&'static str),
    Num(f64),
}

use Val::{Num as N, Text as T};

type Sheet = Vec<Vec<Option<Val>>>;

fn transpose(sheet: &Sheet) -> Sheet {
    let width = sheet.first().map_or(0, |row| row.len());
    (0..width).map(|c| (0..sheet.len()).map(|r| sheet[r][c]).collect()).collect()
}

fn write_sheet(dir: &Path, chip: &str, sheet: &Sheet) -> PathBuf {
    let path = dir.join(format!("{chip}.xlsx"));
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    for (r, row) in sheet.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            match cell {
                None => {}
                Some(T(text)) => {
                    ws.write_string(r as u32, c as u16, *text).unwrap();
                }
                Some(N(value)) => {
                    ws.write_number(r as u32, c as u16, *value).unwrap();
                }
            }
        }
    }
    wb.save(&path).unwrap();
    path
}

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap()
}

// 两个器件 × 3 个电压点。首点负值与零亮度用来走一遍变换，末点电压下跌用来走一遍截断
fn label(d: usize) -> Option<Val> {
    Some(T(match d {
        1 => "Site1",
        _ => "Site2",
    }))
}

fn record(d: usize, i: usize) -> Vec<Option<Val>> {
    let factor = d as f64;
    vec![
        label(d),
        Some(N([0.0, 1.0, 2.0][i])),
        Some(N(if i == 0 { -0.5 } else { 0.1 * factor })),
        Some(N(if i == 0 { 0.0 } else { 10.0 * factor + i as f64 })),
        Some(N(if i == 0 { -3.0 } else { 5.0 + i as f64 })),
    ]
}

fn titles() -> Vec<Option<Val>> {
    [T("Site"), T("V"), T("J"), T("L"), T("E")].into_iter().map(Some).collect()
}

fn expected_chip() -> Chip {
    let device = |name: &str, factor: f64| ledata_core::DeviceData {
        name: name.into(),
        is_vis: true,
        u: vec![0.0, 1.0, 2.0],
        j: vec![0.0, 0.1 * factor, 0.1 * factor],
        luminance: vec![0.0, 10.0 * factor + 1.0, 10.0 * factor + 2.0],
        eqe: vec![0.0, 6.0, 7.0],
        wavelength: Vec::new(),
        spectra: vec![Vec::new(); 3],
        max_j: 0.1 * factor,
        max_lumi: 10.0 * factor + 2.0,
        max_eqe: 7.0,
        valid_eqe: 7.0,
        leak_j: 0.0,
    };
    let mut devices: Vec<Option<ledata_core::DeviceData>> = vec![None; 8];
    devices[0] = Some(device("S1@c1", 1.0));
    devices[1] = Some(device("S2@c1", 2.0));
    Chip { name: "c1".into(), devices }
}

// ---------- P4 记录方向 × P2 块布局：4 种组合 ----------

/// 器件上下堆叠，一条记录占一行（现有新格式的形态）
fn stacked() -> Sheet {
    let mut sheet = vec![titles()];
    for d in 1..=2 {
        if d == 2 {
            sheet.push(vec![None; 5]);
        }
        for i in 0..3 {
            sheet.push(record(d, i));
        }
    }
    sheet
}

/// 器件左右并排，每个列块 = [名称, U, J, 亮度, EQE]
fn side_by_side() -> Sheet {
    let mut sheet = vec![titles().into_iter().chain(titles()).collect()];
    for i in 0..3 {
        let mut row = Vec::new();
        for d in 1..=2 {
            row.extend(record(d, i));
        }
        sheet.push(row);
    }
    sheet
}

#[test]
fn block_layout_and_record_axis_combinations() {
    let dir = unique_temp_dir("p05_axes");
    // （物理形态, 块布局, 记录方向）
    let cases: [(&str, Sheet, Json, &str); 4] = [
        ("stacked_rows", stacked(), serde_json::json!({ "type": "row_bands", "separator": { "type": "blank_line" } }), "along_rows"),
        ("side_by_side_rows", side_by_side(), serde_json::json!({ "type": "column_bands", "band_width": 5 }), "along_rows"),
        // 横向记录：把上面两种形态整体转置，一条记录占一列
        ("stacked_columns", transpose(&stacked()), serde_json::json!({ "type": "row_bands", "separator": { "type": "blank_line" } }), "along_columns"),
        ("side_by_side_columns", transpose(&side_by_side()), serde_json::json!({ "type": "column_bands", "band_width": 5 }), "along_columns"),
    ];
    let expected = json(&expected_chip());
    for (name, sheet, layout, axis) in &cases {
        let sub = dir.join(name);
        std::fs::create_dir_all(&sub).unwrap();
        let path = write_sheet(&sub, "c1", sheet);
        let mut config = base_config();
        config["performance"]["layout"] = layout.clone();
        config["performance"]["record_axis"] = serde_json::json!(axis);
        let (chip, warning) = parse_with(&config, &path).unwrap_or_else(|e| panic!("{name}：{e}"));
        assert_eq!(warning, None, "{name}");
        assert_eq!(json(&chip), expected, "{name}");
    }
    std::fs::remove_dir_all(&dir).ok();
}
