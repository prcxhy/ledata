//! 方向与定位泛化（方案 P0.5）、文本读取器与文件发现（方案 P0.6）。
//! 同一份逻辑数据用不同的块布局 × 记录方向、光谱轴向、文件组织形式、分列方式与编码存放，解析结果必须相同。
//! 这些格式大多没有内置配置，测试直接把配置交给引擎。

mod common;

use std::path::{Path, PathBuf};

use common::*;
use ledata_core::engine::{self, DirEntry, FileContext};
use ledata_core::format::FormatConfig;
use ledata_core::{Chip, parse_dir, parse_dir_with, parse_file};

// ---------- 工具 ----------

type Json = serde_json::Value;

/// 用给定的配置依次尝试解析一个文件，保留引擎给出的失败原因
fn parse_full(configs: &[FormatConfig], path: &Path) -> Result<engine::Parsed, engine::ParseError> {
    let parent = path.parent().unwrap();
    let mut dir: Vec<DirEntry> = std::fs::read_dir(parent)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| DirEntry { path: entry.path(), file_name: entry.file_name().to_string_lossy().into_owned() })
        .collect();
    dir.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
    let ctx = FileContext { path, file_name: file_name.clone(), stem: engine::stem_of(&file_name), dir: &dir, depth: 0 };
    engine::parse(&ctx, configs)
}

/// 把 JSON 形态的配置变成引擎认的配置
fn load(config: &Json) -> FormatConfig {
    FormatConfig::parse(&config.to_string()).unwrap_or_else(|e| panic!("测试配置不合法：{e}"))
}

/// 用给定配置解析一个文件；Err 的文案只是给测试定位用
fn parse_with(config: &Json, path: &Path) -> Result<(Chip, Option<String>), String> {
    parse_full(std::slice::from_ref(&load(config)), path).map(|parsed| (parsed.chip, parsed.warning)).map_err(|_| "配置不适用或数据不合该格式".to_string())
}

/// 基础配置：电子表格、行块布局、记录沿行、按下标定位字段、无光谱。
/// 每个数据块 = [名称, U, J, 亮度, EQE]，名称去掉前 4 个字符、取第 1 个字符作编号。
/// 按列号取字段必须写 match：这里核对表头行里有 "J"（各形态的表头都是 titles()）
fn base_config() -> Json {
    serde_json::json!({
        "name": "t",
        "files": { "include": ["*.xlsx"] },
        "reader": { "kind": "spreadsheet" },
        "match": { "header_text": "j" },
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
    config["match"] = serde_json::json!({ "header_text": "curr" });
    config["performance"]["fields"] = serde_json::json!({ "locator": "by_header_text", "u": "volt", "j": "curr", "luminance": "lum", "eqe": "eqe" });
    config
}

/// 列序打乱：表头 [Site, EQE, 亮度, 电压, 电流]，记录照此顺序；器件之间空一行
fn shuffled_blocks() -> Sheet {
    let mut sheet = vec![titles_shuffled()];
    for d in 1..=2 {
        if d == 2 {
            sheet.push(vec![None; 5]);
        }
        for i in 0..3 {
            sheet.push(record_shuffled(d, i));
        }
    }
    sheet
}

/// 每个器件块各带一行表头，而且两块的列序不同（块之间没有空行）
fn per_block_headers() -> Sheet {
    let mut sheet = vec![titles_full()];
    sheet.extend((0..3).map(|i| record(1, i)));
    sheet.push(titles_shuffled());
    sheet.extend((0..3).map(|i| record_shuffled(2, i)));
    sheet
}

/// 左右并排，两个列块的表头列序不同
fn side_by_side_mixed() -> Sheet {
    let mut sheet = vec![titles_full().into_iter().chain(titles_shuffled()).collect()];
    for i in 0..3 {
        sheet.push(record(1, i).into_iter().chain(record_shuffled(2, i)).collect());
    }
    sheet
}

#[test]
fn fields_located_by_header_text() {
    let dir = unique_temp_dir("p05_header_text");
    let expected = json(&expected_chip());
    // 横向记录：把三种形态整体转置，表头成为最左一列
    let transposed = [transpose(&shuffled_blocks()), transpose(&per_block_headers()), transpose(&side_by_side_mixed())];
    let bands = serde_json::json!({ "type": "row_bands", "separator": { "type": "blank_line" } });
    let side = serde_json::json!({ "type": "column_bands", "band_width": 5 });
    let cases: [(&str, Sheet, Json, &str); 6] = [
        ("shuffled", shuffled_blocks(), bands.clone(), "along_rows"),
        ("per_block", per_block_headers(), bands.clone(), "along_rows"),
        ("side_by_side", side_by_side_mixed(), side.clone(), "along_rows"),
        ("shuffled_columns", transposed[0].clone(), bands.clone(), "along_columns"),
        ("per_block_columns", transposed[1].clone(), bands, "along_columns"),
        ("side_by_side_columns", transposed[2].clone(), side, "along_columns"),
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

// ---------- P0.6 文本读取器与文件发现 ----------

/// 网格速记 → 文本：每行的格子用 `delimiter` 连接，行尾的空格子去掉；整行为空的行是空行
fn sheet_text(sheet: &Sheet, delimiter: &str) -> String {
    let lines: Vec<String> = sheet
        .iter()
        .map(|row| {
            let mut cells: Vec<String> = row
                .iter()
                .map(|cell| match cell {
                    Some(T(text)) => text.to_string(),
                    Some(N(value)) => value.to_string(),
                    None => String::new(),
                })
                .collect();
            while cells.last().is_some_and(|cell| cell.is_empty()) {
                cells.pop();
            }
            cells.join(delimiter)
        })
        .collect();
    lines.join("\n") + "\n"
}

/// 文本格式的配置：性能文件是 `*.extension`、按 `delimiter` 分列；其余同 base_config()
fn text_config(delimiter: &str, extension: &str) -> Json {
    let mut config = base_config();
    config["files"]["include"] = serde_json::json!([format!("*.{extension}")]);
    config["reader"] = serde_json::json!({ "kind": "text", "delimiter": delimiter });
    config
}

/// 在 `dir` 里写一个文本文件并解析
fn parse_text(config: &Json, dir: &Path, name: &str, extension: &str, bytes: &[u8]) -> Result<(Chip, Option<String>), String> {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(format!("{name}.{extension}"));
    std::fs::write(&path, bytes).unwrap();
    parse_with(config, &path)
}

/// 行 = 电压点的文本，只含器件 `d`：首行波长轴，其后每行一个电压点
fn voltage_csv_of(d: usize) -> String {
    let mut text = String::from("Site,V,400,410,420,430");
    for v in 0..3 {
        text += &format!("\nSite{},{},", d + 1, v);
        text += &(0..4).map(|w| intensity(d, v, w).to_string()).collect::<Vec<_>>().join(",");
    }
    text + "\n"
}

#[test]
fn text_delimiters_and_layouts() {
    // 同一份逻辑数据：5 种分列方式 × 5 种表格形态 × 2 种记录方向，结果都必须与电子表格版相同
    let dir = unique_temp_dir("p06_text_layouts");
    let bands = serde_json::json!({ "type": "row_bands", "separator": { "type": "blank_line" } });
    let side = serde_json::json!({ "type": "column_bands", "band_width": 5 });
    // （形态, 表格, 块布局, 字段定位）
    let layouts: [(&str, Sheet, Json, &str); 5] = [
        ("stacked", stacked(), bands.clone(), "index"),
        ("side_by_side", side_by_side(), side.clone(), "index"),
        ("shuffled", shuffled_blocks(), bands.clone(), "header"),
        ("per_block", per_block_headers(), bands.clone(), "header"),
        ("mixed", side_by_side_mixed(), side, "header"),
    ];
    // （分列方式, 扩展名）：单字符走 csv，whitespace 连续空白算一个，多字符按字符串切
    let delimiters: [(&str, &str); 5] = [(",", "csv"), ("\t", "tsv"), ("whitespace", "txt"), (";", "csv"), ("::", "dat")];
    let header_fields = serde_json::json!({ "locator": "by_header_text", "u": "volt", "j": "curr", "luminance": "lum", "eqe": "eqe" });
    let expected = json(&expected_chip());
    for (shape, sheet, layout, locator) in &layouts {
        for axis in ["along_rows", "along_columns"] {
            // 空白分列的文本表示不了空字段。横向记录的行块布局靠"一列空格子"分隔器件块，
            // 写成空白分列就塌在一起了，这种文件不存在，不必测
            let blank_separated = matches!(*shape, "stacked" | "shuffled");
            let sheet = if axis == "along_columns" { transpose(sheet) } else { sheet.clone() };
            for (n, (delimiter, extension)) in delimiters.iter().enumerate() {
                if *delimiter == "whitespace" && axis == "along_columns" && blank_separated {
                    continue;
                }
                let sub = dir.join(format!("{shape}_{axis}_{n}"));
                let mut config = text_config(delimiter, extension);
                config["performance"]["layout"] = layout.clone();
                config["performance"]["record_axis"] = serde_json::json!(axis);
                if *locator == "header" {
                    config["match"] = serde_json::json!({ "header_text": "curr" });
                    config["performance"]["fields"] = header_fields.clone();
                }
                // 配置里的 "whitespace" 是关键字：文本里用连续两个空格，顺便验证连续空白算一个
                let separator = if *delimiter == "whitespace" { "  " } else { delimiter };
                let bytes = sheet_text(&sheet, separator);
                let (chip, warning) = parse_text(&config, &sub, "c1", extension, bytes.as_bytes())
                    .unwrap_or_else(|e| panic!("{shape} {axis} {delimiter:?}：{e}\n{config}\n{bytes:?}"));
                assert_eq!(warning, None, "{shape} {axis} {delimiter:?}");
                assert_eq!(json(&chip), expected, "{shape} {axis} {delimiter:?}");
            }
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn text_file_header_comments_and_summary_row() {
    // 文件头两行（设备、日期）、注释行、表尾的统计行；中文内容按 UTF-8、GBK、UTF-16 存放
    let dir = unique_temp_dir("p06_text_header");
    let mut text = String::from("设备：XP-EQE1.1\n日期：2026-12-09\n# 操作员：张三\n");
    text.push_str(&sheet_text(&stacked(), ","));
    text.push_str("# 下面是统计行\nMax,2,0.2,22,7\n");
    let mut utf16: Vec<u8> = vec![0xFF, 0xFE];
    utf16.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    let gbk = encoding_rs::GBK.encode(&text).0.into_owned();
    let expected = json(&expected_chip());
    // （编码配置, 文件的编码, 字节）
    let cases: [(&str, &str, Vec<u8>); 4] = [
        ("auto", "utf8", text.as_bytes().to_vec()),
        ("auto", "gbk", gbk.clone()),
        ("auto", "utf16", utf16),
        ("gbk", "gbk", gbk.clone()),
    ];
    for (encoding, label, bytes) in &cases {
        let mut config = text_config(",", "csv");
        config["reader"] = serde_json::json!({ "kind": "text", "delimiter": ",", "encoding": encoding, "skip_lines": 2, "comment_prefix": "#", "numbers": { "trim": true } });
        config["performance"]["data"] = serde_json::json!({ "stop_keywords": ["Max"] });
        let (chip, warning) = parse_text(&config, &dir.join(format!("{encoding}_{label}")), "c1", "csv", bytes).unwrap_or_else(|e| panic!("{encoding}/{label}：{e}"));
        assert_eq!(warning, None, "{encoding}/{label}");
        assert_eq!(json(&chip), expected, "{encoding}/{label}");
    }
    // 配置写 utf8 而文件是 GBK：解不出，这份配置不适用
    let error = parse_text(&text_config(",", "csv"), &dir.join("wrong_encoding"), "c1", "csv", &gbk).unwrap_err();
    assert_eq!(error, "配置不适用或数据不合该格式");
    // 不设终止规则：统计行被并进最后一个器件
    let mut config = text_config(",", "csv");
    config["reader"]["skip_lines"] = serde_json::json!(2);
    config["reader"]["comment_prefix"] = serde_json::json!("#");
    let (chip, _) = parse_text(&config, &dir.join("no_rule"), "c1", "csv", text.as_bytes()).unwrap();
    assert_ne!(json(&chip), expected);
    assert_eq!(chip.devices[1].as_ref().unwrap().u.len(), 4);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn text_number_options() {
    let dir = unique_temp_dir("p06_text_numbers");
    let expected = json(&expected_chip());
    // 空白分列：D 指数、空值记号
    let whitespace = "Site V J L E\n\
         Site1 0.0 -5.0D-01 N/A -3.0\n\
         Site1 1.0 1.0D-01 11.0 6.0\n\
         Site1 2.0 1.0D-01 12.0 7.0\n\
         \n\
         Site2 0.0 -5.0D-01 N/A -3.0\n\
         Site2 1.0 2.0D-01 21.0 6.0\n\
         Site2 2.0 2.0D-01 22.0 7.0\n";
    let mut config = text_config("whitespace", "txt");
    config["reader"]["numbers"] = serde_json::json!({ "d_exponent": true, "null_markers": ["N/A"] });
    let (chip, warning) = parse_text(&config, &dir.join("whitespace"), "c1", "txt", whitespace.as_bytes()).unwrap();
    assert_eq!(warning, None);
    assert_eq!(json(&chip), expected);
    // 不开这些选项：D 指数与 N/A 都是文本，按 0 读
    let (chip, _) = parse_text(&text_config("whitespace", "txt"), &dir.join("plain"), "c1", "txt", whitespace.as_bytes()).unwrap();
    assert_ne!(json(&chip), expected);
    assert_eq!(chip.devices[0].as_ref().unwrap().j, vec![0.0; 3]);
    // 分号分列，小数点是逗号
    let comma = "Site;V;J;L;E\n\
         Site1;0,0;-0,5;0,0;-3,0\n\
         Site1;1,0;0,1;11,0;6,0\n\
         Site1;2,0;0,1;12,0;7,0\n\
         \n\
         Site2;0,0;-0,5;0,0;-3,0\n\
         Site2;1,0;0,2;21,0;6,0\n\
         Site2;2,0;0,2;22,0;7,0\n";
    let mut config = text_config(";", "csv");
    config["reader"]["numbers"] = serde_json::json!({ "decimal_comma": true });
    let (chip, warning) = parse_text(&config, &dir.join("comma"), "c1", "csv", comma.as_bytes()).unwrap();
    assert_eq!(warning, None);
    assert_eq!(json(&chip), expected);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn text_sections_split_into_grids() {
    let dir = unique_temp_dir("p06_text_sections");
    let expected = json(&expected_chip());
    // 空行分节：每节自带表头（有名称列），一节一个器件
    let section = |d: usize| sheet_text(&std::iter::once(titles()).chain((0..3).map(|i| record(d, i))).collect::<Vec<_>>(), "\t");
    let text = format!("{}{}{}", section(1), "\n\n", section(2));
    let mut config = text_config("\t", "tsv");
    config["reader"]["sections"] = serde_json::json!({ "split": "blank_line" });
    config["performance"]["grid"] = serde_json::json!({ "select": "all" });
    config["performance"]["layout"] = serde_json::json!({ "type": "per_grid" });
    let (chip, warning) = parse_text(&config, &dir.join("blank_lines"), "c1", "tsv", text.as_bytes()).unwrap();
    assert_eq!(warning, None);
    assert_eq!(json(&chip), expected);

    // 按标题分节：标题行是网格名，器件名取自它；第一个标题之前的内容忽略
    let text = format!("文件头\nSite1\n{}Site2\n{}", sheet_text(&plain_sheet(1), "\t"), sheet_text(&plain_sheet(2), "\t"));
    let mut config = per_grid_config();
    config["files"]["include"] = serde_json::json!(["*.tsv"]);
    config["reader"] = serde_json::json!({ "kind": "text", "delimiter": "\t", "sections": { "split": "heading", "prefix": "Site" } });
    let (chip, warning) = parse_text(&config, &dir.join("heading"), "c1", "tsv", text.as_bytes()).unwrap();
    assert_eq!(warning, None);
    assert_eq!(json(&chip), expected);

    // 光谱文件分节：一节一个器件的光谱
    let mut config = text_config(",", "csv");
    config["spectra"] = serde_json::json!({
        "container": { "kind": "external_file", "reader": { "kind": "text", "delimiter": ",", "sections": { "split": "blank_line" } } },
        "locate": { "strategy": "name_pattern", "stem_glob": "*spc" },
        "axis": "rows_voltage",
        "device_split": { "type": "per_grid" },
        "coordinate": { "axis_row": 0, "skip_fields": 2, "data_start_row": 1 }
    });
    let spectra = format!("{}\n{}", voltage_csv_of(0), voltage_csv_of(1));
    let sub = dir.join("spectra_sections");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("c1_spc.csv"), &spectra).unwrap();
    let (chip, warning) = parse_text(&config, &sub, "c1", "csv", sheet_text(&stacked(), ",").as_bytes()).unwrap();
    assert_eq!(warning, None);
    assert_spectra(&chip);

    // 现有新格式的真实文件形态：整份是一张表，器件分组之间和文件末尾有空行
    let table = voltage_csv();
    let mut lines: Vec<&str> = table.lines().collect();
    lines.splice(4..4, ["", ""]);
    lines.extend(["", ""]);
    let mut config = spectra_config(
        "rows_voltage",
        serde_json::json!({ "type": "per_row_group", "group_size": "voltage_points" }),
        serde_json::json!({ "axis_row": 0, "skip_fields": 2, "data_start_row": 1 }),
    );
    config["files"]["include"] = serde_json::json!(["*.csv"]);
    config["reader"] = serde_json::json!({ "kind": "text", "delimiter": "," });
    let sub = dir.join("blank_lines_inside");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("c1_spc.csv"), lines.join("\n") + "\n").unwrap();
    let (chip, warning) = parse_text(&config, &sub, "c1", "csv", sheet_text(&stacked(), ",").as_bytes()).unwrap();
    assert_eq!(warning, None);
    assert_spectra(&chip);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn spectra_file_encodings() {
    let dir = unique_temp_dir("p06_spectra_encoding");
    // 光谱文件的表头带中文，文件存成 GBK。表头的前两个字段本来就被跳过， decode 得对不对决定成败
    let text = voltage_csv().replacen("Site,V,400", "器件,电压,400", 1);
    let gbk = encoding_rs::GBK.encode(&text).0.into_owned();
    let mut config = spectra_config(
        "rows_voltage",
        serde_json::json!({ "type": "per_row_group", "group_size": "voltage_points" }),
        serde_json::json!({ "axis_row": 0, "skip_fields": 2, "data_start_row": 1 }),
    );
    config["spectra"]["check"] = serde_json::json!({ "warnings": { "unreadable": "光谱文件无法解码" } });
    let path = write_sheet(&dir, "c1", &stacked());
    std::fs::write(dir.join("c1_spc.csv"), &gbk).unwrap();
    // （光谱文件的编码配置, 结果）：默认的 utf8 解不出 GBK；写 gbk 或 auto 都可以
    let cases: [(Option<&str>, Option<&str>); 3] = [(None, Some("c1 光谱文件无法解码")), (Some("gbk"), None), (Some("auto"), None)];
    for (encoding, warning) in cases {
        if let Some(encoding) = encoding {
            config["spectra"]["container"]["reader"]["encoding"] = serde_json::json!(encoding);
        }
        let (chip, found) = parse_with(&config, &path).unwrap();
        assert_eq!(found.as_deref(), warning, "{encoding:?}");
        if warning.is_none() {
            assert_spectra(&chip);
        } else {
            assert!(chip.devices[0].as_ref().unwrap().wavelength.is_empty());
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn directory_skips_ancillary_files() {
    let dir = unique_temp_dir("p06_dir");
    // 光谱文件按芯片各自定位（{stem}_spc），多个芯片同在一个目录时才不会串
    let mut config = spectra_config(
        "rows_voltage",
        serde_json::json!({ "type": "per_row_group", "group_size": "voltage_points" }),
        serde_json::json!({ "axis_row": 0, "skip_fields": 2, "data_start_row": 1 }),
    );
    config["spectra"]["locate"]["stem_glob"] = serde_json::json!("{stem}_spc");
    config["files"]["include"] = serde_json::json!(["*.csv"]);
    config["reader"] = serde_json::json!({ "kind": "text", "delimiter": "," });
    let data = sheet_text(&stacked(), ",");
    // 两个数据文件和它们各自的光谱文件。光谱文件单独看也像一份性能数据
    for name in ["a", "b"] {
        std::fs::write(dir.join(format!("{name}.csv")), &data).unwrap();
        std::fs::write(dir.join(format!("{name}_spc.csv")), voltage_csv()).unwrap();
    }
    // 第三个数据文件：光谱文件名对得上、内容对不上
    std::fs::write(dir.join("c.csv"), &data).unwrap();
    std::fs::write(dir.join("c_spc.csv"), "nothing like spectra\n1,2,3\n").unwrap();
    // 扩展名不在 include 里的文件不是候选
    std::fs::write(dir.join("notes.txt"), "ignore me").unwrap();
    // 坏的数据文件要报出来
    std::fs::write(dir.join("broken.csv"), "nothing here\n").unwrap();

    // 被当作光谱读过的文件是附属文件：不产生芯片，也不报错。用 exclude 把它们挡在候选之外，结果相同
    let mut with_exclude = config.clone();
    with_exclude["files"]["exclude"] = serde_json::json!(["*_spc.csv"]);
    let plain = FormatConfig::parse(&config.to_string()).unwrap();
    let excluded = FormatConfig::parse(&with_exclude.to_string()).unwrap();
    for variant in [&plain, &excluded] {
        let outcome = parse_dir_with(&dir, std::slice::from_ref(variant)).unwrap();
        let mut names: Vec<&str> = outcome.chips.iter().map(|chip| chip.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["a", "b", "c"]);
        assert_eq!(outcome.warnings, ["c 光谱文件不匹配"]);
        assert_eq!(outcome.errors, ["broken 表格的格式不受支持"]);
    }
    // 一个都解析不出来
    let empty = dir.join("only_bad");
    std::fs::create_dir_all(&empty).unwrap();
    std::fs::write(empty.join("x.csv"), "nothing\n").unwrap();
    let error = parse_dir_with(&empty, std::slice::from_ref(&plain)).unwrap_err().to_string();
    assert_eq!(error, "该目录下没有找到符合支持格式的数据表格");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn builtin_text_format() {
    let dir = unique_temp_dir("p06_builtin_text");
    // 内置参考文本格式：两行文件头、# 注释、制表符分列、列序任意、器件名在块首格（Device-N）
    let titles: Vec<Option<Val>> = [T("Device"), T("EQE(%)"), T("Luminance"), T("Voltage(V)"), T("J(mA)")].into_iter().map(Some).collect();
    let block = |d: usize| sheet_text(&std::iter::once(titles.clone()).chain((0..3).map(|i| record_shuffled(d, i))).collect::<Vec<_>>(), "\t");
    let mut text = String::from("设备：示例导出\n日期：2026-12-09\n# 注释行会被忽略\n");
    text.push_str(&block(1));
    text.push('\n');
    text.push_str(&block(2));
    let text = text.replace("Site1", "Device-1").replace("Site2", "Device-2");
    std::fs::write(dir.join("c1.tsv"), &text).unwrap();
    // c2 是 .txt 扩展名（同样在候选之列），没有光谱文件
    std::fs::write(dir.join("c2.txt"), &text).unwrap();
    // 光谱：每行一个波长点，其后是各器件各电压点的强度
    std::fs::write(dir.join("c1_spc.csv"), wavelength_csv(2)).unwrap();

    let (chip, warning) = parse_file(&dir.join("c1.tsv")).unwrap();
    assert_eq!(warning, None);
    let expected = expected_chip();
    assert_eq!(chip.name, "c1");
    assert_eq!(chip.devices.len(), 2);
    for (slot, name) in ["D1@c1", "D2@c1"].iter().enumerate() {
        let (device, base) = (chip.devices[slot].as_ref().unwrap(), expected.devices[slot].as_ref().unwrap());
        assert_eq!(device.name, *name);
        assert_eq!((&device.u, &device.j, &device.luminance, &device.eqe), (&base.u, &base.j, &base.luminance, &base.eqe));
        assert_eq!(device.wavelength.to_vec(), WAVELENGTH);
        assert_eq!(device.spectra, spectra_of(slot));
    }
    // 光谱文件缺失：性能数据照常返回
    let (chip, warning) = parse_file(&dir.join("c2.txt")).unwrap();
    assert_eq!(warning.as_deref(), Some("c2 光谱文件缺失"));
    assert_eq!(chip.devices.len(), 2);
    assert!(chip.devices.iter().flatten().all(|device| device.wavelength.is_empty()));
    // 目录：光谱 csv 不是候选，两个芯片、一条提示
    let outcome = parse_dir(&dir).unwrap();
    assert_eq!(outcome.chips.len(), 2);
    assert_eq!(outcome.warnings, ["c2 光谱文件缺失"]);
    assert!(outcome.errors.is_empty());
    // 打开对话框的文件类型跟着内置配置走
    assert_eq!(ledata_core::supported_extensions(), ["xlsx", "xls", "xlsm", "xlsb", "ods", "txt", "tsv"]);
    std::fs::remove_dir_all(&dir).ok();
}

// ---------- P1 点数泛化：槽位数、槽位映射、编号 ----------

/// 测试里临时造出来的 &'static str
fn leaked(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// 各器件块首格的文字：[1, 3, 8] 即 Site1、Site3、Site8
fn site_names(numbers: impl IntoIterator<Item = usize>) -> Vec<&'static str> {
    numbers.into_iter().map(|number| leaked(format!("Site{number}"))).collect()
}

/// 行块表：表头 + 每器件 3 条记录，块之间空一行。
/// 第 n 个器件（按在表里的次序，从 1 起）的 J、亮度随 n 变化，放错槽位一眼能看出来
fn numbered_sheet(names: &[&'static str]) -> Sheet {
    let mut sheet = vec![titles()];
    for (index, name) in names.iter().enumerate() {
        if index > 0 {
            sheet.push(vec![None; 5]);
        }
        let factor = (index + 1) as f64;
        for i in 0..3 {
            sheet.push(vec![
                Some(T(*name)),
                Some(N([0.0, 1.0, 2.0][i])),
                Some(N(if i == 0 { -0.5 } else { 0.1 * factor })),
                Some(N(if i == 0 { 0.0 } else { 10.0 * factor + i as f64 })),
                Some(N(if i == 0 { -3.0 } else { 5.0 + i as f64 })),
            ]);
        }
    }
    sheet
}

/// 表里第 n 个器件变换后的 J 与亮度
fn numbered(n: usize) -> (Vec<f64>, Vec<f64>) {
    let factor = n as f64;
    (vec![0.0, 0.1 * factor, 0.1 * factor], vec![0.0, 10.0 * factor + 1.0, 10.0 * factor + 2.0])
}

/// 槽位数、槽位映射、编号规则、命名都可调；行块布局、按列号取字段
fn slots_config(count: Json, mapping: &str, site: Json, name: Json) -> Json {
    let mut config = base_config();
    config["device_slots"] = serde_json::json!({ "count": count, "mapping": mapping, "tags": "letters" });
    config["performance"]["site_number"] = site;
    config["performance"]["device_name"] = name;
    config
}

fn rest_char() -> Json {
    serde_json::json!({ "from": "rest_char", "index": 0 })
}

fn rest_number() -> Json {
    serde_json::json!({ "from": "rest_number" })
}

fn by_order() -> Json {
    serde_json::json!({ "from": "order" })
}

fn by_name() -> Json {
    serde_json::json!({ "source": "block_first_cell", "strip_chars": 4, "template": "S{text}@{chip}" })
}

/// 器件的名字、J、亮度与表里第 `n` 个器件一致
fn assert_numbered(device: &ledata_core::DeviceData, name: &str, n: usize) {
    let (j, luminance) = numbered(n);
    assert_eq!(device.name, name);
    assert_eq!(device.u, vec![0.0, 1.0, 2.0]);
    assert_eq!((device.j.clone(), device.luminance.clone()), (j, luminance), "{name}");
}

#[test]
fn slot_count_comes_from_the_config() {
    let dir = unique_temp_dir("p1_slots");
    // 每个用例一个子目录，片子都叫 c1
    let sheet = |case: &str, names: &[&'static str]| {
        let sub = dir.join(case);
        std::fs::create_dir_all(&sub).unwrap();
        write_sheet(&sub, "c1", &numbered_sheet(names))
    };
    // 4 个槽位（最常见的规格）：4 个器件各归其位
    let path = sheet("four", &site_names(1..=4));
    let config = slots_config(serde_json::json!(4), "site_minus_1", rest_char(), by_name());
    let (chip, warning) = parse_with(&config, &path).unwrap();
    assert_eq!(warning, None);
    assert_eq!(chip.devices.len(), 4);
    for (slot, device) in chip.devices.iter().enumerate() {
        assert_numbered(device.as_ref().unwrap(), &format!("S{}@c1", slot + 1), slot + 1);
    }

    // 8 个槽位只测了 2、5 两个位置：其余槽位为空，测了的按编号入位
    let path = sheet("two_of_eight", &site_names([2, 5]));
    let config = slots_config(serde_json::json!(8), "site_minus_1", rest_char(), by_name());
    let (chip, warning) = parse_with(&config, &path).unwrap();
    assert_eq!(warning, None);
    assert_eq!(chip.devices.len(), 8);
    assert_numbered(chip.devices[1].as_ref().unwrap(), "S2@c1", 1);
    assert_numbered(chip.devices[4].as_ref().unwrap(), "S5@c1", 2);
    for (slot, device) in chip.devices.iter().enumerate() {
        assert_eq!(device.is_none(), slot != 1 && slot != 4, "槽位 {slot}");
    }

    // 12 个槽位、两位数的编号：编号规则要用 rest_number。rest_char 只看第一个字符，Site10 起与 Site1 重复
    let path = sheet("twelve", &site_names(1..=12));
    let config = slots_config(serde_json::json!(12), "site_minus_1", rest_number(), by_name());
    let (chip, warning) = parse_with(&config, &path).unwrap();
    assert_eq!(warning, None);
    assert_eq!(chip.devices.len(), 12);
    for (slot, device) in chip.devices.iter().enumerate() {
        assert_numbered(device.as_ref().unwrap(), &format!("S{}@c1", slot + 1), slot + 1);
    }
    let config = slots_config(serde_json::json!(12), "site_minus_1", rest_char(), by_name());
    let error = parse_full(std::slice::from_ref(&load(&config)), &path).unwrap_err();
    assert_eq!(error.message("c1"), "c1 表格的格式不受支持（器件编号重复：编号 1 出现了不止一次）");

    // 前导 0 也认
    let path = sheet("padded", &["Site03", "Site12"]);
    let config = slots_config(serde_json::json!(12), "site_minus_1", rest_number(), by_name());
    let (chip, _) = parse_with(&config, &path).unwrap();
    assert_numbered(chip.devices[2].as_ref().unwrap(), "S03@c1", 1);
    assert_numbered(chip.devices[11].as_ref().unwrap(), "S12@c1", 2);
    assert_eq!(chip.devices.iter().filter(|device| device.is_some()).count(), 2);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn more_devices_than_slots_are_skipped_with_a_warning() {
    let dir = unique_temp_dir("p1_overflow");
    // 4 个槽位，测了 6 个位置
    let path = write_sheet(&dir, "c1", &numbered_sheet(&site_names(1..=6)));
    let skipped = "c1 配置槽位数不足，多余数据已跳过（2 个器件）";
    // 按编号入槽：编号 5、6 超出槽位，跳过
    let config = slots_config(serde_json::json!(4), "site_minus_1", rest_number(), by_name());
    let (chip, warning) = parse_with(&config, &path).unwrap();
    assert_eq!(warning.as_deref(), Some(skipped));
    assert_eq!(chip.devices.len(), 4);
    for (slot, device) in chip.devices.iter().enumerate() {
        assert_numbered(device.as_ref().unwrap(), &format!("S{}@c1", slot + 1), slot + 1);
    }
    // 按顺序入槽：只留前 4 个
    let config = slots_config(serde_json::json!(4), "order", by_order(), by_name());
    let (chip, warning) = parse_with(&config, &path).unwrap();
    assert_eq!(warning.as_deref(), Some(skipped));
    assert_eq!(chip.devices.len(), 4);
    assert_numbered(chip.devices[3].as_ref().unwrap(), "S4@c1", 4);
    // 槽位数够就不提示
    let config = slots_config(serde_json::json!(6), "site_minus_1", rest_number(), by_name());
    assert_eq!(parse_with(&config, &path).unwrap().1, None);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn duplicate_device_numbers_are_rejected() {
    let dir = unique_temp_dir("p1_duplicate");
    // Site1、Site2、Site1：编号重复不是测试设备会导出的结果，不去猜哪一块是对的，整个文件不读
    let path = write_sheet(&dir, "c1", &numbered_sheet(&site_names([1, 2, 1])));
    let config = slots_config(serde_json::json!(4), "site_minus_1", rest_number(), by_name());
    let error = parse_full(std::slice::from_ref(&load(&config)), &path).unwrap_err();
    assert_eq!(error.message("c1"), "c1 表格的格式不受支持（器件编号重复：编号 1 出现了不止一次）");
    // 另一份配置读得出来就按那份算：按顺序入槽的配置不涉及编号
    let order = slots_config(serde_json::json!(3), "order", by_order(), by_name());
    let parsed = parse_full(&[load(&config), load(&order)], &path).unwrap();
    assert_eq!(parsed.chip.devices.len(), 3);
    assert_eq!(parsed.warning, None);
    // 几份配置都读不出：报原因，不只是"格式不受支持"
    let another = slots_config(serde_json::json!(8), "site_minus_1", rest_char(), by_name());
    let error = parse_full(&[load(&config), load(&another)], &path).unwrap_err();
    assert_eq!(error.message("c1"), "c1 表格的格式不受支持（器件编号重复：编号 1 出现了不止一次）");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn slot_tags_go_past_h() {
    let dir = unique_temp_dir("p1_tags");
    // 28 个器件，按槽位标签命名：A…Z 之后是 AA、AB
    let path = write_sheet(&dir, "c1", &numbered_sheet(&site_names(1..=28)));
    let mut config = slots_config(serde_json::json!("derive_blocks"), "order", by_order(), serde_json::json!({ "source": "constant", "template": "{tag}@{chip}" }));
    let (chip, warning) = parse_with(&config, &path).unwrap();
    assert_eq!(warning, None);
    assert_eq!(chip.devices.len(), 28);
    let names: Vec<&str> = chip.devices.iter().flatten().map(|device| device.name.as_str()).collect();
    assert_eq!(&names[..2], ["A@c1", "B@c1"]);
    assert_eq!(&names[24..], ["Y@c1", "Z@c1", "AA@c1", "AB@c1"]);
    // numbers 标签从 1 起
    config["device_slots"]["tags"] = serde_json::json!("numbers");
    let (chip, _) = parse_with(&config, &path).unwrap();
    let names: Vec<&str> = chip.devices.iter().flatten().map(|device| device.name.as_str()).collect();
    assert_eq!(&names[7..10], ["8@c1", "9@c1", "10@c1"]);
    assert_eq!(names[27], "28@c1");
    std::fs::remove_dir_all(&dir).ok();
}
