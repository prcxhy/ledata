mod common;

use common::*;
use ledata_core::{
    chip_spectra_at, device_spectrum_at, matches_site, nearest_voltage_index, parse_dir,
    parse_file, Chip,
};

fn approx(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

// ---------- 新格式 ----------

#[test]
fn new_format_full_parse() {
    let dir = unique_temp_dir("new_full");
    let devices: Vec<NewDeviceSpec> = (0..2)
        .map(|d| NewDeviceSpec {
            site_name: format!("Site{}", d + 1),
            u: vec![0.0, 1.0, 2.0],
            j: vec![0.1, 0.2, 0.3].into_iter().map(|v| v * (d as f64 + 1.0)).collect(),
            lumi: vec![0.0, 10.0, 20.0].into_iter().map(|v| v * (d as f64 + 1.0)).collect(),
            eqe: vec![0.0, 5.0, 4.0].into_iter().map(|v| v * (d as f64 + 1.0)).collect(),
        })
        .collect();
    let wl = full_wavelength();
    let rows: Vec<Vec<f64>> = (0..2)
        .flat_map(|d| (0..3usize).map(move |i| full_intensities(d, i)))
        .collect();
    let path = write_new_format(&dir, "c1", &devices, Some((&wl, &rows)));

    let (chip, warning) = parse_file(&path).unwrap();
    assert!(warning.is_none());
    assert_eq!(chip.name, "c1");
    assert_eq!(chip.devices.len(), 8); // 固定 8 槽位

    let d0 = chip.devices[0].as_ref().unwrap();
    assert_eq!(d0.name, "S1@c1");
    assert!(d0.is_vis);
    assert_eq!(d0.u, vec![0.0, 1.0, 2.0]);
    assert_eq!(d0.luminance, vec![0.0, 10.0, 20.0]);
    assert_eq!(d0.max_j, 0.3);
    assert_eq!(d0.max_lumi, 20.0);
    assert_eq!(d0.max_eqe, 5.0);
    // 光谱窗口：全量第 115 点起 655 点
    assert_eq!(d0.wavelength.len(), VIS_SLICE_LEN);
    approx(d0.wavelength[0], wl[VIS_SLICE_START]);
    assert_eq!(d0.spectra.len(), 3);
    assert_eq!(d0.spectra[0].len(), VIS_SLICE_LEN);
    approx(d0.spectra[0][0], full_intensities(0, 0)[VIS_SLICE_START]);
    approx(d0.spectra[2][654], full_intensities(0, 2)[VIS_SLICE_START + 654]);

    // 槽位 2..7 为空
    assert!(chip.devices.iter().skip(2).all(|d| d.is_none()));

    let d1 = chip.devices[1].as_ref().unwrap();
    assert_eq!(d1.name, "S2@c1");
    assert_eq!(d1.max_lumi, 40.0);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn new_format_missing_spectra_warns() {
    let dir = unique_temp_dir("new_missing");
    let devices: Vec<NewDeviceSpec> = (0..2)
        .map(|d| NewDeviceSpec {
            site_name: format!("Site{}", d + 1),
            u: vec![0.0, 1.0],
            j: vec![0.1, 0.2],
            lumi: vec![0.0, 1.0],
            eqe: vec![0.0, 1.0],
        })
        .collect();
    let path = write_new_format(&dir, "c2", &devices, None);

    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning.unwrap(), "20260101 000000,Data,c2 光谱文件缺失");
    let d0 = chip.devices[0].as_ref().unwrap();
    assert!(d0.wavelength.is_empty());
    assert!(d0.spectra.iter().all(|row| row.is_empty()));
    // 性能数据不受光谱缺失影响
    assert_eq!(d0.u, vec![0.0, 1.0]);

    // 无光谱时消费层返回 None
    assert!(device_spectrum_at(d0, 0, 1.0).is_none());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn new_format_spectra_row_mismatch_warns() {
    let dir = unique_temp_dir("new_mismatch");
    let devices: Vec<NewDeviceSpec> = (0..2)
        .map(|d| NewDeviceSpec {
            site_name: format!("Site{}", d + 1),
            u: vec![0.0, 1.0],
            j: vec![0.1, 0.2],
            lumi: vec![0.0, 1.0],
            eqe: vec![0.0, 1.0],
        })
        .collect();
    let wl = full_wavelength();
    // 只给一半行数（2 行，应为 4 行）→ 不匹配
    let rows: Vec<Vec<f64>> = vec![full_intensities(0, 0), full_intensities(0, 1)];
    let path = write_new_format(&dir, "c3", &devices, Some((&wl, &rows)));

    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning.unwrap(), "20260101 000000,Data,c3 光谱文件不匹配");
    let d0 = chip.devices[0].as_ref().unwrap();
    assert!(d0.wavelength.is_empty());

    std::fs::remove_dir_all(&dir).ok();
}

// ---------- 旧格式 ----------

#[test]
fn old_format_full_parse_with_empty_device() {
    let dir = unique_temp_dir("old_full");
    let devices: Vec<OldDeviceSpec> = (0..8)
        .map(|d| OldDeviceSpec {
            u: vec![0.0, 1.0, 2.0],
            j: vec![0.1, 0.2, 0.3].into_iter().map(|v| v * (d as f64 + 1.0)).collect(),
            lumi: vec![0.0, 10.0, 20.0].into_iter().map(|v| v * (d as f64 + 1.0)).collect(),
            eqe: vec![0.0, 5.0, 4.0],
        })
        .collect();
    let path = write_old_format(&dir, "old1", &devices, Some(7));

    let (chip, warning) = parse_file(&path).unwrap();
    assert!(warning.is_none()); // 旧格式光谱内嵌，无 warning 通道
    assert_eq!(chip.name, "old1");
    assert_eq!(chip.devices.len(), 8);
    assert!(chip.devices[7].is_none()); // 全 0 器件被过滤

    let d0 = chip.devices[0].as_ref().unwrap();
    assert_eq!(d0.name, "A@old1");
    assert!(d0.is_vis);
    assert_eq!(d0.u, vec![0.0, 1.0, 2.0]);
    assert_eq!(d0.max_j, 0.3);
    // 光谱：spc=4 个波长点 × 3 个电压
    assert_eq!(d0.wavelength, vec![500.0, 501.0, 502.0, 503.0]);
    assert_eq!(d0.spectra.len(), 3);
    assert_eq!(d0.spectra[0].len(), 4);
    approx(d0.spectra[0][0], 0.0);
    approx(d0.spectra[2][3], (2 * 10 + 3) as f64 * 0.002);

    let d6 = chip.devices[6].as_ref().unwrap();
    assert_eq!(d6.name, "G@old1");
    assert_eq!(d6.max_j, 0.3 * 7.0);

    std::fs::remove_dir_all(&dir).ok();
}

// ---------- 格式回退 ----------

#[test]
fn fallback_from_old_to_new() {
    // 文件名含逗号（新格式命名）但主表宽度 10：旧格式宽度校验拒绝 → 新格式解析
    let dir = unique_temp_dir("fallback");
    let devices: Vec<NewDeviceSpec> = vec![NewDeviceSpec {
        site_name: "Site1".into(),
        u: vec![0.0, 1.0],
        j: vec![0.1, 0.2],
        lumi: vec![0.0, 1.0],
        eqe: vec![0.0, 1.0],
    }];
    let path = write_new_format(&dir, "c9", &devices, None);

    let (chip, warning) = parse_file(&path).unwrap();
    // 未提供光谱文件 → 忠实行为：出现"光谱文件缺失"warning
    assert_eq!(warning.unwrap(), "20260101 000000,Data,c9 光谱文件缺失");
    assert_eq!(chip.name, "c9");
    assert!(chip.devices[0].is_some());
    std::fs::remove_dir_all(&dir).ok();
}

// ---------- parse_dir ----------

#[test]
fn parse_dir_mixed_formats_and_errors() {
    let dir = unique_temp_dir("dir_mixed");
    let devices: Vec<NewDeviceSpec> = vec![NewDeviceSpec {
        site_name: "Site1".into(),
        u: vec![0.0, 1.0],
        j: vec![0.1, 0.2],
        lumi: vec![0.0, 1.0],
        eqe: vec![0.0, 1.0],
    }];
    write_new_format(&dir, "cb", &devices, None);

    let old_devices: Vec<OldDeviceSpec> = (0..8)
        .map(|d| OldDeviceSpec {
            u: vec![0.0, 1.0],
            j: vec![0.1, 0.2],
            lumi: vec![0.0, 1.0],
            eqe: vec![0.0, 1.0],
        })
        .collect();
    write_old_format(&dir, "ca", &old_devices, None);

    // 不在候选扩展名里的文件被忽略
    std::fs::write(dir.join("notes.pdf"), "ignore me").unwrap();
    // 数据文件夹里混入的无关 txt：按文本格式尝试，失败后照常报出来（文件夹的洁净由用户负责）
    std::fs::write(dir.join("notes.txt"), "ignore me").unwrap();

    let outcome = parse_dir(&dir).unwrap();
    assert_eq!(outcome.chips.len(), 2);
    assert_eq!(outcome.warnings, vec!["20260101 000000,Data,cb 光谱文件缺失".to_string()]);
    assert_eq!(outcome.errors, vec!["notes 表格的格式不受支持".to_string()]);
    let names: Vec<&str> = outcome.chips.iter().map(|c| c.name.as_str()).collect();
    assert!(names.contains(&"ca"));
    assert!(names.contains(&"cb"));

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn parse_dir_empty_dir_errors() {
    let dir = unique_temp_dir("dir_empty");
    let err = parse_dir(&dir).unwrap_err();
    assert_eq!(err.to_string(), "该目录为空");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn parse_dir_without_candidates_errors_as_empty() {
    // 忠实行为：目录内没有任何受支持扩展名的文件时即报"该目录为空"
    let dir = unique_temp_dir("dir_nosupp");
    std::fs::write(dir.join("a.bin"), "x").unwrap();
    let err = parse_dir(&dir).unwrap_err();
    assert_eq!(err.to_string(), "该目录为空");
    std::fs::remove_dir_all(&dir).ok();
}

/// txt 在候选之列（内置文本格式）：无关的 txt 解析失败，目录里又没有别的数据时报"没有找到"
#[test]
fn parse_dir_with_only_unrelated_text_reports_no_supported_data() {
    let dir = unique_temp_dir("dir_only_txt");
    std::fs::write(dir.join("a.txt"), "x").unwrap();
    let err = parse_dir(&dir).unwrap_err();
    assert_eq!(err.to_string(), "该目录下没有找到符合支持格式的数据表格");
    std::fs::remove_dir_all(&dir).ok();
}

// ---------- 消费层 ----------

fn hand_device(name: &str, u: Vec<f64>, spectra: Vec<Vec<f64>>) -> ledata_core::DeviceData {
    ledata_core::DeviceData {
        name: name.into(),
        is_vis: true,
        wavelength: vec![300.0, 400.0, 500.0],
        u: u.clone(),
        j: vec![0.0; u.len()],
        luminance: vec![0.0; u.len()],
        eqe: vec![0.0; u.len()],
        spectra,
        max_j: 0.0,
        max_lumi: 0.0,
        max_eqe: 0.0,
        valid_eqe: 0.0,
        leak_j: 0.0,
    }
}

#[test]
fn nearest_voltage_index_matches() {
    assert_eq!(nearest_voltage_index(&[0.0, 1.0, 2.0, 3.0], 2.1), 2);
    assert_eq!(nearest_voltage_index(&[0.0, 1.0, 2.0, 3.0], -5.0), 0);
    assert_eq!(nearest_voltage_index(&[0.0, 1.0, 2.0, 3.0], 9.0), 3);
    // 并列取先出现者
    assert_eq!(nearest_voltage_index(&[1.0, 2.0, 3.0], 2.5), 1);
    assert_eq!(nearest_voltage_index(&[], 1.0), 0);
}

#[test]
fn device_and_chip_spectra_at() {
    let chip = Chip {
        name: "c".into(),
        devices: vec![
            Some(hand_device("S1A@c", vec![0.0, 3.0, 3.5], vec![vec![1.0; 3], vec![2.0; 3], vec![3.0; 3]])),
            None,
            Some(hand_device("S2A@c", vec![0.0, 2.0], vec![vec![4.0; 3], vec![5.0; 3]])),
        ],
    };

    // Device 级
    let pt = device_spectrum_at(chip.devices[0].as_ref().unwrap(), 0, 3.4).unwrap();
    assert_eq!(pt.matched_index, 2);
    approx(pt.matched_voltage, 3.5);
    assert_eq!(pt.values, vec![3.0; 3]);
    assert_eq!(pt.slot, 0);

    // Chip 级：各自匹配（目标 1.9：器件0 u=[0,3,3.5]→index1(3.0)，器件2 u=[0,2]→index1(2.0)）
    let pts = chip_spectra_at(&chip, 1.9, None);
    assert_eq!(pts.len(), 2);
    assert_eq!(pts[0].matched_index, 1);
    assert_eq!(pts[0].values, vec![2.0; 3]);
    assert_eq!(pts[1].matched_index, 1);
    assert_eq!(pts[1].values, vec![5.0; 3]);

    // site 过滤（宽松匹配）
    let pts = chip_spectra_at(&chip, 1.9, Some("2A"));
    assert_eq!(pts.len(), 1);
    assert_eq!(pts[0].device_name, "S2A@c");
    let pts = chip_spectra_at(&chip, 1.9, Some("s2a@c"));
    assert_eq!(pts.len(), 1);
    assert!(matches_site("S2A@chip", "2a"));

    // 空槽位跳过；spectra 缺失返回 None
    assert!(device_spectrum_at(chip.devices[1].as_ref().unwrap_or(&ledata_core::DeviceData {
        name: "x".into(), is_vis: true, u: vec![], j: vec![], luminance: vec![], eqe: vec![],
        wavelength: vec![], spectra: vec![], max_j: 0.0, max_lumi: 0.0, max_eqe: 0.0,
        valid_eqe: 0.0, leak_j: 0.0,
    }), 1, 1.0).is_none());
}

#[test]
fn chip_summary_shape() {
    let chip = Chip {
        name: "c".into(),
        devices: vec![
            Some(hand_device("S1A@c", vec![0.5, 3.5], vec![vec![1.0; 3], vec![2.0; 3]])),
            None,
        ],
    };
    let s = chip.summary(None);
    assert_eq!(s.name, "c");
    assert_eq!(s.devices.len(), 2);
    assert!(s.devices[1].is_none());
    let d = s.devices[0].as_ref().unwrap();
    assert_eq!(d.slot, 0);
    assert_eq!(d.name, "S1A@c");
    assert_eq!(d.n_points, 2);
    approx(d.u_min, 0.5);
    approx(d.u_max, 3.5);
    assert!(d.spectra.is_none());

    let s = chip.summary(Some(3.0));
    let d = s.devices[0].as_ref().unwrap();
    let sp = d.spectra.as_ref().unwrap();
    approx(sp.requested_voltage, 3.0);
    approx(sp.matched_voltage, 3.5);
    assert_eq!(sp.matched_index, 1);
}

// ---------- GUI JSON 契约（字段名快照） ----------

#[test]
fn json_contract_field_names() {
    let dir = unique_temp_dir("contract");
    let devices: Vec<NewDeviceSpec> = vec![NewDeviceSpec {
        site_name: "Site1".into(),
        u: vec![0.0, 1.0],
        j: vec![0.1, 0.2],
        lumi: vec![0.0, 1.0],
        eqe: vec![0.0, 1.0],
    }];
    let path = write_new_format(&dir, "cc", &devices, None);
    let (chip, _) = parse_file(&path).unwrap();
    let json = serde_json::to_string(&chip).unwrap();
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let d = &v["devices"][0];
    for key in ["name", "is_vis", "u", "j", "luminance", "eqe", "wavelength", "spectra", "max_j", "max_lumi", "max_eqe", "valid_eqe", "leak_j"] {
        assert!(d.get(key).is_some(), "missing key: {key}");
    }
    assert!(v.get("name").is_some());
    std::fs::remove_dir_all(&dir).ok();
}

// ---------- ISSUES #5：panic 点转错误通道 ----------

/// 损坏/非 xlsx → parse_file 返回 UnsupportedFormat（不 panic）
#[test]
fn broken_workbook_errors_gracefully() {
    let dir = unique_temp_dir("broken");
    let path = dir.join("broken.xlsx");
    std::fs::write(&path, b"this is not a zip archive").unwrap();
    let err = parse_file(&path).unwrap_err();
    assert_eq!(err.to_string(), "broken 表格的格式不受支持");
    std::fs::remove_dir_all(&dir).ok();
}

/// 旧格式主表 height < 2 → usize 下溢修复：Err 而非 panic（文件名含逗号走完整回退链）
#[test]
fn thin_sheet_errors_gracefully() {
    let dir = unique_temp_dir("thin");
    let path = dir.join("20260101 000000,Data,thin.xlsx");
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    ws.write(0, 0, "header only").unwrap();
    wb.save(&path).unwrap();

    let err = parse_file(&path).unwrap_err();
    // 错误文案用完整 file_stem（与 GUI 口径一致）
    assert_eq!(err.to_string(), "20260101 000000,Data,thin 表格的格式不受支持");
    std::fs::remove_dir_all(&dir).ok();
}

/// 无关命名的普通 xlsx（文件名无两个逗号）→ Err 而非 split 越界 panic
#[test]
fn irrelevant_named_workbook_errors_gracefully() {
    let dir = unique_temp_dir("irrelevant");
    let path = dir.join("数据备份.xlsx");
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    ws.write(0, 0, "x").unwrap();
    ws.write(1, 0, "y").unwrap();
    ws.write(2, 0, "z").unwrap();
    wb.save(&path).unwrap();

    let err = parse_file(&path).unwrap_err();
    assert_eq!(err.to_string(), "数据备份 表格的格式不受支持");
    std::fs::remove_dir_all(&dir).ok();
}

/// 目录批量：正常 chip 与无关/损坏文件混合 → 1 chip + errors 两条，不 panic
#[test]
fn parse_dir_mixed_with_irrelevant_files_reports_errors() {
    let dir = unique_temp_dir("dir_mixed_bad");

    let devices: Vec<NewDeviceSpec> = vec![NewDeviceSpec {
        site_name: "Site1".into(),
        u: vec![0.0, 1.0],
        j: vec![0.1, 0.2],
        lumi: vec![0.0, 1.0],
        eqe: vec![0.0, 1.0],
    }];
    write_new_format(&dir, "ok1", &devices, None);

    let plain = dir.join("数据备份.xlsx");
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    ws.write(0, 0, "x").unwrap();
    ws.write(1, 0, "y").unwrap();
    wb.save(&plain).unwrap();

    let broken = dir.join("broken.xlsx");
    std::fs::write(&broken, b"not a zip").unwrap();

    let outcome = parse_dir(&dir).unwrap();
    assert_eq!(outcome.chips.len(), 1);
    assert_eq!(outcome.chips[0].name, "ok1");
    // ok1 未提供光谱文件 → 忠实行为：光谱缺失 warning
    assert_eq!(outcome.warnings, vec!["20260101 000000,Data,ok1 光谱文件缺失".to_string()]);
    assert_eq!(outcome.errors.len(), 2);
    assert!(outcome.errors.iter().all(|e| e.ends_with("表格的格式不受支持")));
    assert!(outcome.errors.iter().any(|e| e.starts_with("数据备份")));
    assert!(outcome.errors.iter().any(|e| e.starts_with("broken")));

    std::fs::remove_dir_all(&dir).ok();
}

// ---------- 旧格式语料补充（对照表 §1 的缺口）----------

#[test]
fn old_format_infrared_variant() {
    let dir = unique_temp_dir("old_ir");
    let devices: Vec<OldDeviceSpec> = (0..8)
        .map(|d| OldDeviceSpec {
            u: vec![0.0, 1.0, 2.0],
            j: vec![0.1, 0.2, 0.3].into_iter().map(|v| v * (d as f64 + 1.0)).collect(),
            lumi: vec![0.0, 10.0, 20.0].into_iter().map(|v| v * (d as f64 + 1.0)).collect(),
            eqe: vec![0.0, 5.0, 4.0].into_iter().map(|v| v * (d as f64 + 1.0)).collect(),
        })
        .collect();
    let path = write_old_format_ex(&dir, "oldir", &devices, None, OldVariant { infrared: true, sheet_count: 8 });

    let (chip, warning) = parse_file(&path).unwrap();
    assert!(warning.is_none());
    assert_eq!(chip.devices.len(), 8);
    assert!(chip.devices.iter().all(|d| d.as_ref().map_or(true, |d| !d.is_vis)));
    let d5 = chip.devices[5].as_ref().unwrap();
    // 红外：第 6 个列块（起点 55）的辐照度落在 luminance 字段，EQE/J 的列位与可见光不同
    assert_eq!(d5.name, "F@oldir");
    assert_eq!(d5.u, vec![0.0, 1.0, 2.0]);
    assert_eq!(d5.j, vec![0.1 * 6.0, 0.2 * 6.0, 0.3 * 6.0]);
    assert_eq!(d5.luminance, vec![0.0, 60.0, 120.0]);
    assert_eq!(d5.eqe, vec![0.0, 30.0, 24.0]);
    // 光谱 sheet 的组织与可见光相同
    assert_eq!(d5.wavelength, vec![500.0, 501.0, 502.0, 503.0]);
    assert_eq!(d5.spectra.len(), 3);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn old_format_fewer_spectra_sheets_than_bands() {
    // 只有 3 个光谱 sheet：器件清单来自 8 个列块。前 3 个器件带光谱，后 5 个光谱为空并给出提示（对照表 D13）
    let dir = unique_temp_dir("old_few");
    let devices: Vec<OldDeviceSpec> = (0..8)
        .map(|d| OldDeviceSpec {
            u: vec![d as f64, d as f64 + 1.0, d as f64 + 2.0],
            j: vec![0.5; 3],
            lumi: vec![0.0, 10.0, 20.0],
            eqe: vec![0.0, 5.0, 4.0],
        })
        .collect();
    let path = write_old_format_ex(&dir, "few", &devices, None, OldVariant { infrared: false, sheet_count: 3 });

    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning.as_deref(), Some("few 光谱数据缺失"));
    let names: Vec<&str> = chip.devices.iter().map(|d| d.as_ref().unwrap().name.as_str()).collect();
    assert_eq!(names, ["A@few", "B@few", "C@few", "D@few", "E@few", "F@few", "G@few", "H@few"]);
    let d2 = chip.devices[2].as_ref().unwrap();
    assert_eq!(d2.u, vec![2.0, 3.0, 4.0]); // 第 3 个列块
    assert_eq!(d2.wavelength, vec![500.0, 501.0, 502.0, 503.0]);
    // 没有光谱 sheet 的器件：性能数据照常，光谱与同芯片其他器件等长、补 0
    let d7 = chip.devices[7].as_ref().unwrap();
    assert_eq!(d7.u, vec![7.0, 8.0, 9.0]);
    assert_eq!(d7.max_lumi, 20.0);
    assert_eq!(d7.wavelength, vec![0.0; 4]);
    assert_eq!(d7.spectra.len(), 3);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn old_format_more_spectra_sheets_than_bands() {
    // 10 个光谱 sheet：器件清单只有 8 个列块，多出的 sheet 不产生器件
    let dir = unique_temp_dir("old_many");
    let devices: Vec<OldDeviceSpec> = (0..8)
        .map(|d| OldDeviceSpec {
            u: vec![0.0, 1.0, 2.0],
            j: vec![0.1, 0.2, 0.3].into_iter().map(|v| v * (d as f64 + 1.0)).collect(),
            lumi: vec![0.0, 10.0, 20.0].into_iter().map(|v| v * (d as f64 + 1.0)).collect(),
            eqe: vec![0.0, 5.0, 4.0],
        })
        .collect();
    let path = write_old_format_ex(&dir, "many", &devices, None, OldVariant { infrared: false, sheet_count: 10 });

    let (chip, warning) = parse_file(&path).unwrap();
    assert!(warning.is_none());
    assert_eq!(chip.devices.len(), 8);
    assert_eq!(chip.devices[7].as_ref().unwrap().name, "H@many");
    assert!(chip.devices.iter().all(|d| d.is_some()));
    std::fs::remove_dir_all(&dir).ok();
}
