//! 对拍：同一份输入分别交给旧实现（super）与配置化引擎，要求输出逐字节一致。
//! 覆盖范围见 .session/PARITY-MAP.md §1。旧模块经确认删除时，本文件一并删除。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rayon::iter::{IntoParallelRefIterator, ParallelIterator};

use super::{legacy_parse_dir, legacy_parse_file};
use crate::{parse_dir as engine_parse_dir, parse_file as engine_parse_file};

#[path = "../../tests/common/mod.rs"]
mod common;

use common::*;

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap()
}

/// 同一文件分别用旧实现与引擎解析，要求逐字节一致
fn assert_same_file(path: &Path) {
    let legacy = legacy_parse_file(path);
    let engine = engine_parse_file(path);
    match (&legacy, &engine) {
        (Ok((a, wa)), Ok((b, wb))) => {
            assert_eq!(json(a), json(b), "芯片数据不一致：{}", path.display());
            assert_eq!(wa, wb, "warning 不一致：{}", path.display());
        }
        (Err(a), Err(b)) => assert_eq!(a.to_string(), b.to_string(), "错误文案不一致：{}", path.display()),
        _ => panic!("成败不一致：{}\n旧实现：{legacy:?}\n引擎：{engine:?}", path.display()),
    }
}

fn assert_same_dir(dir: &Path) {
    let legacy = legacy_parse_dir(dir);
    let engine = engine_parse_dir(dir);
    match (&legacy, &engine) {
        (Ok(a), Ok(b)) => {
            assert_eq!(json(&a.chips), json(&b.chips), "目录解析结果不一致：{}", dir.display());
            assert_eq!(a.warnings, b.warnings);
            assert_eq!(a.errors, b.errors);
        }
        (Err(a), Err(b)) => assert_eq!(a.to_string(), b.to_string(), "错误文案不一致：{}", dir.display()),
        _ => panic!("成败不一致：{}\n旧实现：{legacy:?}\n引擎：{engine:?}", dir.display()),
    }
}

// ---------- 新格式 ----------

/// 首点负值与零亮度、末点电压下跌：覆盖截负值、EQE 门控与电压截断
fn new_devices(sites: &[usize], points: usize) -> Vec<NewDeviceSpec> {
    sites.iter().enumerate().map(|(d, site)| NewDeviceSpec {
        site_name: format!("Site{site}"),
        u: (0..points).map(|i| if i + 1 == points { 0.1 } else { i as f64 }).collect(),
        j: (0..points).map(|i| if i == 0 { -0.5 } else { 0.1 * (d as f64 + 1.0) + i as f64 * 0.01 }).collect(),
        lumi: (0..points).map(|i| if i == 0 { 0.0 } else { 10.0 * (d as f64 + 1.0) + i as f64 }).collect(),
        eqe: (0..points).map(|i| if i == 0 { -3.0 } else { 5.0 + i as f64 * 0.1 }).collect(),
    }).collect()
}

fn new_case(tag: &str, sites: &[usize], points: usize, spectra: bool) -> PathBuf {
    let dir = unique_temp_dir(tag);
    let devices = new_devices(sites, points);
    let (wavelength, rows): (Vec<f64>, Vec<Vec<f64>>) = if spectra {
        (full_wavelength(), (0..sites.len()).flat_map(|d| (0..points).map(move |i| full_intensities(d, i))).collect())
    } else {
        (Vec::new(), Vec::new())
    };
    let path = write_new_format(&dir, "c1", &devices, spectra.then_some((wavelength.as_slice(), rows.as_slice())));
    assert_same_file(&path);
    fs::remove_dir_all(&dir).ok();
    path
}

#[test]
fn new_format() {
    new_case("p_new_1", &[1], 1, true);
    new_case("p_new_2", &[1, 2], 2, true);
    new_case("p_new_gap", &[2, 5, 8], 3, true);
    new_case("p_new_all", &[1, 2, 3, 4, 5, 6, 7, 8], 5, true);
    // 块顺序与位点顺序不一致；位点编号重复
    new_case("p_new_rev", &[8, 3, 1], 3, true);
    new_case("p_new_dup", &[4, 4, 6], 3, true);
    // 光谱缺失
    new_case("p_new_nospc", &[1, 2], 3, false);
}

#[test]
fn new_format_spectra_mismatch() {
    let dir = unique_temp_dir("p_new_mismatch");
    let devices = new_devices(&[1, 2, 3], 4);
    // 只给一半的行
    let rows: Vec<Vec<f64>> = (0..6).map(|k| full_intensities(k / 4, k % 4)).collect();
    let path = write_new_format(&dir, "c9", &devices, Some((full_wavelength().as_slice(), rows.as_slice())));
    assert_same_file(&path);
    fs::remove_dir_all(&dir).ok();
}

// ---------- 旧格式 ----------

fn old_devices(n: usize) -> Vec<OldDeviceSpec> {
    (0..n).map(|d| OldDeviceSpec {
        u: vec![0.0, 1.0, 0.1], // 末点电压下跌
        j: vec![-0.5, 0.1 * (d as f64 + 1.0), 0.2 * (d as f64 + 1.0)],
        lumi: vec![0.0, 10.0 * (d as f64 + 1.0), 20.0 * (d as f64 + 1.0)],
        eqe: vec![-3.0, 5.0, 4.0],
    }).collect()
}

/// 自定义夹具用的 4 个电压点的器件：末点电压下跌、首点负值与零亮度
fn old_devices_custom(n: usize) -> Vec<OldDeviceSpec> {
    (0..n).map(|d| OldDeviceSpec {
        u: vec![0.0, 1.0, 2.0, 0.1],
        j: vec![-0.5, 0.1 * (d as f64 + 1.0), 0.1 * (d as f64 + 1.0), 0.1 * (d as f64 + 1.0)],
        lumi: vec![0.0, 11.0 + 10.0 * d as f64, 12.0 + 10.0 * d as f64, 13.0 + 10.0 * d as f64],
        eqe: vec![-3.0, 5.0, 5.1, 5.2],
    }).collect()
}

#[test]
fn old_format() {
    let dir = unique_temp_dir("p_old");
    // 可见光（含空器件）；红外；光谱 sheet 少于或多于列块
    let path = write_old_format_ex(&dir, "vis", &old_devices(8), Some(3), OldVariant { infrared: false, sheet_count: 8 });
    assert_same_file(&path);
    let path = write_old_format_ex(&dir, "ir", &old_devices(8), None, OldVariant { infrared: true, sheet_count: 8 });
    assert_same_file(&path);
    let path = write_old_format_ex(&dir, "few", &old_devices(8), None, OldVariant { infrared: false, sheet_count: 3 });
    assert_same_file(&path);
    let path = write_old_format_ex(&dir, "many", &old_devices(8), None, OldVariant { infrared: false, sheet_count: 10 });
    assert_same_file(&path);
    // 第二个光谱 sheet 更矮；sheet 名带多位编号；数字以文本存储
    let path = write_old_format_custom(
        &dir, "custom", &old_devices_custom(8),
        &[("DeviceA1", 5), ("SiteB", 3), ("SiteC", 5), ("SiteD", 5), ("SiteE", 5), ("SiteF", 5), ("SiteG", 5), ("SiteH", 5)],
        true,
    );
    assert_same_file(&path);
    fs::remove_dir_all(&dir).ok();
}

// ---------- 目录与真实样例 ----------

#[test]
fn directory_mixed() {
    let dir = unique_temp_dir("p_dir");
    write_old_format_ex(&dir, "vis", &old_devices(8), Some(2), OldVariant { infrared: false, sheet_count: 8 });
    write_old_format_ex(&dir, "ir", &old_devices(8), None, OldVariant { infrared: true, sheet_count: 8 });
    write_new_format(&dir, "c1", &new_devices(&[1, 2], 3), None);
    // 无关命名与损坏的文件
    let plain = dir.join("数据备份.xlsx");
    let mut wb = rust_xlsxwriter::Workbook::new();
    wb.add_worksheet().write(0, 0, "x").unwrap();
    wb.save(&plain).unwrap();
    fs::write(dir.join("broken.xlsx"), b"not a zip").unwrap();
    fs::write(dir.join("notes.csv"), "ignored").unwrap();
    assert_same_dir(&dir);
    fs::remove_dir_all(&dir).ok();
}

/// 真实样例目录：取 pytest 解析 `.session/fixtures` 下快捷方式后留下的缓存；缓存不存在时跳过
fn real_sample_dirs() -> Option<Vec<PathBuf>> {
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.session/fixtures/resolved.json");
    let text = fs::read_to_string(&cache).ok()?;
    let map: BTreeMap<String, String> = serde_json::from_str(&text).ok()?;
    let dirs: Vec<PathBuf> = map.into_values().filter_map(|target| { let path = PathBuf::from(target); path.is_dir().then_some(path) }).collect();
    (!dirs.is_empty()).then_some(dirs)
}

#[test]
fn real_samples() {
    let Some(dirs) = real_sample_dirs() else {
        eprintln!("真实样例缓存不可用，跳过（先跑一次 crates/ledata-py 的 pytest）");
        return;
    };
    for dir in dirs {
        let mut files: Vec<PathBuf> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.to_string_lossy().ends_with(".xlsx"))
            .collect();
        files.sort();
        assert!(!files.is_empty(), "{}", dir.display());
        files.par_iter().for_each(|file| assert_same_file(file));
        assert_same_dir(&dir);
        // 规模写进输出，对拍覆盖面一目了然（--nocapture 可见）
        let outcome = engine_parse_dir(&dir).ok();
        eprintln!(
            "真实样例 {}：{} 个 xlsx，{} 个解析成功，{} 条 warning，{} 条 error",
            dir.display(),
            files.len(),
            outcome.as_ref().map_or(0, |o| o.chips.len()),
            outcome.as_ref().map_or(0, |o| o.warnings.len()),
            outcome.as_ref().map_or(0, |o| o.errors.len()),
        );
    }
}
