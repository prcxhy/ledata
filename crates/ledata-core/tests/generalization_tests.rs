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

fn write_cells(ws: &mut rust_xlsxwriter::Worksheet, sheet: &Sheet) {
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
}

fn write_sheet(dir: &Path, chip: &str, sheet: &Sheet) -> PathBuf {
    write_workbook(dir, chip, &[("Sheet1", sheet)])
}

fn write_workbook(dir: &Path, chip: &str, sheets: &[(&str, &Sheet)]) -> PathBuf {
    let path = dir.join(format!("{chip}.xlsx"));
    let mut wb = rust_xlsxwriter::Workbook::new();
    for (name, sheet) in sheets {
        let ws = wb.add_worksheet();
        ws.set_name(*name).unwrap();
        write_cells(ws, sheet);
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

// ---------- S3 光谱轴向 × S1 容器 × S4 器件切分 ----------

const WAVELENGTH: [f64; 4] = [400.0, 410.0, 420.0, 430.0];

/// 强度：器件、电压点、波长点各贡献一个数位，便于发现串位
fn intensity(d: usize, v: usize, w: usize) -> f64 {
    (d * 100 + v * 10 + w) as f64
}

/// 一个器件的光谱，行 = 电压点、列 = 波长
fn spectra_of(d: usize) -> Vec<Vec<f64>> {
    (0..3).map(|v| (0..4).map(|w| intensity(d, v, w)).collect()).collect()
}

fn row_of(label: &'static str, values: &[f64]) -> Vec<Option<Val>> {
    std::iter::once(Some(T(label))).chain(values.iter().map(|v| Some(N(*v)))).collect()
}

/// 行 = 电压点：首行是波长轴
fn voltage_sheet(d: usize) -> Sheet {
    let mut sheet = vec![row_of("WL", &WAVELENGTH)];
    for v in 0..3 {
        sheet.push(row_of("V", &(0..4).map(|w| intensity(d, v, w)).collect::<Vec<_>>()));
    }
    sheet
}

/// 行 = 波长点：首行是表头，其后每行 = 波长 + 各电压点的强度（与旧格式光谱 sheet 同形）
fn wavelength_sheet(d: usize) -> Sheet {
    let mut sheet = vec![row_of("WL", &[0.0; 3])];
    for (w, wavelength) in WAVELENGTH.iter().enumerate() {
        let mut row = vec![Some(N(*wavelength))];
        row.extend((0..3).map(|v| Some(N(intensity(d, v, w)))));
        sheet.push(row);
    }
    sheet
}

fn external_container() -> Json {
    serde_json::json!({ "kind": "external_file", "reader": { "kind": "text", "delimiter": "," } })
}

fn spectra_config(axis: &str, split: Json, coordinate: Json) -> Json {
    let mut config = base_config();
    config["spectra"] = serde_json::json!({
        "container": external_container(),
        "locate": { "strategy": "name_pattern", "stem_glob": "*spc" },
        "axis": axis,
        "device_split": split,
        "coordinate": coordinate
    });
    config
}

/// 行 = 电压点的文本：首行波长轴，其后每行一个电压点（现有新格式的形态）
fn voltage_csv() -> String {
    let mut text = String::from("Site,V,400,410,420,430");
    for d in 0..2 {
        for v in 0..3 {
            text += &format!("\nSite{},{},", d + 1, v);
            text += &(0..4).map(|w| intensity(d, v, w).to_string()).collect::<Vec<_>>().join(",");
        }
    }
    text + "\n"
}

/// 行 = 波长点的文本：首行表头，其后每行 = 波长 + 各器件各电压点的强度
fn wavelength_csv(devices: usize) -> String {
    let mut text = String::from("WL");
    for d in 0..devices {
        for _ in 0..3 {
            text += &format!(",S{}", d + 1);
        }
    }
    for (w, wavelength) in WAVELENGTH.iter().enumerate() {
        text += &format!("\n{wavelength}");
        for d in 0..devices {
            for v in 0..3 {
                text += &format!(",{}", intensity(d, v, w));
            }
        }
    }
    text + "\n"
}

/// 两个器件的光谱、性能都与基准一致：光谱按 intensity 规则，性能按 stacked() 的数据
fn assert_spectra(chip: &Chip) {
    let expected = expected_chip();
    for slot in [0, 1] {
        let device = chip.devices[slot].as_ref().unwrap();
        let base = expected.devices[slot].as_ref().unwrap();
        assert_eq!(
            (&device.name, &device.u, &device.j, &device.luminance, &device.eqe),
            (&base.name, &base.u, &base.j, &base.luminance, &base.eqe),
            "槽位 {slot} 的性能数据"
        );
        assert_eq!(device.wavelength.to_vec(), WAVELENGTH);
        assert_eq!(device.spectra, spectra_of(slot), "槽位 {slot} 的光谱");
    }
}

#[test]
fn paired_grids_support_both_axes() {
    let dir = unique_temp_dir("p05_spc_grids");
    let rows = stacked();
    let per_grid = serde_json::json!({ "type": "per_grid" });
    let cases: [(&str, Sheet, Sheet, &str, Json); 2] = [
        ("voltage", voltage_sheet(0), voltage_sheet(1), "rows_voltage", serde_json::json!({ "axis_row": 0, "skip_fields": 1, "data_start_row": 1 })),
        ("wavelength", wavelength_sheet(0), wavelength_sheet(1), "rows_wavelength", serde_json::json!({ "axis_column": 0, "skip_fields": 1, "data_start_row": 1 })),
    ];
    for (name, first, second, axis, coordinate) in &cases {
        let sub = dir.join(name);
        std::fs::create_dir_all(&sub).unwrap();
        let path = write_workbook(&sub, "c1", &[("Data", &rows), ("D1", first), ("D2", second)]);
        let mut config = base_config();
        config["spectra"] = serde_json::json!({
            "container": { "kind": "same_file_grids", "from_index": 1 },
            "axis": axis,
            "device_split": per_grid,
            "coordinate": coordinate
        });
        let (chip, warning) = parse_with(&config, &path).unwrap_or_else(|e| panic!("{name}：{e}"));
        assert_eq!(warning, None, "{name}");
        assert_spectra(&chip);
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn external_file_supports_both_axes() {
    let dir = unique_temp_dir("p05_spc_external");
    let cases: [(&str, String, &str, Json, Json); 2] = [
        (
            "voltage",
            voltage_csv(),
            "rows_voltage",
            serde_json::json!({ "type": "per_row_group", "group_size": "voltage_points" }),
            serde_json::json!({ "axis_row": 0, "skip_fields": 2, "data_start_row": 1 }),
        ),
        (
            "wavelength",
            wavelength_csv(2),
            "rows_wavelength",
            serde_json::json!({ "type": "per_column_group", "group_size": "voltage_points" }),
            serde_json::json!({ "axis_column": 0, "skip_fields": 1, "data_start_row": 1 }),
        ),
    ];
    for (name, text, axis, split, coordinate) in &cases {
        let sub = dir.join(name);
        std::fs::create_dir_all(&sub).unwrap();
        let path = write_sheet(&sub, "c1", &stacked());
        std::fs::write(sub.join("c1_spc.csv"), text).unwrap();
        let (chip, warning) = parse_with(&spectra_config(axis, split.clone(), coordinate.clone()), &path).unwrap_or_else(|e| panic!("{name}：{e}"));
        assert_eq!(warning, None, "{name}");
        assert_spectra(&chip);
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn single_device_table() {
    // 性能只有一个器件，光谱表整体是它的：行是电压点、行是波长点两种存法结果相同
    let dir = unique_temp_dir("p05_spc_single");
    let rows: Vec<Vec<Option<Val>>> = std::iter::once(titles()).chain((0..3).map(|i| record(1, i))).collect();
    let cases: [(&str, String, &str, Json); 2] = [
        ("voltage", voltage_csv().lines().take(4).map(|l| format!("{l}\n")).collect(), "rows_voltage", serde_json::json!({ "axis_row": 0, "skip_fields": 2, "data_start_row": 1 })),
        ("wavelength", wavelength_csv(1), "rows_wavelength", serde_json::json!({ "axis_column": 0, "skip_fields": 1, "data_start_row": 1 })),
    ];
    for (name, text, axis, coordinate) in &cases {
        let sub = dir.join(name);
        std::fs::create_dir_all(&sub).unwrap();
        let path = write_sheet(&sub, "c1", &rows);
        std::fs::write(sub.join("c1_spc.csv"), text).unwrap();
        let config = spectra_config(axis, serde_json::json!({ "type": "single" }), coordinate.clone());
        let (chip, warning) = parse_with(&config, &path).unwrap_or_else(|e| panic!("{name}：{e}"));
        assert_eq!(warning, None, "{name}");
        let first = chip.devices[0].as_ref().unwrap();
        assert_eq!(first.wavelength.to_vec(), WAVELENGTH);
        assert_eq!(first.spectra, spectra_of(0));
        assert!(chip.devices[1..].iter().all(Option::is_none));
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn column_group_mismatch_warns() {
    // 行是波长点时按列分组：列数必须等于"器件数 × 电压点数"，少一列都不行
    let dir = unique_temp_dir("p05_spc_mismatch");
    let path = write_sheet(&dir, "c1", &stacked());
    // 只有第 1 个器件的 3 列
    let text = wavelength_csv(1);
    std::fs::write(dir.join("c1_spc.csv"), &text).unwrap();
    let config = spectra_config(
        "rows_wavelength",
        serde_json::json!({ "type": "per_column_group", "group_size": "voltage_points" }),
        serde_json::json!({ "axis_column": 0, "skip_fields": 1, "data_start_row": 1 }),
    );
    let (chip, warning) = parse_with(&config, &path).unwrap();
    assert_eq!(warning.as_deref(), Some("c1 光谱文件不匹配"));
    assert!(chip.devices[0].as_ref().unwrap().wavelength.is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

// ---------- P2 布局 per_grid / whole_grid，P8 命名来源 own_grid_name / constant ----------

/// 一个器件的数据表：首行是列名，其后每行一条记录（没有名称列，名称来自 sheet 名）
fn plain_sheet(d: usize) -> Sheet {
    let mut sheet = vec![[T("V"), T("J"), T("L"), T("E")].into_iter().map(Some).collect::<Vec<_>>()];
    for i in 0..3 {
        sheet.push(record(d, i).into_iter().skip(1).collect());
    }
    sheet
}

fn per_grid_config() -> Json {
    let mut config = base_config();
    config["performance"]["grid"] = serde_json::json!({ "select": "all" });
    config["performance"]["layout"] = serde_json::json!({ "type": "per_grid" });
    config["performance"]["fields"] = serde_json::json!({ "locator": "by_index", "u": 0, "j": 1, "luminance": 2, "eqe": 3 });
    config["performance"]["device_name"] = serde_json::json!({ "source": "own_grid_name", "strip_chars": 4, "template": "S{text}@{chip}" });
    config
}

#[test]
fn one_device_per_grid() {
    let dir = unique_temp_dir("p05_per_grid");
    let expected = json(&expected_chip());
    // 每个器件一个 sheet，sheet 名就是器件名；记录沿行、沿列两种存法结果相同
    for (name, flip) in [("rows", false), ("columns", true)] {
        let sub = dir.join(name);
        std::fs::create_dir_all(&sub).unwrap();
        let (first, second) = if flip { (transpose(&plain_sheet(1)), transpose(&plain_sheet(2))) } else { (plain_sheet(1), plain_sheet(2)) };
        let path = write_workbook(&sub, "c1", &[("Site1", &first), ("Site2", &second)]);
        let mut config = per_grid_config();
        if flip {
            config["performance"]["record_axis"] = serde_json::json!("along_columns");
        }
        let (chip, warning) = parse_with(&config, &path).unwrap_or_else(|e| panic!("{name}：{e}"));
        assert_eq!(warning, None, "{name}");
        assert_eq!(json(&chip), expected, "{name}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn whole_grid_is_one_device() {
    let dir = unique_temp_dir("p05_whole_grid");
    let path = write_sheet(&dir, "c1", &plain_sheet(1));
    let mut config = base_config();
    config["performance"]["layout"] = serde_json::json!({ "type": "whole_grid" });
    config["performance"]["fields"] = serde_json::json!({ "locator": "by_index", "u": 0, "j": 1, "luminance": 2, "eqe": 3 });
    config["performance"]["device_name"] = serde_json::json!({ "source": "constant", "template": "S{tag}@{chip}" });
    config["device_slots"] = serde_json::json!({ "count": "derive_blocks", "mapping": "order", "tags": "letters" });
    let (chip, warning) = parse_with(&config, &path).unwrap();
    assert_eq!(warning, None);
    assert_eq!(chip.devices.len(), 1);
    let mut expected = expected_chip().devices[0].take().unwrap();
    expected.name = "SA@c1".into();
    assert_eq!(json(chip.devices[0].as_ref().unwrap()), json(&expected));
    std::fs::remove_dir_all(&dir).ok();
}

// ---------- S1 光谱与性能同表：same_grid_region ----------

fn region_config(start_row: usize, start_column: usize) -> Json {
    let mut config = base_config();
    config["spectra"] = serde_json::json!({
        "container": { "kind": "same_grid_region", "start_row": start_row, "start_column": start_column },
        "axis": "rows_voltage",
        "device_split": { "type": "per_row_group", "group_size": "voltage_points" },
        "coordinate": { "axis_row": 0, "skip_fields": 1, "data_start_row": 1 }
    });
    config
}

#[test]
fn spectra_region_below_or_beside_performance() {
    let dir = unique_temp_dir("p05_region");
    // 下方：性能表（8 行）+ 空行 + 光谱区域（波长轴行 + 6 个电压点行）
    let mut below = stacked();
    below.push(vec![None; 5]);
    below.extend(voltage_sheet(0));
    below.extend(voltage_sheet(1).into_iter().skip(1));
    // 右侧：光谱区域从第 6 列起，与性能表逐行并排。性能表比光谱区域长，多出来的行在区域里留空
    let mut beside = stacked();
    let region = voltage_sheet(0).into_iter().chain(voltage_sheet(1).into_iter().skip(1));
    for (row, cells) in beside.iter_mut().zip(region) {
        row.push(None);
        row.extend(cells);
    }
    // 下方分区时，性能区块要靠关键字知道在哪里停（否则会把光谱行当成器件数据）
    let cases = [("below", below, 9, 0, true), ("beside", beside, 0, 6, false)];
    for (name, sheet, start_row, start_column, stop) in cases {
        let sub = dir.join(name);
        std::fs::create_dir_all(&sub).unwrap();
        let path = write_sheet(&sub, "c1", &sheet);
        let mut config = region_config(start_row, start_column);
        if stop {
            config["performance"]["data"] = serde_json::json!({ "stop_keywords": ["wl"] });
        }
        let (chip, warning) = parse_with(&config, &path).unwrap_or_else(|e| panic!("{name}：{e}"));
        assert_eq!(warning, None, "{name}");
        assert_spectra(&chip);
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn spectra_region_inside_each_device_grid() {
    // 每个器件一个 sheet：上面是性能数据，下面是这个器件自己的光谱
    let dir = unique_temp_dir("p05_region_per_grid");
    let mut sheets: Vec<Sheet> = Vec::new();
    for d in 1..=2 {
        let mut sheet = plain_sheet(d);
        sheet.push(vec![None; 4]);
        sheet.extend(voltage_sheet(d - 1));
        sheets.push(sheet);
    }
    let path = write_workbook(&dir, "c1", &[("Site1", &sheets[0]), ("Site2", &sheets[1])]);
    let mut config = per_grid_config();
    // 光谱在性能数据下方：同样要告诉性能区块在哪里停
    config["performance"]["data"] = serde_json::json!({ "stop_keywords": ["wl"] });
    config["spectra"] = serde_json::json!({
        "container": { "kind": "same_grid_region", "start_row": 5 },
        "axis": "rows_voltage",
        "device_split": { "type": "per_grid" },
        "coordinate": { "axis_row": 0, "skip_fields": 1, "data_start_row": 1 }
    });
    let (chip, warning) = parse_with(&config, &path).unwrap();
    assert_eq!(warning, None);
    assert_spectra(&chip);
    std::fs::remove_dir_all(&dir).ok();
}

// ---------- P5 数据区的终止与跳过 ----------

#[test]
fn data_rules_stop_keywords_and_repeated_header() {
    let dir = unique_temp_dir("p05_data_rules");
    let expected = json(&expected_chip());
    // 表尾的统计行：遇到关键字为止。不设规则时它会被并进最后一个器件
    let mut with_summary = stacked();
    with_summary.push(vec![Some(T("Summary")), Some(N(99.0)), Some(N(99.0)), Some(N(999.0)), Some(N(99.0))]);
    // 每个器件块上方重复一遍表头：与表头行相同的行不算数据
    let mut repeated = vec![titles()];
    repeated.extend((0..3).map(|i| record(1, i)));
    repeated.push(titles());
    repeated.extend((0..3).map(|i| record(2, i)));
    let cases: [(&str, Sheet, Json); 2] = [
        ("summary", with_summary, serde_json::json!({ "stop_keywords": ["summary"] })),
        ("repeated", repeated, serde_json::json!({ "skip_repeated_header": true })),
    ];
    for (name, sheet, data) in &cases {
        let sub = dir.join(name);
        std::fs::create_dir_all(&sub).unwrap();
        let path = write_sheet(&sub, "c1", sheet);
        let mut config = base_config();
        config["performance"]["data"] = data.clone();
        let (chip, _) = parse_with(&config, &path).unwrap_or_else(|e| panic!("{name}：{e}"));
        assert_eq!(json(&chip), expected, "{name}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn data_rule_non_numeric_first_cell() {
    // 首格本身是数据的表：中间夹着一行文字说明，从它起不算数据
    let dir = unique_temp_dir("p05_data_non_numeric");
    let point = |u: f64| vec![Some(N(u)), Some(N(0.1)), Some(N(10.0)), Some(N(5.0))];
    let note = vec![Some(T("中间夹了一行说明")), Some(N(7.0)), Some(N(7.0)), Some(N(7.0))];
    let sheet = vec![[T("V"), T("J"), T("L"), T("E")].into_iter().map(Some).collect(), point(0.2), point(0.4), note, point(0.6)];
    let path = write_sheet(&dir, "c1", &sheet);
    let mut config = base_config();
    config["performance"]["layout"] = serde_json::json!({ "type": "whole_grid" });
    config["performance"]["fields"] = serde_json::json!({ "locator": "by_index", "u": 0, "j": 1, "luminance": 2, "eqe": 3 });
    config["performance"]["device_name"] = serde_json::json!({ "source": "constant", "template": "{chip}" });
    config["device_slots"] = serde_json::json!({ "count": "derive_blocks", "mapping": "order", "tags": "letters" });
    // 不设规则：说明行的首格取不出数值，被当成 U = 0 的一个数据点
    let (chip, _) = parse_with(&config, &path).unwrap();
    assert_eq!(chip.devices[0].as_ref().unwrap().u, vec![0.2, 0.4, 0.0, 0.6]);
    // 设了规则：从说明行起不算数据
    config["performance"]["data"] = serde_json::json!({ "stop_at_non_numeric_first_cell": true });
    let (chip, _) = parse_with(&config, &path).unwrap();
    assert_eq!(chip.devices[0].as_ref().unwrap().u, vec![0.2, 0.4]);
    std::fs::remove_dir_all(&dir).ok();
}

// ---------- P6 按表头文字定位字段 ----------

/// 换一种列顺序的表头：[Site, EQE, 亮度, 电压, 电流]
fn titles_shuffled() -> Vec<Option<Val>> {
    [T("Site"), T("EQE(%)"), T("Luminance"), T("VOLT(V)"), T("CURR(mA)")].into_iter().map(Some).collect()
}

/// 完整列名、常规顺序：[Site, 电压, 电流, 亮度, EQE]
fn titles_full() -> Vec<Option<Val>> {
    [T("Site"), T("VOLT(V)"), T("CURR(mA)"), T("Luminance"), T("EQE(%)")].into_iter().map(Some).collect()
}

/// 记录按 [名称, EQE, 亮度, U, J] 的顺序摆放
fn record_shuffled(d: usize, i: usize) -> Vec<Option<Val>> {
    let cells = record(d, i);
    vec![cells[0], cells[4], cells[3], cells[1], cells[2]]
}

fn by_header_config() -> Json {
    let mut config = base_config();
    config["performance"]["fields"] = serde_json::json!({ "locator": "by_header_text", "u": "volt", "j": "curr", "luminance": "lum", "eqe": "eqe" });
    config
}

#[test]
fn fields_located_by_header_text() {
    let dir = unique_temp_dir("p05_header_text");
    let expected = json(&expected_chip());
    // 列序打乱
    let mut shuffled = vec![titles_shuffled()];
    for d in 1..=2 {
        if d == 2 {
            shuffled.push(vec![None; 5]);
        }
        for i in 0..3 {
            shuffled.push(record_shuffled(d, i));
        }
    }
    // 每个器件块各带一行表头，而且两块的列序不同
    let mut per_block = vec![titles_full()];
    per_block.extend((0..3).map(|i| record(1, i)));
    per_block.push(titles_shuffled());
    per_block.extend((0..3).map(|i| record_shuffled(2, i)));
    // 左右并排，两个列块的表头列序不同
    let mut side_by_side_mixed = vec![titles_full().into_iter().chain(titles_shuffled()).collect()];
    for i in 0..3 {
        side_by_side_mixed.push(record(1, i).into_iter().chain(record_shuffled(2, i)).collect());
    }
    // 横向记录：把上面三种整体转置，表头成为最左一列
    let shuffled_columns = transpose(&shuffled);
    let per_block_columns = transpose(&per_block);
    let side_by_side_columns = transpose(&side_by_side_mixed);
    let bands = serde_json::json!({ "type": "row_bands", "separator": { "type": "blank_line" } });
    let side = serde_json::json!({ "type": "column_bands", "band_width": 5 });
    let cases: [(&str, Sheet, Json, &str); 6] = [
        ("shuffled", shuffled, bands.clone(), "along_rows"),
        ("per_block", per_block, bands.clone(), "along_rows"),
        ("side_by_side", side_by_side_mixed, side.clone(), "along_rows"),
        ("shuffled_columns", shuffled_columns, bands.clone(), "along_columns"),
        ("per_block_columns", per_block_columns, bands, "along_columns"),
        ("side_by_side_columns", side_by_side_columns, side, "along_columns"),
    ];
    for (name, sheet, layout, axis) in &cases {
        let sub = dir.join(name);
        std::fs::create_dir_all(&sub).unwrap();
        let path = write_sheet(&sub, "c1", sheet);
        let mut config = by_header_config();
        config["performance"]["layout"] = layout.clone();
        config["performance"]["record_axis"] = serde_json::json!(axis);
        let (chip, warning) = parse_with(&config, &path).unwrap_or_else(|e| panic!("{name}：{e}"));
        assert_eq!(warning, None, "{name}");
        assert_eq!(json(&chip), expected, "{name}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

// ---------- S2 光谱文件定位 same_stem ----------

#[test]
fn spectra_located_by_same_stem() {
    // 光谱文件与数据文件同主干、扩展名不同。同目录里还有一个同扩展名、不同主干的文件，不应被选中
    let dir = unique_temp_dir("p05_same_stem");
    let path = write_sheet(&dir, "c1", &stacked());
    std::fs::write(dir.join("c1.csv"), voltage_csv()).unwrap();
    std::fs::write(dir.join("c9.csv"), wavelength_csv(1)).unwrap();
    let mut config = spectra_config(
        "rows_voltage",
        serde_json::json!({ "type": "per_row_group", "group_size": "voltage_points" }),
        serde_json::json!({ "axis_row": 0, "skip_fields": 2, "data_start_row": 1 }),
    );
    config["spectra"]["locate"] = serde_json::json!({ "strategy": "same_stem", "extensions": ["csv"] });
    let (chip, warning) = parse_with(&config, &path).unwrap();
    assert_eq!(warning, None);
    assert_spectra(&chip);
    std::fs::remove_dir_all(&dir).ok();
}
