//! 目录层级（`.session/PLAN-P2PLUS.md` 第 2.2 节）：按深度找数据文件、片名与器件名取自目录名或文件名主干、
//! 片名取自目录名时"那个目录就是片子"（同一个目录的数据文件合成一片）

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use ledata_core::{builtin, parse_dir_with, parse_file_with, CoreError, DirOutcome, FormatConfig};

/// 一个文件一个器件：整张表就是一个器件，按列号取字段（所以写了 grid_width）；片名取所在目录；
/// 打开文件夹时连子目录一起找
const POINT: &str = r#"{ "name": "point", "files": { "include": ["PEQE.txt"], "depth": 1 },
  "reader": { "kind": "text", "delimiter": "," }, "match": { "grid_width": 4 },
  "chip_name": { "source": "dir_name" },
  "performance": { "layout": { "type": "whole_grid" }, "fields": { "u": 0, "j": 1, "luminance": 2, "eqe": 3 },
    "device_name": { "source": "constant", "template": "{tag}@{chip}" } },
  "device_slots": { "count": "derive_blocks", "mapping": "order", "tags": "letters" }, "empty_filter": "absent_by_layout" }"#;

const CHIP_BY_DIR: &str = r#""chip_name": { "source": "dir_name" }"#;
const TAG_NAME: &str = r#""device_name": { "source": "constant", "template": "{tag}@{chip}" }"#;
const BY_ORDER: &str = r#""count": "derive_blocks", "mapping": "order""#;
/// 器件名取所在目录、去掉前缀 D 得到编号
const DIR_NAME: &str = r#""device_name": { "source": "dir_name", "strip_prefix": "D", "template": "{text}@{chip}" }, "site_number": { "from": "rest_number" }"#;

fn config(text: &str) -> FormatConfig {
    FormatConfig::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"))
}

/// 一个数据文件：一行表头 + 两个电压点。J 的值各文件不同，用来认出读的是哪个文件
fn write(dir: &Path, name: &str, j: f64) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, format!("V,J,L,EQE\n0,0,0,0\n3,{j},100,5\n")).unwrap();
    path
}

fn chip_names(outcome: &DirOutcome) -> Vec<String> {
    outcome.chips.iter().map(|chip| chip.name.clone()).collect()
}

fn names(outcome: &DirOutcome) -> Vec<Vec<String>> {
    outcome.chips.iter().map(|chip| chip.devices.iter().flatten().map(|device| device.name.clone()).collect()).collect()
}

fn max_j(outcome: &DirOutcome) -> Vec<Vec<f64>> {
    outcome.chips.iter().map(|chip| chip.devices.iter().flatten().map(|device| device.max_j).collect()).collect()
}

/// 片子的次序取决于目录的迭代顺序：比较前排一下
fn sorted(mut currents: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    currents.sort_by(|a, b| a.partial_cmp(b).unwrap());
    currents
}

/// 单份配置读不出来时，它停在哪一步
fn stop_of(error: CoreError) -> String {
    match error {
        CoreError::UnsupportedFormat { attempts, .. } => attempts[0].to_string(),
        other => panic!("{other}"),
    }
}

/// `files.depth`：深度 1 连子目录一起找，默认的 0 只看这一层；比配置深度更深的文件不交给它；
/// 内置配置不进子目录，用户配置可以让电子表格格式也进
#[test]
fn depth_decides_how_far_down_to_look() {
    let work = unique_temp_dir("p2p_depth");
    let root = work.join("root");
    write(&root.join("d1"), "PEQE.txt", 1.0);
    write(&root.join("outer").join("d2"), "PEQE.txt", 2.0);

    // 默认深度 0：打开的这一层没有数据文件
    let flat = config(&POINT.replace("\"depth\": 1", "\"depth\": 0"));
    assert!(matches!(parse_dir_with(&root, &[flat]), Err(CoreError::EmptyDir)));

    // 深度 1：只到 d1；再深一层的 d2 不归它
    assert_eq!(names(&parse_dir_with(&root, &[config(POINT)]).unwrap()), [["A@d1"]]);
    // 深度 2：两层都读到
    let two = config(&POINT.replace("\"depth\": 1", "\"depth\": 2"));
    let mut found = chip_names(&parse_dir_with(&root, &[two]).unwrap());
    found.sort();
    assert_eq!(found, ["d1", "d2"]);

    // 内置配置不进子目录：子目录里的 xlsx 没被读出来
    let subdir = root.join("old");
    fs::create_dir_all(&subdir).unwrap();
    write_new_format(&subdir, "c9", &[NewDeviceSpec { site_name: "Site1".into(), u: vec![0.0, 1.0], j: vec![0.0, 0.1], lumi: vec![0.0, 1.0], eqe: vec![0.0, 1.0] }], None);
    let mut all = builtin::configs().to_vec();
    all.push(config(POINT));
    assert_eq!(names(&parse_dir_with(&root, &all).unwrap()), [["A@d1"]]);
    // 直接打开那一层，内置配置照常读
    assert_eq!(parse_dir_with(&subdir, builtin::configs()).unwrap().chips.len(), 1);
    // 内置配置的副本把深度改成 1：电子表格格式也能进子目录
    let mut deep = builtin::configs()[1].clone();
    deep.files.depth = 1;
    let mut all = vec![deep, config(POINT)];
    all.extend(builtin::configs().iter().filter(|config| config.name == "xpqy-columnbands").cloned());
    let outcome = parse_dir_with(&root, &all).unwrap();
    let mut found = outcome.matched.iter().map(|matched| matched.config.as_str()).collect::<Vec<_>>();
    found.sort();
    assert_eq!(found, ["point", "xpqy-rowblocks"]);
    fs::remove_dir_all(&work).ok();
}

/// 片名取自目录名：所在目录、上一级目录、目录名的一段；取不到目录或切不出段时停在「芯片名」
#[test]
fn chip_names_come_from_directories() {
    let work = unique_temp_dir("p2p_chip_dir");
    let root = work.join("root");
    let file = write(&root.join("W1-D1"), "PEQE.txt", 1.0);

    assert_eq!(chip_names(&parse_dir_with(&root, &[config(POINT)]).unwrap()), ["W1-D1"]);
    // 上一级目录
    let parent = config(&POINT.replace(CHIP_BY_DIR, r#""chip_name": { "source": "dir_name", "up": 1 }"#));
    assert_eq!(chip_names(&parse_dir_with(&root, &[parent]).unwrap()), ["root"]);
    // 目录名的一段：换一个分隔符、取第 1 段
    let parts = config(&POINT.replace(CHIP_BY_DIR, r#""chip_name": { "source": "dir_name_parts", "separator": "-", "index": 1 }"#));
    assert_eq!(chip_names(&parse_dir_with(&root, &[parts]).unwrap()), ["D1"]);
    // 打开单个文件：片名同样取自所在目录
    assert_eq!(parse_file_with(&file, &[config(POINT)]).unwrap().chip.name, "W1-D1");

    // 切不出那一段、往上不够那么多级：这份配置不适用
    let no_part = config(&POINT.replace(CHIP_BY_DIR, r#""chip_name": { "source": "dir_name_parts", "separator": "_", "index": 1 }"#));
    let reason = stop_of(parse_file_with(&file, &[no_part]).unwrap_err());
    assert!(reason.contains("停在「芯片名」：所在目录按 \"_\" 切不出第 2 段"), "{reason}");
    let too_high = config(&POINT.replace(CHIP_BY_DIR, r#""chip_name": { "source": "dir_name", "up": 9 }"#));
    let reason = stop_of(parse_file_with(&file, &[too_high]).unwrap_err());
    assert!(reason.contains("取不到数据文件上 9 级目录的名字"), "{reason}");
    fs::remove_dir_all(&work).ok();
}

/// 器件名取自目录名或文件名主干：去掉前缀得到编号，按号入座（整表一器件的文件，每个目录或每个文件是一个器件）
#[test]
fn device_names_from_directories_and_file_stems() {
    let work = unique_temp_dir("p2p_dev_dir");
    // 玻片目录下是器件点目录 D1、D3：片名取上一级目录，器件名取所在目录
    let wafer = work.join("wafer");
    write(&wafer.join("D1"), "PEQE.txt", 1.0);
    write(&wafer.join("D3"), "PEQE.txt", 3.0);
    let by_dir = config(&POINT.replace(CHIP_BY_DIR, r#""chip_name": { "source": "dir_name", "up": 1 }"#).replace(TAG_NAME, DIR_NAME).replace(BY_ORDER, r#""count": 4, "mapping": "site_minus_1""#));
    let outcome = parse_dir_with(&wafer, &[by_dir]).unwrap();
    // 去掉前缀 D 之后剩下的文字就是 {text}
    assert_eq!(names(&outcome), [["1@wafer", "3@wafer"]]);
    assert_eq!(outcome.chips[0].devices.iter().map(Option::is_some).collect::<Vec<_>>(), [true, false, true, false]);
    assert_eq!((outcome.matched[0].merged, outcome.matched[0].stem.as_str()), (2, "wafer"));

    // 一个目录里平铺几个文件：片名取所在目录，器件名取文件名主干
    let flat = work.join("flat");
    write(&flat, "D1.txt", 1.0);
    write(&flat, "D3.txt", 3.0);
    let by_stem = config(
        &POINT
            .replace(r#""include": ["PEQE.txt"], "depth": 1"#, r#""include": ["D*.txt"]"#)
            .replace(TAG_NAME, r#""device_name": { "source": "file_stem", "strip_prefix": "D", "template": "{text}@{chip}" }, "site_number": { "from": "rest_number" }"#)
            .replace(BY_ORDER, r#""count": 4, "mapping": "site_minus_1""#),
    );
    let outcome = parse_dir_with(&flat, &[by_stem]).unwrap();
    assert_eq!(names(&outcome), [["1@flat", "3@flat"]]);
    assert_eq!(outcome.matched[0].merged, 2);
    fs::remove_dir_all(&work).ok();
}

/// 那个目录就是片子：同一个目录的文件合成一片（按路径排序）；两个上级目录下同名的器件目录是两片；
/// 目录名里取出同一段的也合成一片；片名取自文件名的不合并；不同配置的不合并
#[test]
fn a_directory_is_one_chip() {
    let work = unique_temp_dir("p2p_one_chip");
    // 批次 A、B 下各有一个叫 D2 的器件点目录：同名、不同目录（在根目录下两层，所以深度写 2）
    let root = work.join("root");
    write(&root.join("A").join("D2"), "PEQE.txt", 1.0);
    write(&root.join("B").join("D2"), "PEQE.txt", 2.0);
    let deep = POINT.replace("\"depth\": 1", "\"depth\": 2");
    let outcome = parse_dir_with(&root, &[config(&deep)]).unwrap();
    assert_eq!(chip_names(&outcome), ["D2", "D2"]);
    assert_eq!(outcome.warnings, ["有 2 个片子都叫 \"D2\"：是不同的片子，没有合并"]);
    assert_eq!(sorted(max_j(&outcome)), [[1.0], [2.0]]);

    // 玻片目录下几个器件点目录：合成一片，按路径排序而不是目录的迭代顺序
    let wafer = work.join("wafer");
    write(&wafer.join("D3"), "PEQE.txt", 3.0);
    write(&wafer.join("D1"), "PEQE.txt", 1.0);
    write(&wafer.join("D2"), "PEQE.txt", 2.0);
    let parent = config(&POINT.replace(CHIP_BY_DIR, r#""chip_name": { "source": "dir_name", "up": 1 }"#));
    let outcome = parse_dir_with(&wafer, &[parent]).unwrap();
    assert_eq!(chip_names(&outcome), ["wafer"]);
    assert_eq!(max_j(&outcome), [[1.0, 2.0, 3.0]]);
    assert_eq!((outcome.matched[0].merged, outcome.matched[0].stem.as_str()), (3, "wafer"));
    assert!(outcome.warnings.is_empty());

    // 目录名里取出同一段的合成一片
    let batch = work.join("batch");
    write(&batch.join("W1-D1"), "PEQE.txt", 1.0);
    write(&batch.join("W1-D2"), "PEQE.txt", 2.0);
    write(&batch.join("W2-D1"), "PEQE.txt", 4.0);
    let parts = config(&POINT.replace(CHIP_BY_DIR, r#""chip_name": { "source": "dir_name_parts", "separator": "-", "index": 0 }"#));
    let outcome = parse_dir_with(&batch, &[parts]).unwrap();
    assert_eq!(sorted(max_j(&outcome)), vec![vec![1.0, 2.0], vec![4.0]]);
    let mut merged = outcome.matched.iter().map(|matched| matched.merged).collect::<Vec<_>>();
    merged.sort();
    assert_eq!(merged, [1, 2]);

    // 片名取自文件名：同名也不合并，各自成片并提示
    let stems = config(&deep.replace(CHIP_BY_DIR, r#""chip_name": { "source": "file_stem" }"#));
    let outcome = parse_dir_with(&root, &[stems]).unwrap();
    assert_eq!(chip_names(&outcome), ["PEQE", "PEQE"]);
    assert_eq!(outcome.matched.iter().map(|matched| matched.merged).collect::<Vec<_>>(), [1, 1]);
    assert_eq!(outcome.warnings.len(), 1);

    // 不同配置读出的不合并：同一个目录、同一个片名，各是各的片子
    let mixed = work.join("mixed");
    write(&mixed, "PEQE.txt", 1.0);
    write(&mixed, "OTHER.txt", 2.0);
    let other = POINT.replace("\"name\": \"point\"", "\"name\": \"other\"").replace("\"PEQE.txt\"", "\"OTHER.txt\"");
    let outcome = parse_dir_with(&mixed, &[config(POINT), config(&other)]).unwrap();
    assert_eq!(chip_names(&outcome), ["mixed", "mixed"]);
    let mut found = outcome.matched.iter().map(|matched| (matched.config.as_str(), matched.merged)).collect::<Vec<_>>();
    found.sort();
    assert_eq!(found, [("other", 1), ("point", 1)]);
    fs::remove_dir_all(&work).ok();
}

/// 合成一片之后照样按编号入座；槽位放不下时提示；编号重复是致命的（那个片子整个不读）
#[test]
fn merged_chips_take_slots_by_site() {
    let work = unique_temp_dir("p2p_merge_slots");
    let root = work.join("root");
    let wafer = root.join("wafer");
    write(&wafer.join("D3"), "PEQE.txt", 3.0);
    write(&wafer.join("D1"), "PEQE.txt", 1.0);
    let by_site = POINT
        .replace(CHIP_BY_DIR, r#""chip_name": { "source": "dir_name", "up": 1 }"#)
        .replace(TAG_NAME, DIR_NAME)
        .replace(BY_ORDER, r#""count": 4, "mapping": "site_minus_1""#);
    let outcome = parse_dir_with(&wafer, &[config(&by_site)]).unwrap();
    let slots: Vec<Option<f64>> = outcome.chips[0].devices.iter().map(|device| device.as_ref().map(|device| device.max_j)).collect();
    assert_eq!(slots, [Some(1.0), None, Some(3.0), None]);

    // 槽位数只有 1：D3 放不下，跳过并提示（文案里的名字是片名）
    let small = config(&by_site.replace(r#""count": 4"#, r#""count": 1"#));
    let outcome = parse_dir_with(&wafer, &[small]).unwrap();
    assert_eq!(max_j(&outcome), [[1.0]]);
    assert_eq!(outcome.warnings, ["wafer 配置槽位数不足，多余数据已跳过（1 个器件）"]);

    // 编号重复：D01 去掉前缀也是 1。这一片整个不读，原因写在报错里（文件在根目录下两层，深度写 2）
    write(&wafer.join("D01"), "PEQE.txt", 9.0);
    write(&root.join("ok").join("D1"), "PEQE.txt", 5.0);
    let deep = by_site.replace("\"depth\": 1", "\"depth\": 2");
    let outcome = parse_dir_with(&root, &[config(&deep)]).unwrap();
    assert_eq!(chip_names(&outcome), ["ok"]);
    assert_eq!(outcome.errors, ["wafer 表格的格式不受支持（器件编号重复：编号 1 出现了不止一次）"]);
    // 只有它一个片子时，与别的读不出来的情况一样报"没有找到"
    assert!(matches!(parse_dir_with(&wafer, &[config(&by_site)]), Err(CoreError::NoSupportedData)));
    fs::remove_dir_all(&work).ok();
}
