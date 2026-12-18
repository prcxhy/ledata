//! 名字规则（`.session/PLAN-NAME-PARSING.md`）：文件名主干、目录名按正则整段匹配，捕获组给出片名与器件编号；
//! 器件名在入座之后才渲染（`{tag}`、`{site}` 看最终槽位）；按编号落位却没有编号的器件报错，不再悄悄消失。
//! 这些格式没有内置配置，测试直接把配置交给引擎

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use ledata_core::{Chip, CoreError, DirOutcome, FormatConfig, parse_dir_with, parse_file_with};

type Json = serde_json::Value;

fn config(value: &Json) -> FormatConfig {
    FormatConfig::parse(&value.to_string()).unwrap_or_else(|error| panic!("{error}\n{value}"))
}

/// 一个文件一个器件：整张表就是一个器件，按列号取字段（所以写了 grid_width）。
/// 片名、编号取自 `files.name` 规则的 `chip`、`site` 组，器件名 `R{site}@{chip}`，8 个槽位按编号落
fn ruled() -> Json {
    serde_json::json!({
        "name": "ruled",
        "files": { "include": ["*.csv"], "depth": 1, "name": "(?<chip>[A-Z][0-9]+)-R(?<site>[0-9]+)" },
        "reader": { "kind": "text", "delimiter": "," },
        "match": { "grid_width": 4 },
        "chip_name": { "source": "file_rule" },
        "performance": {
            "layout": { "type": "whole_grid" },
            "fields": { "u": 0, "j": 1, "luminance": 2, "eqe": 3 },
            "device_name": { "source": "constant", "template": "R{site}@{chip}" },
            "site_number": { "from": "file_rule" }
        },
        "device_slots": { "count": 8, "mapping": "site_minus_1", "tags": "numbers" },
        "empty_filter": "absent_by_layout"
    })
}

/// 一个数据文件：一行表头 + 两个电压点。J 的值各文件不同，用来认出读的是哪个文件
fn write(dir: &Path, name: &str, j: f64) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, format!("V,J,L,EQE\n0,0,0,0\n3,{j},100,5\n")).unwrap();
    path
}

/// 一片里有器件的槽位：(槽位号, 器件名, 最大电流密度)
type Seated = Vec<(usize, String, f64)>;

fn seated(chip: &Chip) -> Seated {
    let mut out = Seated::new();
    for (slot, device) in chip.devices.iter().enumerate() {
        if let Some(device) = device {
            out.push((slot, device.name.clone(), device.max_j));
        }
    }
    out
}

/// 各片子的片名与入座情况。片子的次序取决于目录的迭代顺序：按片名排好
fn report(outcome: &DirOutcome) -> Vec<(String, Seated)> {
    let mut chips: Vec<(String, Seated)> = outcome.chips.iter().map(|chip| (chip.name.clone(), seated(chip))).collect();
    chips.sort_by(|a, b| a.0.cmp(&b.0));
    chips
}

/// 期望值里的一片：(片名, [(槽位号, 器件名, 最大电流密度)])
type One<'a> = (&'a str, &'a [(usize, &'a str, f64)]);

/// 期望的各片子入座情况
fn chips(list: &[One]) -> Vec<(String, Seated)> {
    list.iter().map(|(name, devices)| (name.to_string(), devices.iter().map(|&(slot, device, j)| (slot, device.to_string(), j)).collect())).collect()
}

/// 单份配置读不出来时，它停在哪一步
fn stop_of(error: CoreError) -> String {
    match error {
        CoreError::UnsupportedFormat { attempts, .. } => attempts[0].to_string(),
        other => panic!("{other}"),
    }
}

/// 片名、编号取自文件名规则：一个文件一个器件，按编号落进 8 个槽位。
/// 名字对不上规则的文件（光谱文件、别的 csv）不是数据文件：目录解析不报错，单文件打开时说明原因
#[test]
fn chip_and_site_come_from_a_file_name_rule() {
    let work = unique_temp_dir("name_rule_file");
    let root = work.join("root");
    write(&root.join("run1"), "A3-R3.csv", 3.0);
    write(&root.join("run1"), "A3-R5.csv", 5.0);
    write(&root.join("run1"), "A3-R3-power.csv", 99.0);
    write(&root.join("run1"), "A3-R3-sd.csv", 98.0);
    write(&root.join("run1"), "notes.csv", 97.0);
    write(&root.join("run2"), "B1-R3.csv", 7.0);
    let ruled = config(&ruled());

    let outcome = parse_dir_with(&root, std::slice::from_ref(&ruled)).unwrap();
    assert_eq!(
        report(&outcome),
        chips(&[("A3", &[(2, "R3@A3", 3.0), (4, "R5@A3", 5.0)]), ("B1", &[(2, "R3@B1", 7.0)])])
    );
    assert_eq!(outcome.chips[0].devices.len(), 8);
    assert!(outcome.errors.is_empty() && outcome.warnings.is_empty(), "{:?} {:?}", outcome.errors, outcome.warnings);
    // 同一个目录里片名相同的文件合成一片（A3 的两个点）：合成一片的在 --debug 里用那个目录的名字
    let mut matched = outcome.matched.iter().map(|matched| (matched.stem.as_str(), matched.merged)).collect::<Vec<_>>();
    matched.sort();
    assert_eq!(matched, [("B1-R3", 1), ("run1", 2)]);

    let file = parse_file_with(&root.join("run1").join("A3-R5.csv"), std::slice::from_ref(&ruled)).unwrap();
    assert_eq!(file.chip.name, "A3");
    assert_eq!(seated(&file.chip), [(4, "R5@A3".to_string(), 5.0)]);
    // 单独打开对不上规则的文件：说明是名字规则不收
    for (name, stem) in [("notes.csv", "notes"), ("A3-R3-power.csv", "A3-R3-power")] {
        let reason = stop_of(parse_file_with(&root.join("run1").join(name), std::slice::from_ref(&ruled)).unwrap_err());
        assert!(reason.contains(&format!("停在「格式识别」：文件名主干 \"{stem}\" 不符合 files.name 的规则")), "{reason}");
    }
    fs::remove_dir_all(&work).ok();
}

/// `{tag}`：按编号入座、或几个文件合成一片时，是器件最终所在槽位的标签；单个文件按顺序入座时，是切出器件时的次序标签。
/// `{site}` 始终是最终槽位号加一
#[test]
fn tags_follow_the_final_slot() {
    let work = unique_temp_dir("name_rule_tag");
    let root = work.join("root");
    // 一个文件里三个器件：D2、D5、D7（首格为空的行隔开）
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("W1.csv"), "Name,V,J,L,EQE\nD2,0,0,0,0\nD2,3,2,100,5\n,,,,\nD5,0,0,0,0\nD5,3,5,100,5\n,,,,\nD7,0,0,0,0\nD7,3,7,100,5\n").unwrap();
    let bands = |mapping: &str, template: &str| {
        config(&serde_json::json!({
            "name": "bands", "files": { "include": ["*.csv"] }, "reader": { "kind": "text", "delimiter": "," }, "match": { "grid_width": 5 },
            "chip_name": { "source": "file_stem" },
            "performance": {
                "layout": { "type": "row_bands", "separator": { "type": "blank_line" } }, "header": { "offset": 0, "size": 1 },
                "fields": { "locator": "by_index", "u": 1, "j": 2, "luminance": 3, "eqe": 4 },
                "device_name": { "source": "block_first_cell", "strip_prefix": "D", "template": template },
                "site_number": { "from": "rest_number" }
            },
            "device_slots": { "count": 8, "mapping": mapping, "tags": "letters" }
        }))
    };
    let file = root.join("W1.csv");
    // 按编号入座：D2、D5、D7 落在 1、4、6 号槽，标签按槽位取
    assert_eq!(seated(&parse_file_with(&file, &[bands("site_minus_1", "{tag}@{chip}")]).unwrap().chip), [(1, "B@W1".to_string(), 2.0), (4, "E@W1".to_string(), 5.0), (6, "G@W1".to_string(), 7.0)]);
    // 按顺序入座：维持切出器件时的次序标签
    assert_eq!(seated(&parse_file_with(&file, &[bands("order", "{tag}@{chip}")]).unwrap().chip), [(0, "A@W1".to_string(), 2.0), (1, "B@W1".to_string(), 5.0), (2, "C@W1".to_string(), 7.0)]);
    assert_eq!(seated(&parse_file_with(&file, &[bands("site_minus_1", "D{site}")]).unwrap().chip), [(1, "D2".to_string(), 2.0), (4, "D5".to_string(), 5.0), (6, "D7".to_string(), 7.0)]);
    assert_eq!(seated(&parse_file_with(&file, &[bands("order", "D{site}")]).unwrap().chip), [(0, "D1".to_string(), 2.0), (1, "D2".to_string(), 5.0), (2, "D3".to_string(), 7.0)]);

    // 一个目录合成一片：标签按合成后（文件按路径排序）的槽位取；单独打开其中一个文件时它是第一个器件
    let wafer = root.join("wafer");
    write(&wafer, "D3.csv", 3.0);
    write(&wafer, "D1.csv", 1.0);
    write(&wafer, "D2.csv", 2.0);
    let merged = config(&serde_json::json!({
        "name": "merged", "files": { "include": ["D*.csv"], "depth": 1 },
        "reader": { "kind": "text", "delimiter": "," }, "match": { "grid_width": 4 },
        "chip_name": { "source": "dir_name" },
        "performance": { "layout": { "type": "whole_grid" }, "fields": { "u": 0, "j": 1, "luminance": 2, "eqe": 3 },
            "device_name": { "source": "constant", "template": "{tag}@{chip}" } },
        "device_slots": { "count": "derive_blocks", "mapping": "order", "tags": "letters" }, "empty_filter": "absent_by_layout"
    }));
    let outcome = parse_dir_with(&root, std::slice::from_ref(&merged)).unwrap();
    assert_eq!(report(&outcome), chips(&[("wafer", &[(0, "A@wafer", 1.0), (1, "B@wafer", 2.0), (2, "C@wafer", 3.0)])]));
    assert_eq!(seated(&parse_file_with(&wafer.join("D2.csv"), std::slice::from_ref(&merged)).unwrap().chip), [(0, "A@wafer".to_string(), 2.0)]);
    fs::remove_dir_all(&work).ok();
}

/// 名字规则里的其他命名组可以在器件名模板里直接用；不认识的占位符配置加载时就拦下
#[test]
fn named_groups_are_usable_in_templates() {
    let work = unique_temp_dir("name_rule_groups");
    let root = work.join("root");
    write(&root, "A3-217-R3.csv", 3.0);
    let mut value = ruled();
    value["files"]["depth"] = serde_json::json!(0);
    value["files"]["name"] = serde_json::json!("(?<chip>[A-Z][0-9]+)-(?<run>[0-9]+)-R(?<site>[0-9]+)");
    value["performance"]["device_name"]["template"] = serde_json::json!("{run}/R{site}@{chip}");
    assert_eq!(seated(&parse_file_with(&root.join("A3-217-R3.csv"), &[config(&value)]).unwrap().chip), [(2, "217/R3@A3".to_string(), 3.0)]);

    value["performance"]["device_name"]["template"] = serde_json::json!("{batch}@{chip}");
    let error = FormatConfig::parse(&value.to_string()).unwrap_err();
    assert!(error.contains("不认识的占位符 {batch}"), "{error}");
    fs::remove_dir_all(&work).ok();
}

/// 目录名规则：片名、编号取自目录名（目录名里同时有片名和编号、一个目录一个器件点的放法，取同一个片名的合成一片）；
/// 目录名对不上的目录不归它；规则用在上一级目录上时，那个目录就是片子
#[test]
fn chip_and_site_come_from_a_directory_name_rule() {
    let work = unique_temp_dir("name_rule_dir");
    let root = work.join("root");
    let mut value = serde_json::json!({
        "name": "by_dir", "files": { "include": ["PEQE.txt"], "depth": 1, "dir_name": "(?<chip>W[0-9]+)-(?<site>[0-9]+)" },
        "reader": { "kind": "text", "delimiter": "," }, "match": { "grid_width": 4 },
        "chip_name": { "source": "dir_rule" },
        "performance": { "layout": { "type": "whole_grid" }, "fields": { "u": 0, "j": 1, "luminance": 2, "eqe": 3 },
            "device_name": { "source": "constant", "template": "D{site}@{chip}" }, "site_number": { "from": "dir_rule" } },
        "device_slots": { "count": 4, "mapping": "site_minus_1", "tags": "letters" }, "empty_filter": "absent_by_layout"
    });
    let batch = root.join("batch");
    write(&batch.join("W1-1"), "PEQE.txt", 1.0);
    write(&batch.join("W1-3"), "PEQE.txt", 3.0);
    write(&batch.join("W2-1"), "PEQE.txt", 4.0);
    write(&batch.join("spare"), "PEQE.txt", 9.0);
    let by_dir = config(&value);
    let outcome = parse_dir_with(&batch, std::slice::from_ref(&by_dir)).unwrap();
    assert_eq!(
        report(&outcome),
        chips(&[("W1", &[(0, "D1@W1", 1.0), (2, "D3@W1", 3.0)]), ("W2", &[(0, "D1@W2", 4.0)])])
    );
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let mut merged = outcome.matched.iter().map(|matched| matched.merged).collect::<Vec<_>>();
    merged.sort();
    assert_eq!(merged, [1, 2]);
    let file = parse_file_with(&batch.join("W1-3").join("PEQE.txt"), std::slice::from_ref(&by_dir)).unwrap();
    assert_eq!(file.chip.name, "W1");
    assert_eq!(seated(&file.chip), [(2, "D3@W1".to_string(), 3.0)]);
    // 单独打开目录名对不上的文件：说明是目录名规则不收
    let reason = stop_of(parse_file_with(&batch.join("spare").join("PEQE.txt"), &[by_dir]).unwrap_err());
    assert!(reason.contains("停在「格式识别」：目录名 \"spare\" 不符合 files.dir_name 的规则"), "{reason}");

    // 规则用在上一级目录上（片子目录下每个器件点一个子目录）：那个目录就是片子，里面的文件按路径排序合成一片
    let lot = root.join("lot");
    write(&lot.join("A1-W").join("D3"), "PEQE.txt", 3.0);
    write(&lot.join("A1-W").join("D1"), "PEQE.txt", 1.0);
    write(&lot.join("B2-W").join("D1"), "PEQE.txt", 4.0);
    value["files"]["depth"] = serde_json::json!(2);
    value["files"]["dir_name"] = serde_json::json!("(?<chip>[A-Z][0-9]+)-W");
    value["chip_name"] = serde_json::json!({ "source": "dir_rule", "up": 1 });
    value["performance"] = serde_json::json!({
        "layout": { "type": "whole_grid" }, "fields": { "u": 0, "j": 1, "luminance": 2, "eqe": 3 },
        "device_name": { "source": "constant", "template": "{tag}@{chip}" }
    });
    value["device_slots"] = serde_json::json!({ "count": "derive_blocks", "mapping": "order", "tags": "letters" });
    let outcome = parse_dir_with(&lot, &[config(&value)]).unwrap();
    assert_eq!(report(&outcome), chips(&[("A1", &[(0, "A@A1", 1.0), (1, "B@A1", 3.0)]), ("B2", &[(0, "A@B2", 4.0)])]));
    // 合成一片的片子在 --debug 里用装着那些目录的上一级目录的名字；只有一个文件的照常用文件名主干
    let mut merged = outcome.matched.iter().map(|matched| (matched.stem.as_str(), matched.merged)).collect::<Vec<_>>();
    merged.sort();
    assert_eq!(merged, [("PEQE", 1), ("lot", 2)]);
    fs::remove_dir_all(&work).ok();
}

/// 规则对上了、要用的那一组却没有参与匹配（规则里写成了可选的）：停在「格式识别」，说清是哪一组
#[test]
fn an_optional_group_that_stayed_empty_stops_the_config() {
    let work = unique_temp_dir("name_rule_stops");
    let root = work.join("root");
    write(&root, "A3.csv", 3.0);
    write(&root, "-R3.csv", 3.0);
    // site 组可选：A3 对上了规则，却没有 site
    let mut optional_site = ruled();
    optional_site["files"]["depth"] = serde_json::json!(0);
    optional_site["files"]["name"] = serde_json::json!("(?<chip>[A-Z][0-9]+)(?:-R(?<site>[0-9]+))?");
    let reason = stop_of(parse_file_with(&root.join("A3.csv"), &[config(&optional_site)]).unwrap_err());
    assert!(reason.contains("停在「格式识别」：文件名主干 \"A3\" 对上了规则，但没有取到叫 site 的一组"), "{reason}");
    // chip 组可选：-R3 对上了规则，却没有 chip
    let mut optional_chip = ruled();
    optional_chip["files"]["depth"] = serde_json::json!(0);
    optional_chip["files"]["name"] = serde_json::json!("(?<chip>[A-Z][0-9]+)?-R(?<site>[0-9]+)");
    let reason = stop_of(parse_file_with(&root.join("-R3.csv"), &[config(&optional_chip)]).unwrap_err());
    assert!(reason.contains("文件名主干 \"-R3\" 对上了规则，但没有取到叫 chip 的一组"), "{reason}");
    fs::remove_dir_all(&work).ok();
}

/// 配置层面的错误在加载时就拦下，文案指向要改的字段
#[test]
fn config_errors_point_at_the_field() {
    isolate_config_dir();
    let mut value = ruled();
    value["files"]["name"] = serde_json::json!("");
    let error = FormatConfig::parse(&value.to_string()).unwrap_err();
    assert!(error.starts_with("chip_name：file_rule 需要 files.name 的名字规则，且规则里要有叫 chip 的捕获组"), "{error}");

    let mut value = ruled();
    value["files"]["name"] = serde_json::json!("(?<chip>[A-Z");
    let error = FormatConfig::parse(&value.to_string()).unwrap_err();
    assert!(error.starts_with("files.name：正则表达式无法解析："), "{error}");

    // 按编号落位，编号却要从器件名的来源文字里取、名字又不取文字：一定取不到
    let mut value = ruled();
    value["performance"]["device_name"] = serde_json::json!({ "source": "constant", "template": "{tag}@{chip}" });
    value["performance"]["site_number"] = serde_json::json!({ "from": "rest_char", "index": 0 });
    let error = FormatConfig::parse(&value.to_string()).unwrap_err();
    assert!(error.starts_with("performance.site_number：rest_char / rest_number 从器件名的来源文字里取编号，device_name.source 不能是 constant"), "{error}");
    // 按顺序入位时编号用不上：同样的组合照旧合法
    value["device_slots"]["mapping"] = serde_json::json!("order");
    assert!(FormatConfig::parse(&value.to_string()).is_ok());
}

/// 按编号落位、却有一个器件取不到编号（器件名取自配对的光谱网格，这个器件没有配对的网格）：
/// 致命错误，整个文件不读——不让器件悄悄消失
#[test]
fn a_device_without_a_site_is_an_error() {
    let work = unique_temp_dir("name_rule_site_missing");
    let root = work.join("root");
    // 性能一节里三个器件；光谱只有两节
    fs::create_dir_all(&root).unwrap();
    fs::write(
        root.join("W1.csv"),
        "#perf\nD1,1,1,10,1\nD1,2,2,20,2\n,,,,\nD2,1,3,30,3\nD2,2,4,40,4\n,,,,\nD3,1,5,50,5\nD3,2,6,60,6\n#D1\nU,380,381\n1,0.1,0.2\n2,0.2,0.4\n#D2\nU,380,381\n1,0.3,0.4\n2,0.5,0.6\n",
    )
    .unwrap();
    let mut value = serde_json::json!({
        "name": "paired", "files": { "include": ["*.csv"] },
        "reader": { "kind": "text", "delimiter": ",", "sections": { "split": "heading", "prefix": "#" } }, "match": { "grid_width": 5 },
        "chip_name": { "source": "file_stem" },
        "performance": {
            "layout": { "type": "row_bands", "separator": { "type": "blank_line" } },
            "fields": { "locator": "by_index", "u": 1, "j": 2, "luminance": 3, "eqe": 4 },
            "device_name": { "source": "paired_grid_name", "strip_prefix": "#D", "template": "{text}@{chip}", "fallback": "{tag}@{chip}" },
            "site_number": { "from": "rest_number" }
        },
        "spectra": { "container": { "kind": "same_file_grids", "from_index": 1 }, "coordinate": { "axis_row": 0, "skip_fields": 1, "data_start_row": 1 } },
        "device_slots": { "count": 8, "mapping": "site_minus_1", "tags": "letters" }
    });
    let error = parse_file_with(&root.join("W1.csv"), &[config(&value)]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "W1 表格的格式不受支持（第 3 个器件没有编号，按编号落不了位（检查 performance.site_number 与 device_name 的来源是否对得上））"
    );
    // 按顺序入位时编号用不上：三个器件都读出来，没有配对网格的那个用 fallback 模板
    value["device_slots"] = serde_json::json!({ "count": "derive_blocks", "mapping": "order", "tags": "letters" });
    let chip = parse_file_with(&root.join("W1.csv"), &[config(&value)]).unwrap().chip;
    assert_eq!(seated(&chip), [(0, "1@W1".to_string(), 2.0), (1, "2@W1".to_string(), 4.0), (2, "C@W1".to_string(), 6.0)]);
    assert_eq!(chip.devices[0].as_ref().unwrap().wavelength, [380.0, 381.0]);
    fs::remove_dir_all(&work).ok();
}
