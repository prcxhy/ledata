//! 技能文档与代码不脱节（`.session/PLAN-P2-CONFIG-AI.md` 第 8.3 节）。
//! 读 `.agents/skills/ledata-format-adapt/SKILL.md`，核对：
//! - 标 `json` 的代码块是完整配置，必须通过校验；前面标了 `<!-- invalid -->` 的是反例，必须校验失败；
//! - 内置配置的示例与 `src-tauri/resources/builtin-configs/` 下的文件逐字相同；
//! - 起步示例真能读出文档里说的结果；
//! - "报错对照"覆盖 `status.rs` 里登记的每一个步骤、每一种状态；配置加载失败的原因与 `catalog.rs` 的文案一致。
//! 以后加了状态、改了内置配置、加了示例而忘了同步文档，这里会红。

mod common;

use std::fs;

use common::*;
use ledata_core::{parse_dir_with, parse_file_with, CoreError, FormatConfig};

const SKILL: &str = include_str!("../../../.agents/skills/ledata-format-adapt/SKILL.md");
const STATUS: &str = include_str!("../src/status.rs");
const CATALOG: &str = include_str!("../src/catalog.rs");

/// 技能里的一个代码块
struct Block {
    lang: String,
    text: String,
    /// 紧挨在代码块前面的那一行是 `<!-- invalid -->`：反例
    invalid: bool,
    /// 代码块之前最近的标题
    heading: String,
}

fn blocks(skill: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut lines = skill.lines();
    let (mut heading, mut previous) = (String::new(), String::new());
    while let Some(line) = lines.next() {
        if line.starts_with('#') {
            heading = line.to_string();
        }
        if let Some(lang) = line.trim().strip_prefix("```") {
            let mut body = Vec::new();
            for inner in lines.by_ref() {
                if inner.trim() == "```" {
                    break;
                }
                body.push(inner);
            }
            let invalid = previous.trim() == "<!-- invalid -->";
            blocks.push(Block { lang: lang.trim().to_string(), text: body.join("\n"), invalid, heading: heading.clone() });
            previous.clear();
        } else if !line.trim().is_empty() {
            previous = line.to_string();
        }
    }
    blocks
}

/// "### 示例 N" 这一节的代码块：(语言, 内容)
fn example(number: u8) -> Vec<(String, String)> {
    let blocks = blocks(SKILL);
    let mark = format!("示例 {number}");
    let from = blocks.iter().position(|block| block.heading.contains(&mark)).unwrap_or_else(|| panic!("技能里没有{mark}"));
    let heading = blocks[from].heading.clone();
    let to = blocks[from..].iter().position(|block| block.heading != heading).unwrap_or(blocks.len() - from) + from;
    blocks[from..to].iter().map(|block| (block.lang.clone(), block.text.clone())).collect()
}

/// `pub enum <name> { … }` 里直接登记的变体名；花括号、圆括号、方括号里的内容不算
fn variants(source: &str, name: &str) -> Vec<String> {
    let head = format!("pub enum {name} ");
    let start = source.find(&head).unwrap_or_else(|| panic!("status.rs 里没有 enum {name}"));
    let mut depth = 0usize;
    let mut in_comment = false;
    let (mut word, mut names) = (String::new(), Vec::new());
    for ch in source[start + head.len()..].chars() {
        if in_comment {
            in_comment = ch != '\n';
            continue;
        }
        // 一个词结束了：直接登记在枚举里的（深度 1）就是变体名
        if depth == 1 && !word.is_empty() && !(ch.is_alphanumeric() || ch == '_') {
            names.push(std::mem::take(&mut word));
        }
        match ch {
            '/' => in_comment = true,
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
            c if c.is_alphanumeric() || c == '_' => {
                if depth == 1 {
                    word.push(c);
                }
            }
            _ => {}
        }
    }
    names
}

/// 技能里写了的锚点 `<!-- <kind>::<变体> -->`，排序后
fn anchors(skill: &str, kind: &str) -> Vec<String> {
    let prefix = format!("{kind}::");
    let mut found = Vec::new();
    let mut rest = skill;
    while let Some(at) = rest.find("<!-- ") {
        rest = &rest[at + 5..];
        let Some(end) = rest.find(" -->") else { break };
        if let Some(name) = rest[..end].trim().strip_prefix(&prefix) {
            found.push(name.to_string());
        }
        rest = &rest[end..];
    }
    found.sort();
    found
}

/// 源码里含中文的字符串字面量（不看注释行）；`\"` 还原成引号
fn cjk_literals(source: &str) -> Vec<String> {
    let mut literals = Vec::new();
    for line in source.lines().filter(|line| !line.trim_start().starts_with("//")) {
        let mut rest = line;
        while let Some(at) = rest.find('"') {
            let after = &rest[at + 1..];
            let mut end = None;
            let mut escaped = false;
            for (index, ch) in after.char_indices() {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    end = Some(index);
                    break;
                }
            }
            let Some(end) = end else { break };
            let literal = &after[..end];
            if literal.chars().any(|ch| ('\u{4e00}'..='\u{9fff}').contains(&ch)) {
                literals.push(literal.replace("\\\"", "\""));
            }
            rest = &after[end + 1..];
        }
    }
    literals
}

/// 技能里是否出现了这条文案：字面量里的 `{…}` 是占位，对应任意文字；各段文字按先后次序出现
fn mentions(skill: &str, literal: &str) -> bool {
    let (mut at, mut rest) = (0usize, literal);
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('{') {
            rest = &after[after.find('}').unwrap() + 1..];
            continue;
        }
        let end = rest.find('{').unwrap_or(rest.len());
        match skill[at..].find(&rest[..end]) {
            Some(found) => at += found + end,
            None => return false,
        }
        rest = &rest[end..];
    }
    true
}

/// 标 `json` 的代码块都是完整配置
#[test]
fn complete_examples_are_valid_configs() {
    let mut valid = 0;
    for block in blocks(SKILL).into_iter().filter(|block| block.lang == "json") {
        let parsed = FormatConfig::parse(&block.text);
        if block.invalid {
            let error = match parsed {
                Err(error) => error,
                Ok(_) => panic!("标了 invalid 的示例其实通过了校验：{}", block.heading),
            };
            assert!(SKILL.contains(error.as_str()), "反例的报错原因没有写进文档：{error}");
        } else {
            parsed.unwrap_or_else(|error| panic!("{} 的示例没有通过校验：{error}", block.heading));
            valid += 1;
        }
    }
    assert!(valid >= 3, "完整示例太少");
}

/// 技能里抄的三份内置配置与 `src-tauri/resources/builtin-configs/` 下的文件逐字相同
#[test]
fn builtin_examples_match_the_files() {
    let files = [
        ("xpqy-columnbands", include_str!("../../../src-tauri/resources/builtin-configs/10-xpqy-columnbands.json")),
        ("xpqy-rowblocks", include_str!("../../../src-tauri/resources/builtin-configs/20-xpqy-rowblocks.json")),
        ("text-tsv", include_str!("../../../src-tauri/resources/builtin-configs/30-text-tsv.json")),
    ];
    for (name, file) in files {
        let block = blocks(SKILL).into_iter().find(|block| block.lang == "json" && block.heading.contains(name)).unwrap_or_else(|| panic!("技能里没有 {name} 的示例"));
        // 检出时换行符可能是 CRLF（技能里的代码块取出来时已归一成 LF）
        assert_eq!(block.text.trim(), file.replace("\r\n", "\n").trim(), "{name} 的示例与 builtin-configs 里它的配置文件不一致");
    }
}

/// 示例 1、2 按文档里描述的样例实测，结果与文档说的一致
#[test]
fn starter_examples_read_what_the_document_says() {
    let work = unique_temp_dir("skill_examples");
    let config_of = |number: u8| FormatConfig::parse(&example(number).iter().find(|(lang, _)| lang == "json").unwrap().1).unwrap();

    // 示例 1：文本文件、行块、按表头文字定位。样例存成 JV-c1.csv
    let config = config_of(1);
    // 文件范围是窄的：别的软件导出的 csv 不归这份配置
    assert!(config.files.matches("JV-c2.csv") && !config.files.matches("notes.csv"), "示例 1 的 files.include 太宽");
    let sample = example(1).iter().find(|(lang, _)| lang == "csv").unwrap().1.clone();
    let path = work.join("JV-c1.csv");
    fs::write(&path, sample).unwrap();
    let outcome = parse_file_with(&path, std::slice::from_ref(&config)).unwrap();
    assert_eq!(outcome.warning, None);
    assert_eq!(outcome.chip.name, "JV-c1");
    let devices = &outcome.chip.devices;
    assert_eq!(devices.len(), 8);
    assert_eq!(devices.iter().flatten().map(|device| device.name.as_str()).collect::<Vec<_>>(), ["1@JV-c1", "2@JV-c1"]);
    let first = devices[0].as_ref().unwrap();
    let second = devices[1].as_ref().unwrap();
    assert_eq!(first.u, [0.0, 1.0, 2.0, 3.0]);
    assert_eq!(first.j, [0.0, 0.01, 0.05, 0.2]);
    assert_eq!(first.eqe, [0.0, 0.0, 0.5, 3.1]);
    assert_eq!(second.j, [0.0, 0.01, 0.06, 0.25]);
    assert_eq!(second.luminance, [0.0, 0.0, 0.3, 2.5]);
    assert!(devices[2..].iter().all(Option::is_none));

    // 示例 2：电子表格、行块、按列号定位。表头 + 两个器件块（每块 2 行），块之间空一行
    let config = config_of(2);
    assert!(config.files.matches("demo-c1.xlsx") && !config.files.matches("其他设备的文件.xlsx"), "示例 2 的 files.include 太宽");
    let path = work.join("demo-sample.xlsx");
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    for (col, text) in ["Device", "V", "I", "J", "P", "L", "EQE"].iter().enumerate() {
        ws.write(0, col as u16, *text).unwrap();
    }
    for (index, name) in ["D1", "D2"].iter().enumerate() {
        for i in 0..2u32 {
            let row = 1 + index as u32 * 3 + i;
            ws.write(row, 0, *name).unwrap();
            ws.write(row, 1, (i + 1) as f64).unwrap();
            ws.write(row, 3, 0.1).unwrap();
            ws.write(row, 5, 10.0).unwrap();
            ws.write(row, 6, 5.0).unwrap();
        }
    }
    wb.save(&path).unwrap();
    let outcome = parse_file_with(&path, std::slice::from_ref(&config)).unwrap();
    let devices = &outcome.chip.devices;
    assert_eq!(devices.len(), 4);
    assert_eq!(devices.iter().flatten().map(|device| device.name.as_str()).collect::<Vec<_>>(), ["T1@demo-sample", "T2@demo-sample"]);
    assert_eq!(devices[1].as_ref().unwrap().u, [1.0, 2.0]);
    fs::remove_dir_all(&work).ok();
}

/// 示例 7 按文档里描述的样例实测：每个器件一个目录、光谱每个电压一个文件、电流密度换算。
/// 光谱定位的两种写法（通配 `<u>`、正则 `(?<u>…)`）读出的结果相同
#[test]
fn per_point_example_reads_what_the_document_says() {
    let work = unique_temp_dir("skill_example_per_point");
    let blocks = example(7);
    let json = blocks.iter().find(|(lang, _)| lang == "json").unwrap().1.clone();
    let glob = FormatConfig::parse(&json).unwrap();
    // 文件范围是窄的：光谱文件（也是 txt）不归这份配置
    assert!(glob.files.matches("PEQE.txt") && !glob.files.matches("P 1.00V.txt"), "示例 7 的 files.include 太宽");
    // 正则写法就是文档里示例 7 给的那一行
    let regex_form = r#""stem_regex": "P ?(?<u>[0-9.]+)V""#;
    let fragment = blocks.iter().find(|(lang, _)| lang == "jsonc").unwrap().1.clone();
    assert!(fragment.contains(regex_form), "{fragment}");
    let regex = FormatConfig::parse(&json.replace(r#""stem_glob": "P*<u>V""#, regex_form)).unwrap();
    let performance = blocks.iter().find(|(lang, _)| lang == "tsv").unwrap().1.clone();
    let spectrum = blocks.iter().find(|(lang, _)| lang == "txt").unwrap().1.clone();
    let wafer = work.join("Wafer-1");
    // D1 有 1 V、2 V 的光谱文件（没有 0 V 的）；D2 一个光谱文件都没有
    for device in ["D1", "D2"] {
        fs::create_dir_all(wafer.join(device)).unwrap();
        fs::write(wafer.join(device).join("PEQE.txt"), &performance).unwrap();
    }
    // D1 的 1 V 文件就是文档里那份样例；2 V 的文件照它的样子另造一份（强度翻倍）
    fs::write(wafer.join("D1").join("P 1.00V.txt"), &spectrum).unwrap();
    let header = spectrum.lines().next().unwrap();
    fs::write(wafer.join("D1").join("P 2.00V.txt"), format!("{header}\n380\t0.2\n381\t0.24\n")).unwrap();

    for config in [&glob, &regex] {
        let outcome = parse_dir_with(&wafer, std::slice::from_ref(config)).unwrap();
        assert_eq!(outcome.chips.len(), 1);
        let chip = &outcome.chips[0];
        assert_eq!(chip.name, "Wafer-1");
        let devices = chip.devices.iter().flatten().collect::<Vec<_>>();
        assert_eq!(devices.iter().map(|device| device.name.as_str()).collect::<Vec<_>>(), ["D1@Wafer-1", "D2@Wafer-1"]);
        // 光谱的行与电压点一一对应；没有文件的 0 V 那一行留 0；电流密度从 A/cm² 换算成了 mA/cm²
        let first = devices[0];
        assert_eq!(first.u, [0.0, 1.0, 2.0]);
        assert_eq!(first.j, [0.0, 1.0, 2.0]);
        assert_eq!(first.max_j, 2.0);
        assert_eq!(first.wavelength, [380.0, 381.0]);
        assert_eq!(first.spectra, [[0.0, 0.0], [0.1, 0.12], [0.2, 0.24]]);
        assert!(devices[1].wavelength.is_empty());
        // 合成一片的两个文件各有各的提示；读过的光谱文件没有再被当成主数据文件
        assert_eq!(outcome.warnings, ["PEQE 有 1 个电压点没有光谱文件：0 V；PEQE 光谱文件缺失"]);
        assert!(outcome.errors.is_empty());
        assert_eq!((outcome.matched[0].merged, outcome.matched[0].stem.as_str()), (2, "Wafer-1"));
    }
    fs::remove_dir_all(&work).ok();
}

/// 示例 8 按文档里描述的样例实测：片名、编号取自文件名规则，器件按编号入座，光谱文件用正则定位；
/// 带后缀的附属文件不是数据文件；片名 3 个字符、编号两位数不用改配置；编号超出槽位数的跳过并提示
#[test]
fn name_rule_example_reads_what_the_document_says() {
    let work = unique_temp_dir("skill_example_name_rule");
    let blocks = example(8);
    let config = FormatConfig::parse(&blocks.iter().find(|(lang, _)| lang == "json").unwrap().1).unwrap();
    let performance = blocks.iter().find(|(lang, _)| lang == "csv").unwrap().1.clone();
    let power = blocks.iter().find(|(lang, _)| lang == "text").unwrap().1.clone();
    let root = work.join("新设备");
    // A3 片：R3 有性能与光谱（-sd 是另一种光谱，另有 png）；R4 只有性能
    let a3 = root.join("A3");
    fs::create_dir_all(&a3).unwrap();
    fs::write(a3.join("A3-R3-261217-171034.csv"), &performance).unwrap();
    fs::write(a3.join("A3-R3-261217-171034-power.csv"), &power).unwrap();
    fs::write(a3.join("A3-R3-261217-171034-sd.csv"), &power).unwrap();
    fs::write(a3.join("A3-R3-261217-171034.png"), "not a spreadsheet").unwrap();
    fs::write(a3.join("A3-R4-261217-171110.csv"), &performance).unwrap();
    // B11 片：片名 3 个字符；R10 的编号超出 8 个槽位
    let b11 = root.join("B11");
    fs::create_dir_all(&b11).unwrap();
    for (site, time) in [("2", "090000"), ("10", "093000")] {
        fs::write(b11.join(format!("B11-R{site}-261218-{time}.csv")), &performance).unwrap();
        fs::write(b11.join(format!("B11-R{site}-261218-{time}-power.csv")), &power).unwrap();
    }

    // 一片里有器件的槽位：(槽位号, 器件名)
    let seated = |chip: &ledata_core::Chip| -> Vec<(usize, String)> {
        chip.devices.iter().enumerate().filter_map(|(slot, device)| device.as_ref().map(|device| (slot, device.name.clone()))).collect()
    };
    let outcome = parse_dir_with(&root, std::slice::from_ref(&config)).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let mut warnings = outcome.warnings.clone();
    warnings.sort();
    assert_eq!(warnings, ["A3-R4-261217-171110 光谱文件缺失", "B11 配置槽位数不足，多余数据已跳过（1 个器件）"]);
    let mut chips: Vec<&ledata_core::Chip> = outcome.chips.iter().collect();
    chips.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(chips.iter().map(|chip| chip.name.as_str()).collect::<Vec<_>>(), ["A3", "B11"]);
    for chip in &chips {
        assert_eq!(chip.devices.len(), 8);
    }
    assert_eq!(seated(chips[0]), [(2, "R3@A3".to_string()), (3, "R4@A3".to_string())]);
    assert_eq!(seated(chips[1]), [(1, "R2@B11".to_string())]);
    let (r3, r4) = (chips[0].devices[2].as_ref().unwrap(), chips[0].devices[3].as_ref().unwrap());
    // 三个电压点；0 V 的负电流密度被截成 0；光谱取自 -power 文件，行与电压点一一对应
    assert_eq!(r3.u, [0.0, 3.0, 6.0]);
    assert_eq!(r3.j, [0.0, 0.000146, 0.146]);
    assert_eq!(r3.luminance, [0.0, 5.1, 1177.398]);
    assert_eq!(r3.eqe, [0.0, 0.2, 1.016]);
    assert_eq!(r3.wavelength, [380.028415932595, 381.650599546444, 383.390579363725]);
    assert_eq!(r3.spectra, [[0.0, 0.0, 0.0], [0.051, 0.053, 0.055], [0.672, 0.681, 0.69]]);
    assert!(r4.wavelength.is_empty());

    // 单独打开一个性能文件：读出它那一片和它自己的光谱；带后缀的文件说明是名字规则不收
    let single = parse_file_with(&a3.join("A3-R3-261217-171034.csv"), std::slice::from_ref(&config)).unwrap();
    assert_eq!((single.chip.name.as_str(), single.warning.as_deref()), ("A3", None));
    assert_eq!(seated(&single.chip).len(), 1);
    assert_eq!(single.chip.devices[2].as_ref().unwrap().spectra, r3.spectra);
    let error = parse_file_with(&a3.join("A3-R3-261217-171034-power.csv"), std::slice::from_ref(&config)).unwrap_err();
    let CoreError::UnsupportedFormat { attempts, .. } = &error else { panic!("{error}") };
    assert!(attempts[0].to_string().contains(r#"文件名主干 "A3-R3-261217-171034-power" 不符合 files.name 的规则"#), "{error}");
    fs::remove_dir_all(&work).ok();
}

/// 报错对照覆盖 status.rs 里登记的每一个步骤、每一种状态；不多也不少
#[test]
fn error_table_covers_every_registered_state() {
    for kind in ["Stage", "Stop", "Notice"] {
        let mut expected = variants(STATUS, kind);
        assert!(!expected.is_empty());
        expected.sort();
        assert_eq!(anchors(SKILL, kind), expected, "技能的报错对照与 status.rs 里 {kind} 的变体对不上");
    }
}

/// 配置加载失败的原因，技能里写的与 catalog.rs 的文案一致
#[test]
fn config_loading_reasons_match_the_catalog() {
    let literals = cjk_literals(CATALOG);
    assert!(literals.len() >= 5, "{literals:?}");
    for literal in &literals {
        assert!(mentions(SKILL, literal), "技能里没有这条文案：{literal}");
    }
}

/// 技能里含 `label` 的那一行之后的第一张表格，逐行取首列里的代码（反引号里的内容）
fn first_column_codes(skill: &str, label: &str) -> Vec<String> {
    let start = skill.find(label).unwrap_or_else(|| panic!("技能里没有{label}"));
    let mut cells = Vec::new();
    let mut lines = skill[start..].lines().skip_while(|line| !line.starts_with('|')).skip(1);
    for line in lines.by_ref() {
        if !line.starts_with('|') {
            break;
        }
        let cell = line.split('|').nth(1).unwrap_or_default().trim();
        if cell == "---" {
            continue;
        }
        cells.push(cell.split('`').nth(1).unwrap_or_default().to_string());
    }
    cells
}

/// "配置规范"里 `site_number` 表格的每一种写法，原样放进配置都必须合法
/// （曾经把 `{ "from": "none" }` 错写成 `"none"`，照着写会校验失败）。
/// 配置里带上两条名字规则，取自规则的两种写法才有所依据
#[test]
fn documented_site_number_forms_are_valid() {
    let forms = first_column_codes(SKILL, "**`site_number`**");
    assert_eq!(forms.len(), 6, "{forms:?}");
    for form in &forms {
        let text = format!(
            r#"{{ "name": "t", "files": {{ "include": ["*.csv"], "name": "(?<chip>[A-Za-z]+[0-9]+)-R(?<site>[0-9]+)", "dir_name": "(?<chip>[A-Za-z]+[0-9]+)-W(?<site>[0-9]+)" }}, "reader": {{ "kind": "text", "delimiter": "," }}, "match": {{ "grid_width": 4 }}, "performance": {{ "layout": {{ "type": "whole_grid" }}, "fields": {{ "u": 0, "j": 1, "luminance": 2, "eqe": 3 }}, "device_name": {{ "source": "constant", "template": "{{tag}}" }}, "site_number": {form} }} }}"#
        );
        FormatConfig::parse(&text).unwrap_or_else(|error| panic!("`site_number` 表格里的写法 {form} 放进配置不合法：{error}"));
    }
}
