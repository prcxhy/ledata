//! 电子表格族（方案 P0.6）：同一份新格式数据分别存成 xlsx / xls / xlsm / xlsb / ods，
//! 按扩展名分派给 calamine 的各个读取器，经内置配置解析的结果必须一致。
//! 夹具由 `tests/fixtures/family/generate.py` 生成（xls / xlsm / xlsb 为 Excel 另存，ods 按 ODF 规范手写）。

mod common;

use std::path::{Path, PathBuf};

use ledata_core::{Chip, parse_file, supported_extensions};

const EXTENSIONS: [&str; 5] = ["xlsx", "xls", "xlsm", "xlsb", "ods"];
const MISSING: &str = "20260101 000000,Data,fam 光谱文件缺失";

fn fixture(extension: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/family").join(format!("20260101 000000,Data,fam.{extension}"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ledata_family_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn every_spreadsheet_format_parses_the_same() {
    // 只用内置配置：不去读开发机上配置目录里的用户配置
    common::isolate_config_dir();
    // 打开对话框的文件类型跟着可用配置走
    assert_eq!(supported_extensions(), ["xlsx", "xls", "xlsm", "xlsb", "ods", "txt", "tsv"]);

    let (expected, warning): (Chip, _) = parse_file(&fixture("xlsx")).unwrap();
    assert_eq!(warning.as_deref(), Some(MISSING));
    // 结果不是空的：三个器件、四个电压点，性能数据落在各自的列上
    assert_eq!(expected.name, "fam");
    let names: Vec<&str> = expected.devices.iter().flatten().map(|device| device.name.as_str()).collect();
    assert_eq!(names, ["S1@fam", "S2@fam", "S3@fam"]);
    let third = expected.devices[2].as_ref().unwrap();
    assert_eq!(third.u, vec![0.0, 1.0, 2.0, 3.0]);
    assert_eq!(third.j, vec![0.9, 1.0, 1.1, 1.2]);
    assert_eq!(third.luminance, vec![80.0, 90.0, 100.0, 110.0]);
    assert_eq!(third.eqe, vec![8.0, 9.0, 10.0, 11.0]);

    let reference = serde_json::to_string(&expected).unwrap();
    for extension in &EXTENSIONS[1..] {
        let (chip, warning) = parse_file(&fixture(extension)).unwrap_or_else(|e| panic!("{extension}：{e}"));
        assert_eq!(warning.as_deref(), Some(MISSING), "{extension}");
        assert_eq!(serde_json::to_string(&chip).unwrap(), reference, "{extension}");
    }
}

#[test]
fn file_names_match_without_regard_to_case() {
    common::isolate_config_dir();
    // Windows 的文件名不区分大小写：大写扩展名的数据文件以前会被当成不支持的格式
    let dir = temp_dir("case");
    let upper = dir.join("20260101 000000,Data,fam.XLSX");
    std::fs::copy(fixture("xlsx"), &upper).unwrap();
    let (chip, warning): (Chip, _) = parse_file(&upper).unwrap();
    assert_eq!(warning.as_deref(), Some(MISSING));
    assert_eq!(chip.name, "fam");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn unreadable_spreadsheets_are_reported_gracefully() {
    common::isolate_config_dir();
    // 扩展名在支持范围内、内容却不是表格：报"格式不受支持"，不 panic
    let dir = temp_dir("broken");
    let path = dir.join("broken.xls");
    std::fs::write(&path, b"not a spreadsheet").unwrap();
    let error = parse_file(&path).unwrap_err().to_string();
    assert_eq!(error, "broken 表格的格式不受支持");
    std::fs::remove_dir_all(&dir).ok();
}
