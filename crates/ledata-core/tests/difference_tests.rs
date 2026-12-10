//! 差异清单回归（.session/PARITY-MAP.md §6、§8 的 D1–D13）。
//! 这些输入在被替换的旧解析器上会崩溃、丢数据或给出错位数据，引擎给出的是确认过的行为；
//! 本文件把它们逐条钉住。

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use ledata_core::{parse_file, Chip, DeviceData};

/// 新格式样例的文件名主干
const STEM: &str = "20260101 000000,Data,c1";
/// 与之配套的光谱文件名主干
const SPEC: &str = "20260101 000000,VASpectrum,c1";

/// (名称, U, J, 亮度, EQE)
type Point = (&'static str, f64, f64, f64, f64);

fn site(name: &'static str, u: f64) -> Option<Point> {
    Some((name, u, 0.1, 10.0, 5.0))
}

fn blank() -> Option<Point> {
    None
}

/// 新格式 xlsx：表头之下的行序列自定，None 是全空行；`top_margin` 是表头上方的空行数
fn write_new_layout(dir: &Path, rows: &[Option<Point>], top_margin: u32) -> PathBuf {
    let path = dir.join(format!("{STEM}.xlsx"));
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    let at = |row: usize| top_margin + row as u32;
    for (col, text) in ["Site", "VOLT(V)", "CURR(mA)", "CD", "PDCURR(A)", "Luminance", "EQE(%)"].iter().enumerate() {
        ws.write(at(0), col as u16, *text).unwrap();
    }
    for (index, row) in rows.iter().enumerate() {
        if let Some((name, u, j, lumi, eqe)) = row {
            ws.write(at(index + 1), 0, *name).unwrap();
            ws.write(at(index + 1), 1, *u).unwrap();
            ws.write(at(index + 1), 3, *j).unwrap();
            ws.write(at(index + 1), 5, *lumi).unwrap();
            ws.write(at(index + 1), 6, *eqe).unwrap();
        }
    }
    wb.save(&path).unwrap();
    path
}

fn csv(values: &[f64]) -> String {
    values.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")
}

/// 光谱文件：首行是表头，其后每个元素是"前缀字段 + 强度"一行
fn write_spectra(dir: &Path, stem: &str, header: &str, rows: &[(&str, Vec<f64>)]) -> PathBuf {
    let mut content = String::from(header);
    for (prefix, intensities) in rows {
        content.push('\n');
        content.push_str(prefix);
        content.push(',');
        content.push_str(&csv(intensities));
    }
    content.push('\n');
    let path = dir.join(format!("{stem}.csv"));
    fs::write(&path, content).unwrap();
    path
}

/// 8 个器件、每个 `points` 个电压点
fn old_devices(points: usize) -> Vec<OldDeviceSpec> {
    (0..8)
        .map(|d| OldDeviceSpec {
            u: (0..points).map(|i| i as f64).collect(),
            j: vec![0.1 * (d as f64 + 1.0); points],
            lumi: vec![10.0 * (d as f64 + 1.0); points],
            eqe: vec![5.0; points],
        })
        .collect()
}

fn device(chip: &Chip, slot: usize) -> &DeviceData {
    chip.devices[slot].as_ref().expect("该槽位应有器件")
}

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap()
}

fn unsupported() -> String {
    format!("{STEM} 表格的格式不受支持")
}

fn missing() -> String {
    format!("{STEM} 光谱文件缺失")
}

fn mismatch() -> String {
    format!("{STEM} 光谱文件不匹配")
}

// ---------- 光谱文件（D1–D3） ----------

/// D1：光谱文件不是 UTF-8 → 按配置（UTF-8）解不出来，等同读不了
#[test]
fn d1_spectra_file_not_utf8_warns_missing() {
    let dir = unique_temp_dir("diff_d1a");
    let path = write_new_layout(&dir, &[site("Site1", 0.0), site("Site1", 1.0)], 0);
    // GBK 编码的"你好"：不是合法的 UTF-8
    let mut content: Vec<u8> = b"SiteNumber,Voltage(V),\xc4\xe3\xba\xc3,401\n".to_vec();
    content.extend_from_slice(b"Site1,0,1\nSite1,1,2\n");
    fs::write(dir.join(format!("{SPEC}.csv")), content).unwrap();

    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning, Some(missing()));
    let device = device(&chip, 0);
    assert_eq!(device.u, vec![0.0, 1.0]);
    assert!(device.wavelength.is_empty());
    assert_eq!(device.spectra, vec![Vec::<f64>::new(), Vec::<f64>::new()]);
    fs::remove_dir_all(&dir).ok();
}

/// D1：名字匹配的条目是个目录（读不了）
#[test]
fn d1_spectra_entry_is_a_directory_warns_missing() {
    let dir = unique_temp_dir("diff_d1b");
    let path = write_new_layout(&dir, &[site("Site1", 0.0)], 0);
    fs::create_dir(dir.join(SPEC)).unwrap();

    let (_, warning) = parse_file(&path).unwrap();
    assert_eq!(warning, Some(missing()));
    fs::remove_dir_all(&dir).ok();
}

/// D2：光谱文件里没有换行符
#[test]
fn d2_spectra_file_without_newline_warns_mismatch() {
    let dir = unique_temp_dir("diff_d2");
    let path = write_new_layout(&dir, &[site("Site1", 0.0)], 0);
    fs::write(dir.join(format!("{SPEC}.csv")), "SiteNumber,Voltage(V),400").unwrap();

    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning, Some(mismatch()));
    assert!(device(&chip, 0).wavelength.is_empty());
    fs::remove_dir_all(&dir).ok();
}

/// D3：波长表头丢弃前 2 个字段后一个波长都没有，或不足 770 个点；恰好 770 个点可用
#[test]
fn d3_short_wavelength_header_warns_mismatch() {
    let dir = unique_temp_dir("diff_d3");
    let path = write_new_layout(&dir, &[site("Site1", 0.0)], 0);
    let rows = [("Site1,0", full_intensities(0, 0))];

    // 只有 2 个字段
    write_spectra(&dir, SPEC, "SiteNumber,Voltage(V)", &rows);
    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning, Some(mismatch()));
    assert!(device(&chip, 0).wavelength.is_empty());

    // 769 个点：差一个也不行
    let header = format!("SiteNumber,Voltage(V),{}", csv(&full_wavelength()[..769]));
    write_spectra(&dir, SPEC, &header, &rows);
    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning, Some(mismatch()));
    assert!(device(&chip, 0).spectra[0].is_empty());

    // 恰好 770 个点：窗口 [115, 770) 取满 655 个
    let header = format!("SiteNumber,Voltage(V),{}", csv(&full_wavelength()[..770]));
    write_spectra(&dir, SPEC, &header, &rows);
    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning, None);
    let device = device(&chip, 0);
    assert_eq!(device.wavelength, full_wavelength()[115..770]);
    assert_eq!(device.spectra[0], full_intensities(0, 0)[115..770]);
    fs::remove_dir_all(&dir).ok();
}

// ---------- 器件名与 sheet 名（D4–D6） ----------

/// D4：编号不是一位数字，或是 0，或去掉前 4 个字符后没有字符可用
#[test]
fn d4_unusable_device_number_fails() {
    let dir = unique_temp_dir("diff_d4");
    for name in ["Site0", "SiteX", "Site"] {
        let path = write_new_layout(&dir, &[site(name, 0.0)], 0);
        let err = parse_file(&path).unwrap_err();
        assert_eq!(err.to_string(), unsupported(), "{name}");
    }
    fs::remove_dir_all(&dir).ok();
}

/// D16：编号超出配置的槽位数（8 个槽位，编号 9）。旧实现整个文件解析失败；
/// 现在超出的器件跳过并提示，其余照常
#[test]
fn d16_device_number_beyond_slots_is_skipped() {
    let dir = unique_temp_dir("diff_d16");
    let rows = [site("Site1", 0.0), blank(), site("Site9", 1.0)];
    let (chip, warning) = parse_file(&write_new_layout(&dir, &rows, 0)).unwrap();
    assert_eq!(device(&chip, 0).u, vec![0.0]);
    assert!(chip.devices[1..].iter().all(Option::is_none));
    // 与光谱缺失的提示连在一起
    assert_eq!(warning, Some(format!("{STEM} 光谱文件缺失；{STEM} 配置槽位数不足，多余数据已跳过（1 个器件）")));
    fs::remove_dir_all(&dir).ok();
}

/// D5：块首格不足 4 个字符，或转不出文本（布尔）
#[test]
fn d5_unusable_block_first_cell_fails() {
    let dir = unique_temp_dir("diff_d5");
    let path = write_new_layout(&dir, &[site("abc", 0.0)], 0);
    assert_eq!(parse_file(&path).unwrap_err().to_string(), unsupported());

    let path = dir.join(format!("{STEM}.xlsx"));
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    ws.write(0, 0, "Site").unwrap();
    ws.write_boolean(1, 0, true).unwrap();
    ws.write(1, 1, 0.0).unwrap();
    ws.write(1, 3, 0.1).unwrap();
    ws.write(1, 5, 10.0).unwrap();
    ws.write(1, 6, 5.0).unwrap();
    wb.save(&path).unwrap();
    assert_eq!(parse_file(&path).unwrap_err().to_string(), unsupported());
    fs::remove_dir_all(&dir).ok();
}

/// D6：旧格式 sheet 名不足 4 个字符
#[test]
fn d6_short_sheet_name_fails() {
    let dir = unique_temp_dir("diff_d6");
    let path = write_old_format_custom(&dir, "ca", &old_devices(2), &[("abc", 2), ("SiteB", 2)], false);
    assert_eq!(parse_file(&path).unwrap_err().to_string(), "ca 表格的格式不受支持");
    fs::remove_dir_all(&dir).ok();
}

// ---------- 布局（D7、D10、D12） ----------

/// D7：块间多个空行、末尾空行——按实际空行切块，结果与规整布局一致
#[test]
fn d7_extra_blank_rows_do_not_shift_blocks() {
    let regular = [site("Site1", 0.0), site("Site1", 1.0), blank(), site("Site2", 0.0), site("Site2", 1.0)];
    let spaced = [
        site("Site1", 0.0), site("Site1", 1.0), blank(), blank(), site("Site2", 0.0), site("Site2", 1.0), blank(), blank(),
    ];
    let plain = unique_temp_dir("diff_d7a");
    let wide = unique_temp_dir("diff_d7b");
    let a = parse_file(&write_new_layout(&plain, &regular, 0)).unwrap().0;
    let b = parse_file(&write_new_layout(&wide, &spaced, 0)).unwrap().0;
    assert_eq!(json(&a), json(&b));
    assert_eq!(device(&b, 0).name, "S1@c1");
    assert_eq!(device(&b, 0).u, vec![0.0, 1.0]);
    assert_eq!(device(&b, 1).name, "S2@c1");
    assert_eq!(device(&b, 1).u, vec![0.0, 1.0]);
    fs::remove_dir_all(&plain).ok();
    fs::remove_dir_all(&wide).ok();
}

/// D14：块内出现首格为空的行，器件在该处被切开（D7 的切块规则），两块编号相同。
/// 编号重复不是测试设备会导出的结果：不去猜哪一块是对的，整个文件不读，报错时说明原因。
/// 旧实现按"先标记、后按序填充"，静默只留前一块
#[test]
fn d14_duplicate_device_number_is_rejected() {
    let dir = unique_temp_dir("diff_d14");
    let rows = [site("Site1", 0.0), blank(), site("Site1", 1.0)];
    let err = parse_file(&write_new_layout(&dir, &rows, 0)).unwrap_err();
    assert_eq!(err.to_string(), format!("{STEM} 表格的格式不受支持（器件编号重复：编号 1 出现了不止一次）"));
    fs::remove_dir_all(&dir).ok();
}

/// D10：表头之下有行、但一个数据块都没有（首格全空）→ 解析失败
#[test]
fn d10_no_data_block_fails() {
    let dir = unique_temp_dir("diff_d10");
    let path = dir.join(format!("{STEM}.xlsx"));
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    ws.write(0, 0, "Site").unwrap();
    // 两行的首格为空，其余列有数
    for row in 1..=2 {
        ws.write(row, 1, row as f64).unwrap();
        ws.write(row, 5, 10.0).unwrap();
    }
    wb.save(&path).unwrap();
    assert_eq!(parse_file(&path).unwrap_err().to_string(), unsupported());
    fs::remove_dir_all(&dir).ok();
}

/// D12：已用区域不从 A1 开始（表头上方有标题行）——按相对坐标读取，结果与从 A1 开始的一致
#[test]
fn d12_used_range_offset_from_a1_is_parsed() {
    let rows = [site("Site1", 0.0), site("Site1", 1.0)];
    let plain = unique_temp_dir("diff_d12a");
    let shifted = unique_temp_dir("diff_d12b");
    let a = parse_file(&write_new_layout(&plain, &rows, 0)).unwrap().0;
    let b = parse_file(&write_new_layout(&shifted, &rows, 2)).unwrap().0;
    assert_eq!(json(&a), json(&b));
    fs::remove_dir_all(&plain).ok();
    fs::remove_dir_all(&shifted).ok();
}

// ---------- 光谱文件定位（D11） ----------

/// D11：多个光谱文件匹配同一芯片 → 取文件名排序后的第一个
#[test]
fn d11_multiple_spectra_files_pick_first_by_name() {
    let dir = unique_temp_dir("diff_d11");
    let path = write_new_layout(&dir, &[site("Site1", 0.0)], 0);
    let header = format!("SiteNumber,Voltage(V),{}", csv(&full_wavelength()));
    // 按名字排在前的是日期更早的那个，内容故意不同
    let sorted_first: Vec<f64> = full_intensities(0, 0).iter().map(|v| v + 1000.0).collect();
    write_spectra(&dir, SPEC, &header, &[("Site1,0", full_intensities(0, 0))]);
    write_spectra(&dir, "00000000 000000,VASpectrum,c1", &header, &[("Site1,0", sorted_first.clone())]);

    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning, None);
    assert_eq!(device(&chip, 0).spectra[0][0], sorted_first[115]);
    fs::remove_dir_all(&dir).ok();
}

// ---------- 旧格式（D8、D9、D13） ----------

/// D8：后面的光谱 sheet 比首个光谱 sheet 高 → 按较短的截断
#[test]
fn d8_taller_spectra_sheet_is_truncated() {
    let dir = unique_temp_dir("diff_d8");
    let path = write_old_format_custom(&dir, "c8", &old_devices(2), &[("SiteA", 3), ("SiteB", 5)], false);
    let chip = parse_file(&path).unwrap().0;
    let wavelength = vec![500.0, 501.0, 502.0];
    assert_eq!(device(&chip, 0).wavelength, wavelength);
    assert_eq!(device(&chip, 1).name, "B@c8");
    assert_eq!(device(&chip, 1).wavelength, wavelength);
    assert_eq!(device(&chip, 1).spectra, vec![vec![0.0, 0.1, 0.2], vec![1.0, 1.1, 1.2]]);
    fs::remove_dir_all(&dir).ok();
}

/// D9：工作簿里一个 sheet 都没有
#[test]
fn d9_workbook_without_sheets_fails() {
    let dir = unique_temp_dir("diff_d9");
    let path = dir.join(format!("{STEM}.xlsx"));
    let mut wb = rust_xlsxwriter::Workbook::new();
    wb.save(&path).unwrap();
    assert_eq!(parse_file(&path).unwrap_err().to_string(), unsupported());
    fs::remove_dir_all(&dir).ok();
}

/// D13：器件清单只来自性能数据，光谱是附加数据。
/// 旧格式主表之后没有任何 sheet（只有性能数据；旧实现返回零器件的空芯片）
/// → 8 个器件照常返回、光谱为空，并提示光谱数据缺失——与新格式找不到光谱文件是同一种情况
#[test]
fn d13_old_format_without_spectra_returns_performance() {
    let dir = unique_temp_dir("diff_d13a");
    let path = write_old_format_custom(&dir, "c13", &old_devices(2), &[], false);
    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning, Some("c13 光谱数据缺失".to_string()));
    assert_eq!(chip.name, "c13");
    let names: Vec<&str> = chip.devices.iter().map(|d| d.as_ref().unwrap().name.as_str()).collect();
    assert_eq!(names, ["A@c13", "B@c13", "C@c13", "D@c13", "E@c13", "F@c13", "G@c13", "H@c13"]);
    let device = device(&chip, 7);
    assert_eq!(device.u, vec![0.0, 1.0]);
    assert_eq!(device.luminance, vec![80.0, 80.0]);
    assert!(device.wavelength.is_empty());
    assert_eq!(device.spectra, vec![Vec::<f64>::new(), Vec::<f64>::new()]);
    fs::remove_dir_all(&dir).ok();
}

/// D13：光谱 sheet 在，但没有数据行（只有表头）→ 同样按光谱缺失处理并提示；
/// 光谱行数以首个有数据的 sheet 为准，没有数据行的器件补 0
#[test]
fn d13_spectra_sheets_without_data_rows() {
    let dir = unique_temp_dir("diff_d13b");
    // 第 1 个 sheet 有 1 行数据，第 2 个只有表头，其余器件没有 sheet
    let path = write_old_format_custom(&dir, "c13", &old_devices(2), &[("SiteA", 1), ("SiteB", 0)], false);
    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning, Some("c13 光谱数据缺失".to_string()));
    assert_eq!(device(&chip, 0).wavelength, vec![500.0]);
    assert_eq!(device(&chip, 0).spectra, vec![vec![0.0], vec![1.0]]);
    assert_eq!(device(&chip, 1).wavelength, vec![0.0]);
    assert_eq!(device(&chip, 7).wavelength, vec![0.0]);
    fs::remove_dir_all(&dir).ok();
}

/// D13：光谱齐全时没有提示，名字仍取自 sheet 名
#[test]
fn d13_complete_spectra_do_not_warn() {
    let dir = unique_temp_dir("diff_d13c");
    let sheets = [("SiteA", 2), ("UnitB1", 2), ("SiteC", 2), ("SiteD", 2), ("SiteE", 2), ("SiteF", 2), ("SiteG", 2), ("SiteH", 2)];
    let path = write_old_format_custom(&dir, "c13", &old_devices(2), &sheets, false);
    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning, None);
    assert_eq!(device(&chip, 1).name, "B1@c13");
    assert_eq!(device(&chip, 7).name, "H@c13");
    fs::remove_dir_all(&dir).ok();
}
