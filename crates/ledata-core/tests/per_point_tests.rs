//! 逐点光谱文件（`.session/PLAN-P2PLUS.md` 第 2.3 节）：每个电压点一个文件，电压写在文件名里（通配里的 `<u>`），
//! 各文件按电压值对齐到器件的电压点上

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use ledata_core::{builtin, parse_dir_with, parse_file_with, CoreError, FormatConfig};

/// 一个文件一个器件：整张表就是那个器件（按列号取字段，所以写了 grid_width）；光谱每个电压点一个文件：
/// 首行是色度信息，之后每行"波长<TAB>强度"
const PER_POINT: &str = r#"{ "name": "per-point", "files": { "include": ["PEQE.txt"] },
  "reader": { "kind": "text", "delimiter": "," }, "match": { "grid_width": 4 },
  "performance": { "layout": { "type": "whole_grid" }, "fields": { "u": 0, "j": 1, "luminance": 2, "eqe": 3 },
    "device_name": { "source": "constant", "template": "{tag}" } },
  "spectra": {
    "container": { "kind": "external_per_point", "reader": { "kind": "text", "delimiter": "\t", "skip_lines": 1 } },
    "locate": { "strategy": "name_pattern", "stem_glob": "P*<u>V", "extensions": ["txt"] },
    "axis": "rows_wavelength", "coordinate": { "axis_column": 0, "skip_fields": 1 } },
  "device_slots": { "count": "derive_blocks", "mapping": "order", "tags": "letters" }, "empty_filter": "absent_by_layout" }"#;

fn config(text: &str) -> FormatConfig {
    FormatConfig::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"))
}

/// 一个数据文件 `PEQE.txt`：一行表头 + 每个电压点一行。J = 电压 × 10
fn write_performance(dir: &Path, points: &[f64]) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let mut text = String::from("V,J,L,EQE\n");
    for &u in points {
        text.push_str(&format!("{u},{},{},{}\n", u * 10.0, u * 100.0, u * 5.0));
    }
    let path = dir.join("PEQE.txt");
    fs::write(&path, text).unwrap();
    path
}

/// 设备起的光谱文件名：10 V 之前电压前有一个空格
fn spectrum_name(voltage: f64) -> String {
    if voltage < 10.0 { format!("P {voltage:.2}V.txt") } else { format!("P{voltage:.2}V.txt") }
}

/// 一个光谱文件：强度 = 电压 × 1000 + (波长 − 380)，从强度就能看出是哪个文件、哪个波长
fn write_spectrum(dir: &Path, name: &str, voltage: f64, wavelengths: impl IntoIterator<Item = f64>) -> PathBuf {
    let mut text = String::from("CIEx:0.3\tCIEy:0.3\tCCT:3000\tCRI:60\t\tEQE: 2.5\n");
    for wavelength in wavelengths {
        text.push_str(&format!("{wavelength}\t{}\n", voltage * 1000.0 + (wavelength - 380.0)));
    }
    let path = dir.join(name);
    fs::write(&path, text).unwrap();
    path
}

/// 各电压点的光谱行：强度 = 电压 × 1000 + (0..点数)
fn rows_of(voltages: impl IntoIterator<Item = f64>, points: usize) -> Vec<Vec<f64>> {
    voltages.into_iter().map(|voltage| (0..points).map(|k| voltage * 1000.0 + k as f64).collect()).collect()
}

/// 那个器件的光谱行、波长轴，以及提示
fn read(path: &Path, config: &FormatConfig) -> (Vec<Vec<f64>>, Vec<f64>, Option<String>) {
    let outcome = parse_file_with(path, std::slice::from_ref(config)).unwrap();
    assert_eq!(outcome.chip.devices.len(), 1);
    let device = outcome.chip.devices[0].as_ref().unwrap();
    (device.spectra.clone(), device.wavelength.clone(), outcome.warning)
}

/// 基本拼装：光谱的行与电压点一一对应，每个文件按文件名里的电压（数值）归位，不受文件名排序的影响
#[test]
fn files_line_up_with_voltage_points() {
    let work = unique_temp_dir("per_point_basic");
    let points = [0.0, 1.0, 2.0, 9.0, 10.0, 11.0];
    let file = write_performance(&work, &points);
    let wavelengths: Vec<f64> = (380..385).map(f64::from).collect();
    for &voltage in &points {
        write_spectrum(&work, &spectrum_name(voltage), voltage, wavelengths.iter().copied());
    }
    let base = config(PER_POINT);
    let outcome = parse_file_with(&file, std::slice::from_ref(&base)).unwrap();
    assert_eq!((outcome.warning, outcome.matched.config.as_str()), (None, "per-point"));
    let device = outcome.chip.devices[0].as_ref().unwrap();
    assert_eq!((outcome.chip.name.as_str(), device.name.as_str()), ("PEQE", "A"));
    // "P10.00V" 按字符串排在 "P 1.00V" 前面，按数值归到 10 V 上
    assert_eq!(device.u, points);
    assert_eq!(device.wavelength, wavelengths);
    assert_eq!(device.spectra, rows_of(points, 5));
    assert_eq!(device.max_j, 110.0);
    fs::remove_dir_all(&work).ok();
}

/// 有的电压点没有文件：那一行留 0 并提示有几个；一个文件都没有时按"缺失"处理。文案可由配置改写
#[test]
fn missing_files_leave_zero_rows_and_a_notice() {
    let work = unique_temp_dir("per_point_missing");
    let points = [0.0, 1.0, 2.0, 3.0];
    let file = write_performance(&work, &points);
    let first = write_spectrum(&work, &spectrum_name(1.0), 1.0, [380.0, 381.0]);
    let second = write_spectrum(&work, &spectrum_name(3.0), 3.0, [380.0, 381.0]);
    let base = config(PER_POINT);
    let (spectra, wavelength, warning) = read(&file, &base);
    assert_eq!(spectra, [[0.0, 0.0], [1000.0, 1001.0], [0.0, 0.0], [3000.0, 3001.0]]);
    assert_eq!(wavelength, [380.0, 381.0]);
    assert_eq!(warning.as_deref(), Some("PEQE 有 2 个电压点没有光谱文件：0 V、2 V"));

    // 一个文件都没有：与找不到光谱文件是同一回事，没有波长轴
    fs::remove_file(first).unwrap();
    fs::remove_file(second).unwrap();
    let (spectra, wavelength, warning) = read(&file, &base);
    assert!(spectra.iter().all(|row| row.is_empty()) && wavelength.is_empty());
    assert_eq!(warning.as_deref(), Some("PEQE 光谱文件缺失"));
    // 文案可以改
    let custom = config(&PER_POINT.replace(
        "\"axis\": \"rows_wavelength\"",
        "\"check\": { \"warnings\": { \"missing\": \"没有逐点光谱\" } }, \"axis\": \"rows_wavelength\"",
    ));
    assert_eq!(read(&file, &custom).2.as_deref(), Some("PEQE 没有逐点光谱"));
    fs::remove_dir_all(&work).ok();
}

/// 读不出、结构不对的文件各提示一次（不影响别的文件）；读不出、对不上的电压点按缺失计
#[test]
fn unreadable_and_mismatched_files_are_notices() {
    let work = unique_temp_dir("per_point_unreadable");
    let points = [0.0, 1.0, 2.0, 3.0];
    let file = write_performance(&work, &points);
    let zero = write_spectrum(&work, &spectrum_name(0.0), 0.0, [380.0]);
    write_spectrum(&work, &spectrum_name(3.0), 3.0, [380.0]);
    // 读不出：不是合法的 UTF-8
    fs::write(work.join(spectrum_name(1.0)), [0xFF, b'\n', b'3', b'8', b'0']).unwrap();
    // 结构不对：三个字段（像是两个电压点）
    fs::write(work.join(spectrum_name(2.0)), "CIEx:0.3\n380\t0.1\t0.2\n381\t0.1\t0.2\n").unwrap();
    let base = config(PER_POINT);
    let (spectra, _, warning) = read(&file, &base);
    assert_eq!(spectra, [[0.0], [0.0], [0.0], [3000.0]]);
    assert_eq!(warning.as_deref(), Some("PEQE 光谱文件缺失；PEQE 光谱文件不匹配；PEQE 有 2 个电压点没有光谱文件：1 V、2 V"));

    // 只有表头行的文件也是结构不对；读不出的文件多了，同一种提示仍然只有一条
    fs::write(work.join(spectrum_name(2.0)), "CIEx:0.3\n").unwrap();
    fs::remove_file(zero).unwrap();
    fs::write(work.join(spectrum_name(0.0)), [0xFF, b'\n']).unwrap();
    let (_, _, warning) = read(&file, &base);
    assert_eq!(warning.as_deref(), Some("PEQE 光谱文件缺失；PEQE 光谱文件不匹配；PEQE 有 3 个电压点没有光谱文件：0 V、1 V、2 V"));

    // 一个文件都没读出来：只剩读不出的提示（文案可以改）
    fs::remove_file(work.join(spectrum_name(2.0))).unwrap();
    fs::remove_file(work.join(spectrum_name(3.0))).unwrap();
    assert_eq!(read(&file, &base).2.as_deref(), Some("PEQE 光谱文件缺失"));
    let custom = config(&PER_POINT.replace(
        "\"axis\": \"rows_wavelength\"",
        "\"check\": { \"warnings\": { \"unreadable\": \"光谱文件读不出\" } }, \"axis\": \"rows_wavelength\"",
    ));
    assert_eq!(read(&file, &custom).2.as_deref(), Some("PEQE 光谱文件读不出"));
    fs::remove_dir_all(&work).ok();
}

/// `<u>` 处不是数字的文件、扩展名不对的文件都不算光谱文件
#[test]
fn files_without_a_voltage_in_their_name_are_ignored() {
    let work = unique_temp_dir("per_point_capture");
    let file = write_performance(&work, &[1.0]);
    write_spectrum(&work, "P xV.txt", 1.0, [380.0]);
    write_spectrum(&work, "P NaNV.txt", 1.0, [380.0]);
    write_spectrum(&work, "P 1.00V.csv", 1.0, [380.0]);
    let (spectra, wavelength, warning) = read(&file, &config(PER_POINT));
    assert!(spectra.iter().all(|row| row.is_empty()) && wavelength.is_empty());
    assert_eq!(warning.as_deref(), Some("PEQE 光谱文件缺失"));
    // 扩展名不限的时候，那个 csv 也算
    let any = config(&PER_POINT.replace(", \"extensions\": [\"txt\"]", ""));
    let (spectra, _, warning) = read(&file, &any);
    assert_eq!(spectra, [[1000.0]]);
    assert_eq!(warning, None);
    fs::remove_dir_all(&work).ok();
}

/// 每个文件归到数值最接近的电压点上，容差默认是相邻电压点最小间距的一半（可用 align.tolerance 改）；
/// 一个电压点只取一个文件
#[test]
fn nearest_file_within_tolerance() {
    let work = unique_temp_dir("per_point_tolerance");
    let points = [0.0, 1.0, 2.0];
    let file = write_performance(&work, &points);
    // 离 1 V 近、离别的点远
    write_spectrum(&work, "P 1.30V.txt", 1.3, [380.0]);
    // 两个文件都在 2 V 附近：取数值更接近的 P 2.00V
    write_spectrum(&work, "P 2.20V.txt", 2.2, [380.0]);
    write_spectrum(&work, "P 2.00V.txt", 2.0, [380.0]);
    let base = config(PER_POINT);
    let (spectra, _, warning) = read(&file, &base);
    assert_eq!(spectra, [[0.0], [1300.0], [2000.0]]);
    assert_eq!(warning.as_deref(), Some("PEQE 有 1 个电压点没有光谱文件：0 V"));

    // 容差写小了：P 1.30V 离 1 V 有 0.3 V，超出了
    let with_tolerance = |tolerance: &str| {
        config(&PER_POINT.replace(
            "\"axis\": \"rows_wavelength\"",
            &format!("\"axis\": \"rows_wavelength\", \"align\": {{ \"tolerance\": {tolerance} }}"),
        ))
    };
    let (spectra, _, warning) = read(&file, &with_tolerance("0.1"));
    assert_eq!(spectra, [[0.0], [0.0], [2000.0]]);
    assert_eq!(warning.as_deref(), Some("PEQE 有 2 个电压点没有光谱文件：0 V、1 V"));

    // 电压点密（间距 0.3 V）而光谱文件稀（每 0.5 V 一个）：默认容差只有 0.15 V，P 0.50V 对不上；放宽就对上了
    let sparse = work.join("sparse");
    let file = write_performance(&sparse, &[0.0, 0.3, 1.0]);
    for voltage in [0.0, 0.5, 1.0] {
        write_spectrum(&sparse, &spectrum_name(voltage), voltage, [380.0]);
    }
    let (spectra, _, warning) = read(&file, &base);
    assert_eq!(spectra, [[0.0], [0.0], [1000.0]]);
    assert_eq!(warning.as_deref(), Some("PEQE 有 1 个电压点没有光谱文件：0.3 V"));
    let (spectra, _, warning) = read(&file, &with_tolerance("0.5"));
    assert_eq!(spectra, [[0.0], [500.0], [1000.0]]);
    assert_eq!(warning, None);

    // 只有一个电压点：等于要求电压相等
    let single = work.join("single");
    let file = write_performance(&single, &[3.0]);
    write_spectrum(&single, "P 3.10V.txt", 3.1, [380.0]);
    assert_eq!(read(&file, &base).2.as_deref(), Some("PEQE 有 1 个电压点没有光谱文件：3 V"));
    write_spectrum(&single, "P 3.00V.txt", 3.0, [380.0]);
    assert_eq!(read(&file, &base).0, [[3000.0]]);
    fs::remove_dir_all(&work).ok();
}

/// 各文件的波长点数不一：以第一个读出的文件为准，短的补 0、长的截断；波长窗口照常裁，不够窗口算结构不对
#[test]
fn files_of_different_lengths_and_window() {
    let work = unique_temp_dir("per_point_lengths");
    let points = [1.0, 2.0, 10.0];
    let file = write_performance(&work, &points);
    // 文件名的次序：P 1.00V、P 2.00V、P10.00V（空格排在数字前面）
    write_spectrum(&work, "P 1.00V.txt", 1.0, (380..386).map(f64::from));
    write_spectrum(&work, "P 2.00V.txt", 2.0, (380..391).map(f64::from));
    write_spectrum(&work, "P10.00V.txt", 10.0, (380..396).map(f64::from));
    let (spectra, wavelength, warning) = read(&file, &config(PER_POINT));
    assert_eq!(wavelength, (380..386).map(f64::from).collect::<Vec<_>>());
    assert_eq!(spectra, rows_of(points, 6));
    assert_eq!(warning, None);

    // 波长窗口 [382, 385)
    let windowed = config(&PER_POINT.replace("\"axis\": \"rows_wavelength\"", "\"axis\": \"rows_wavelength\", \"window\": [2, 5]"));
    let (spectra, wavelength, warning) = read(&file, &windowed);
    assert_eq!(wavelength, [382.0, 383.0, 384.0]);
    assert_eq!(spectra, [[1002.0, 1003.0, 1004.0], [2002.0, 2003.0, 2004.0], [10002.0, 10003.0, 10004.0]]);
    assert_eq!(warning, None);

    // 窗口超出了文件里的波长点数：每个文件都算结构不对
    let beyond = config(&PER_POINT.replace("\"axis\": \"rows_wavelength\"", "\"axis\": \"rows_wavelength\", \"window\": [0, 20]"));
    let (spectra, wavelength, warning) = read(&file, &beyond);
    assert!(spectra.iter().all(|row| row.is_empty()) && wavelength.is_empty());
    assert_eq!(warning.as_deref(), Some("PEQE 光谱文件不匹配"));
    fs::remove_dir_all(&work).ok();
}

/// 另一种形态：csv 文件，第一行是波长表头、第二行是强度（axis = rows_voltage）；文件名里是小数电压也认
#[test]
fn csv_files_with_a_wavelength_header() {
    let work = unique_temp_dir("per_point_csv");
    let points = [0.0, 1.0, 2.5];
    let file = write_performance(&work, &points);
    for voltage in points {
        let values = (0..3).map(|k| voltage * 1000.0 + f64::from(k)).map(|value| value.to_string()).collect::<Vec<_>>().join(",");
        fs::write(work.join(format!("spec_{voltage}.csv")), format!("380,381,382\n{values}\n")).unwrap();
    }
    // 文件名里没有数字的、数字后面还有别的文字的，都不算
    fs::write(work.join("spec_x.csv"), "380,381,382\n9,9,9\n").unwrap();
    fs::write(work.join("spec_1.00V.csv"), "380,381,382\n9,9,9\n").unwrap();
    let base = config(
        &PER_POINT
            .replace(
                r#""container": { "kind": "external_per_point", "reader": { "kind": "text", "delimiter": "\t", "skip_lines": 1 } }"#,
                r#""container": { "kind": "external_per_point", "reader": { "kind": "text", "delimiter": "," } }"#,
            )
            .replace(
                r#""locate": { "strategy": "name_pattern", "stem_glob": "P*<u>V", "extensions": ["txt"] }"#,
                r#""locate": { "strategy": "name_pattern", "stem_glob": "spec_<u>", "extensions": ["csv"] }"#,
            )
            .replace(r#""axis": "rows_wavelength", "coordinate": { "axis_column": 0, "skip_fields": 1 }"#, r#""coordinate": { "axis_row": 0, "data_start_row": 1 }"#),
    );
    assert_eq!(base.spectra.locate.as_ref().and_then(|locate| locate.stem_glob.as_deref()), Some("spec_<u>"));
    let (spectra, wavelength, warning) = read(&file, &base);
    assert_eq!(wavelength, [380.0, 381.0, 382.0]);
    assert_eq!(spectra, rows_of(points, 3));
    assert_eq!(warning, None);

    // 一个文件里有两个电压点（两行强度）：结构不对
    fs::write(work.join("spec_1.csv"), "380,381,382\n1000,1001,1002\n9,9,9\n").unwrap();
    let (spectra, _, warning) = read(&file, &base);
    assert_eq!(spectra, [[0.0, 1.0, 2.0], [0.0, 0.0, 0.0], [2500.0, 2501.0, 2502.0]]);
    assert_eq!(warning.as_deref(), Some("PEQE 光谱文件不匹配；PEQE 有 1 个电压点没有光谱文件：1 V"));
    fs::remove_dir_all(&work).ok();
}

/// 光谱文件名用正则写（`stem_regex`，电压在 `u` 组里）：与通配的写法读出的光谱相同；
/// 正则能写出通配写不出的规则——这里通配 `P*<u>V` 连带负号的电压也认，正则不认
#[test]
fn a_regex_rule_reads_the_same_as_the_glob() {
    let work = unique_temp_dir("per_point_regex");
    let points = [0.0, 1.0, 2.0, 9.0, 10.0, 11.0];
    let file = write_performance(&work, &points);
    let wavelengths: Vec<f64> = (380..385).map(f64::from).collect();
    for &voltage in &points {
        write_spectrum(&work, &spectrum_name(voltage), voltage, wavelengths.iter().copied());
    }
    // 带负号的文件结构不对（一行里有两个强度值，像是两个电压点）：通配认下它，多一条"不匹配"的提示；正则根本不看它
    fs::write(work.join("P-3.00V.txt"), "CIEx:0.3	CIEy:0.3	CCT:3000	CRI:60		EQE: 2.5
380	9	9
381	9	9
").unwrap();
    let by_glob = read(&file, &config(PER_POINT));
    let by_regex = read(&file, &config(&PER_POINT.replace("\"stem_glob\": \"P*<u>V\"", "\"stem_regex\": \"P ?(?<u>[0-9.]+)V\"")));
    assert_eq!(by_regex, (rows_of(points, 5), wavelengths.clone(), None));
    assert_eq!(by_glob, (rows_of(points, 5), wavelengths, Some("PEQE 光谱文件不匹配".to_string())));
    fs::remove_dir_all(&work).ok();
}

/// 电子表格的主数据文件也能配逐点的文本光谱
#[test]
fn spreadsheet_performance_with_text_spectra() {
    let work = unique_temp_dir("per_point_xlsx");
    let points = [0.0, 1.0, 2.0];
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    for (col, text) in ["V", "J", "L", "EQE"].iter().enumerate() {
        ws.write(0, col as u16, *text).unwrap();
    }
    for (row, &u) in points.iter().enumerate() {
        ws.write(row as u32 + 1, 0, u).unwrap();
        ws.write(row as u32 + 1, 1, u).unwrap();
        ws.write(row as u32 + 1, 2, u * 100.0).unwrap();
        ws.write(row as u32 + 1, 3, 5.0).unwrap();
    }
    let path = work.join("c1.xlsx");
    wb.save(&path).unwrap();
    for &voltage in &points {
        write_spectrum(&work, &spectrum_name(voltage), voltage, [380.0, 381.0]);
    }
    let config = config(&PER_POINT.replace(r#""include": ["PEQE.txt"]"#, r#""include": ["*.xlsx"]"#).replace(r#""kind": "text", "delimiter": "," }, "match""#, r#""kind": "spreadsheet" }, "match""#));
    let outcome = parse_file_with(&path, std::slice::from_ref(&config)).unwrap();
    let device = outcome.chip.devices[0].as_ref().unwrap();
    assert_eq!((outcome.chip.name.as_str(), device.j.as_slice(), device.spectra.as_slice()), ("c1", points.as_slice(), rows_of(points, 2).as_slice()));
    assert_eq!(outcome.warning, None);
    fs::remove_dir_all(&work).ok();
}

/// 读过的光谱文件是附属文件：打开文件夹时不再把它们当主数据文件去试别的配置（ISSUES #21）
#[test]
fn consumed_files_are_not_tried_in_directory_mode() {
    let work = unique_temp_dir("per_point_consumed");
    let points = [0.0, 1.0, 2.0];
    write_performance(&work, &points);
    for &voltage in &points {
        write_spectrum(&work, &spectrum_name(voltage), voltage, [380.0]);
    }
    // 只有内置配置：数据文件、光谱文件都读不出来
    assert!(matches!(parse_dir_with(&work, builtin::configs()), Err(CoreError::NoSupportedData)));
    // 加上这份配置：光谱文件被它读过，不再各报一次"格式不受支持"
    let mut configs = builtin::configs().to_vec();
    configs.push(config(PER_POINT));
    let outcome = parse_dir_with(&work, &configs).unwrap();
    assert!(outcome.errors.is_empty() && outcome.warnings.is_empty(), "{:?} {:?}", outcome.errors, outcome.warnings);
    let matched = &outcome.matched[0];
    assert_eq!((matched.config.as_str(), matched.stem.as_str(), outcome.chips.len()), ("per-point", "PEQE", 1));
    assert_eq!(outcome.chips[0].devices[0].as_ref().unwrap().spectra, rows_of(points, 1));
    fs::remove_dir_all(&work).ok();
}
