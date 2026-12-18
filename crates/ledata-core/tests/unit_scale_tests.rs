//! 单位换算 `performance.unit_scale`（`.session/PLAN-P2PLUS.md` 第 2.1 节）。
//! 读出的数值先乘系数，再做 transforms 与汇总。LEData 的口径：J = mA/cm²、亮度 = cd/m²、电压 = V、EQE = %

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use ledata_core::{parse_file_with, DeviceData, FormatConfig};

/// 行块、按表头文字取字段的 csv；器件名取块首格
const BASE: &str = r#"
{
  "name": "unit",
  "files": { "include": ["u-*.csv"] },
  "reader": { "kind": "text", "delimiter": "," },
  "performance": {
    "layout": { "type": "row_bands", "separator": { "type": "blank_line" } },
    "fields": { "locator": "by_header_text", "u": "Volt", "j": "J", "luminance": "Lum", "eqe": "EQE" },
    "device_name": { "source": "block_first_cell", "strip_prefix": "D", "template": "T{text}@{chip}" }
  }
}
"#;

/// `scale` 是 `unit_scale` 的内容；None 时不写
fn config(scale: Option<&str>) -> FormatConfig {
    let text = match scale {
        Some(scale) => BASE.replace("\"device_name\":", &format!("\"unit_scale\": {scale},\n    \"device_name\":")),
        None => BASE.to_string(),
    };
    FormatConfig::parse(&text).unwrap()
}

/// 每个点一个器件块：首格是器件名，随后是 V、J、L、EQE
fn write_csv(dir: &Path, stem: &str, points: &[[f64; 4]]) -> PathBuf {
    let mut text = String::from("Device,Volt,J,Lum,EQE\n");
    for (index, [u, j, l, eqe]) in points.iter().enumerate() {
        text.push_str(&format!("D{},{},{},{},{}\n\n", index + 1, u, j, l, eqe));
    }
    let path = dir.join(format!("{stem}.csv"));
    fs::write(&path, text).unwrap();
    path
}

fn read(path: &Path, config: &FormatConfig) -> Vec<DeviceData> {
    let outcome = parse_file_with(path, std::slice::from_ref(config)).unwrap();
    assert_eq!(outcome.warning, None);
    outcome.chip.devices.into_iter().flatten().collect()
}

/// 误差在相对 1e-9 以内（0.001 这类系数不是精确的二进制小数，乘出来的数带末位误差）
fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0)
}

#[test]
fn every_field_is_scaled() {
    let work = unique_temp_dir("p2p_scale");
    let path = write_csv(&work, "u-all", &[[1000.0, 0.001, 5.0, 0.0625], [2500.0, 0.125, 12.5, 0.03125]]);
    // mV → V、A/cm² → mA/cm²、cd/dm² → cd/m²、小数 → %
    let devices = read(&path, &config(Some(r#"{ "u": 0.001, "j": 1000, "luminance": 100, "eqe": 100 }"#)));
    assert_eq!(devices.len(), 2);
    let first = &devices[0];
    assert!(close(first.u[0], 1.0) && close(first.j[0], 1.0), "{} {}", first.u[0], first.j[0]);
    assert_eq!((first.luminance[0], first.eqe[0]), (500.0, 6.25));
    assert_eq!(first.name, "T1@u-all");
    let second = &devices[1];
    assert!(close(second.u[0], 2.5) && second.j[0] == 125.0, "{} {}", second.u[0], second.j[0]);
    assert_eq!((second.luminance[0], second.eqe[0]), (1250.0, 3.125));
    // 汇总也是换算后的数
    assert_eq!((second.max_j, second.max_lumi, second.max_eqe), (125.0, 1250.0, 3.125));

    // 不写 unit_scale：原值
    let plain = read(&path, &config(None));
    assert_eq!((plain[0].u[0], plain[0].j[0], plain[0].luminance[0], plain[0].eqe[0]), (1000.0, 0.001, 5.0, 0.0625));
    fs::remove_dir_all(&work).ok();
}

/// EQE 的两种表示：文件里是小数时乘 100，读出来与写成百分数的文件一样
#[test]
fn eqe_fraction_reads_like_percent() {
    let work = unique_temp_dir("p2p_eqe");
    let percent = read(&write_csv(&work, "u-percent", &[[3.0, 10.0, 100.0, 6.25]]), &config(None));
    let fraction = read(&write_csv(&work, "u-fraction", &[[3.0, 10.0, 100.0, 0.0625]]), &config(Some(r#"{ "eqe": 100 }"#)));
    assert_eq!(percent[0].eqe, [6.25]);
    assert_eq!(fraction[0].eqe, percent[0].eqe);
    assert_eq!((fraction[0].max_eqe, fraction[0].valid_eqe), (percent[0].max_eqe, percent[0].valid_eqe));
    // 只写了 eqe：别的字段是原值
    assert_eq!((fraction[0].u[0], fraction[0].j[0], fraction[0].luminance[0]), (3.0, 10.0, 100.0));
    fs::remove_dir_all(&work).ok();
}

/// 电子表格主数据文件同样换算；换算之后的负值照样被 clamp_nonneg 截成 0
#[test]
fn spreadsheet_and_transforms() {
    let work = unique_temp_dir("p2p_scale_xlsx");
    let path = work.join("u-mv.xlsx");
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    ws.write(0, 0, " Tested 2026-12-17 ").unwrap();
    for (col, text) in ["V(mV)", "J(A/cm2)", "L", "EQE(%)"].iter().enumerate() {
        ws.write(1, col as u16, *text).unwrap();
    }
    for (row, values) in [[1000.0, -0.001, 0.0, 0.0], [2000.0, 0.002, 20.0, 1.5]].iter().enumerate() {
        for (col, value) in values.iter().enumerate() {
            ws.write(row as u32 + 2, col as u16, *value).unwrap();
        }
    }
    wb.save(&path).unwrap();
    let config = FormatConfig::parse(
        r#"{ "name": "unit-x", "files": { "include": ["u-*.xlsx"] }, "reader": { "kind": "spreadsheet" }, "match": { "grid_width": 4 },
             "performance": { "layout": { "type": "whole_grid" }, "header": { "offset": 1, "size": 1 }, "fields": { "u": 0, "j": 1, "luminance": 2, "eqe": 3 },
               "unit_scale": { "u": 0.001, "j": 1000 }, "transforms": ["clamp_nonneg"], "device_name": { "source": "constant", "template": "{tag}@{chip}" } },
             "device_slots": { "count": 1, "mapping": "order", "tags": "letters" }, "empty_filter": "absent_by_layout" }"#,
    )
    .unwrap();
    let devices = read(&path, &config);
    assert_eq!(devices.len(), 1);
    assert!(devices[0].u.iter().zip([1.0, 2.0]).all(|(a, b)| close(*a, b)), "{:?}", devices[0].u);
    assert_eq!(devices[0].j[0], 0.0, "换算后的负值照样被截成 0");
    assert!(close(devices[0].j[1], 2.0), "{}", devices[0].j[1]);
    assert_eq!((devices[0].luminance[1], devices[0].eqe[1]), (20.0, 1.5));
    fs::remove_dir_all(&work).ok();
}
