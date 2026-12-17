//! 统一状态模型（`.session/PLAN-P2-CONFIG-AI.md` 第 3 节）：解析失败时每份配置停在哪一步、为什么；
//! 提示是可枚举的 `Notice`。对外文案不变由其余测试钉着，这里钉的是结构化信息本身。

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use ledata_core::engine::{self, Attempt, DirEntry, FileContext, ParseError, Parsed};
use ledata_core::format::FormatConfig;
use ledata_core::{builtin, parse_dir, parse_file, CoreError, Notice, Stage, Stop};

/// 新格式样例的文件名主干；与之配套的光谱文件名主干
const STEM: &str = "20260101 000000,Data,c1";
const SPEC: &str = "20260101 000000,VASpectrum,c1";

/// (首格文字, 电压)；其余字段填固定值
type Point = (&'static str, f64);

/// 新格式的样子：表头 + 若干行。空行不写
fn new_layout(dir: &Path, stem: &str, rows: &[Option<Point>]) -> PathBuf {
    let path = dir.join(format!("{stem}.xlsx"));
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    for (col, text) in ["Site", "VOLT(V)", "CURR(mA)", "CD", "PDCURR(A)", "Luminance", "EQE(%)"].iter().enumerate() {
        ws.write(0, col as u16, *text).unwrap();
    }
    for (index, row) in rows.iter().enumerate() {
        if let Some((name, u)) = row {
            ws.write(index as u32 + 1, 0, *name).unwrap();
            ws.write(index as u32 + 1, 1, *u).unwrap();
            ws.write(index as u32 + 1, 3, 0.1).unwrap();
            ws.write(index as u32 + 1, 5, 10.0).unwrap();
            ws.write(index as u32 + 1, 6, 5.0).unwrap();
        }
    }
    wb.save(&path).unwrap();
    path
}

/// 用给定的配置解析一个文件，保留每份配置停在哪一步
fn parse_full(path: &Path, configs: &[FormatConfig]) -> Result<Parsed, ParseError> {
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

/// 解析失败时每份配置的 (名字, 停在哪一步, 原因)，按尝试顺序
fn stops(path: &Path, configs: &[FormatConfig]) -> Vec<(String, Stage, String)> {
    match parse_full(path, configs).expect_err("应当解析失败") {
        ParseError::NotApplicable(attempts) => {
            attempts.into_iter().map(|Attempt { config, stop }| (config, stop.stage(), stop.to_string())).collect()
        }
        ParseError::Data(stop) => panic!("应当只是不适用，实际是致命错误：{stop}"),
    }
}

/// 行块布局、按列号取字段、名字去掉前 4 个字符、取第 1 个字符作编号的一份配置，可在上面改动
fn config(edit: impl FnOnce(&mut serde_json::Value)) -> FormatConfig {
    let mut json = serde_json::json!({
        "name": "t",
        "files": { "include": ["*.xlsx"] },
        "reader": { "kind": "spreadsheet" },
        "match": { "header_text": ["VOLT", "EQE"] },
        "chip_name": { "source": "file_stem" },
        "performance": {
            "layout": { "type": "row_bands", "separator": { "type": "blank_line" } },
            "header": { "offset": 0, "size": 1 },
            "fields": { "locator": "by_index", "u": 1, "j": 3, "luminance": 5, "eqe": 6 },
            "device_name": { "source": "block_first_cell", "strip_chars": 4, "template": "{text}@{chip}" },
            "site_number": { "from": "rest_char", "index": 0 }
        },
        "device_slots": { "count": 8, "mapping": "site_minus_1", "tags": "letters" }
    });
    edit(&mut json);
    FormatConfig::parse(&json.to_string()).unwrap()
}

/// 只有一份配置时它停在哪一步、为什么
fn stop_of(path: &Path, configs: &[FormatConfig]) -> (Stage, String) {
    let mut all = stops(path, configs);
    assert_eq!(all.len(), 1, "{all:?}");
    let (_, stage, reason) = all.remove(0);
    (stage, reason)
}

/// 内置配置链：每份配置各停在哪一步
#[test]
fn builtin_configs_stop_where_expected() {
    let dir = unique_temp_dir("stages_builtin");
    let configs = builtin::configs();
    let page = |rows: &[Option<Point>]| new_layout(&dir, STEM, rows);

    // 读不出来：两种电子表格配置都停在读取
    let broken = dir.join("broken.xlsx");
    fs::write(&broken, "这不是工作簿").unwrap();
    let all = stops(&broken, configs);
    assert_eq!(all.len(), 2);
    for (name, stage, reason) in &all {
        assert_eq!(*stage, Stage::Read, "{name}");
        assert!(reason.starts_with("电子表格打不开"), "{reason}");
    }

    // 只有表头一行：行数、列宽都对不上（先查行数）
    let all = stops(&page(&[]), configs);
    assert_eq!(
        all,
        [
            ("xpqy-columnbands".into(), Stage::Match, "match.min_rows：表格只有 1 行，少于要求的 2 行".into()),
            ("xpqy-rowblocks".into(), Stage::Match, "match.min_rows：表格只有 1 行，少于要求的 2 行".into()),
        ]
    );

    // 文件名主干切不出芯片名
    let all = stops(&new_layout(&dir, "c1", &[Some(("Site1", 0.0)), Some(("Site1", 1.0))]), configs);
    assert_eq!(all[1], ("xpqy-rowblocks".into(), Stage::ChipName, "文件名主干按 \",\" 切不出第 3 段".into()));

    // 数据区里全是首格为空的行：切不出器件块
    let all = stops(&page(&[Some(("", 0.0)), Some(("", 1.0))]), configs);
    assert_eq!(all[1], ("xpqy-rowblocks".into(), Stage::Layout, "数据区共 2 行，没有切出任何器件块".into()));

    // 器件名不足 4 个字符
    let all = stops(&page(&[Some(("abc", 0.0))]), configs);
    assert_eq!(all[1], ("xpqy-rowblocks".into(), Stage::DeviceName, "器件名 \"abc\" 不足 4 个字符".into()));

    // 编号：是 0、不是数字、没有字符可用
    let all = stops(&page(&[Some(("Site0", 0.0))]), configs);
    assert_eq!(all[1], ("xpqy-rowblocks".into(), Stage::SiteNumber, "编号 \"0\" 为 0（编号从 1 起）".into()));
    let all = stops(&page(&[Some(("SiteX", 0.0))]), configs);
    assert_eq!(all[1], ("xpqy-rowblocks".into(), Stage::SiteNumber, "\"X\" 的第 1 个字符不是数字".into()));
    let all = stops(&page(&[Some(("Site", 0.0))]), configs);
    assert_eq!(all[1], ("xpqy-rowblocks".into(), Stage::SiteNumber, "\"\" 的第 1 个字符不是数字".into()));

    // 正常文件：列块布局先在格式识别停下，行块布局成功
    let parsed = parse_full(&page(&[Some(("Site1", 0.0)), Some(("Site1", 1.0)), None, Some(("Site2", 0.0))]), configs).unwrap();
    assert_eq!(parsed.config, "xpqy-rowblocks");
    assert_eq!(parsed.attempts.len(), 1);
    assert_eq!(parsed.attempts[0].config, "xpqy-columnbands");
    assert_eq!(parsed.attempts[0].stop.stage(), Stage::Match);
    fs::remove_dir_all(&dir).ok();
}

/// 致命的状态：配置对得上、数据本身有问题，原因原样带给入口层
#[test]
fn fatal_stop_is_reported_with_its_reason() {
    let dir = unique_temp_dir("stages_fatal");
    let path = new_layout(&dir, STEM, &[Some(("Site1", 0.0)), None, Some(("Site1", 1.0))]);
    match parse_full(&path, builtin::configs()).unwrap_err() {
        ParseError::Data(stop) => assert_eq!(stop, Stop::DuplicateSite { site: 1 }),
        ParseError::NotApplicable(attempts) => panic!("{attempts:?}"),
    }
    let error = parse_file(&path).unwrap_err();
    assert_eq!(error.to_string(), format!("{STEM} 表格的格式不受支持（器件编号重复：编号 1 出现了不止一次）"));
    fs::remove_dir_all(&dir).ok();
}

/// 其余步骤：各用一个走不到内置配置的输入，停在哪一步、为什么
#[test]
fn every_step_can_be_named() {
    let dir = unique_temp_dir("stages_steps");
    let one = |path: &Path, edit: &dyn Fn(&mut serde_json::Value)| stop_of(path, std::slice::from_ref(&config(edit)));
    let rows = [Some(("Site1", 0.0)), Some(("Site1", 1.0))];

    // 选网格：要第 2 个网格，文件里只有 1 个
    let path = new_layout(&dir, STEM, &rows);
    assert_eq!(
        one(&path, &|json| json["performance"]["grid"] = serde_json::json!({ "select": "by_index", "index": 1 })),
        (Stage::Grid, "配置要的第 2 个网格不存在（文件里共 1 个）".into())
    );

    // 数据区：表头 4 行，表格只有 3 行
    assert_eq!(
        one(&path, &|json| json["performance"]["header"] = serde_json::json!({ "offset": 0, "size": 4 })),
        (Stage::Layout, "表头之后没有数据行（表头 4 行，表格只有 3 行）".into())
    );

    // 器件命名：要去掉的前缀不在开头；转不出文字的首格
    assert_eq!(
        one(&new_layout(&dir, "prefix", &[Some(("Unit1", 0.0))]), &|json| {
            json["performance"]["device_name"] = serde_json::json!({ "source": "block_first_cell", "strip_prefix": "Site", "template": "{text}@{chip}" })
        }),
        (Stage::DeviceName, "器件名 \"Unit1\" 不以 \"Site\" 开头".into())
    );
    let boolean = new_layout(&dir, "boolean", &[Some(("Site1", 0.0))]);
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    // 表头照常带着（过得了格式识别），器件块的首格是个布尔值
    for (col, text) in ["Site", "VOLT(V)", "EQE(%)"].iter().enumerate() {
        ws.write(0, col as u16, *text).unwrap();
    }
    ws.write_boolean(1, 0, true).unwrap();
    ws.write(1, 1, 0.0).unwrap();
    wb.save(&boolean).unwrap();
    let plain = config(|_| {});
    assert_eq!(
        stop_of(&boolean, std::slice::from_ref(&plain)),
        (Stage::DeviceName, "第 1 个器件块的首格不是文字（第 2 行第 1 列）".into())
    );

    // 编号：整个剩余文字应是数字
    assert_eq!(
        one(&new_layout(&dir, "sitea", &[Some(("SiteA", 0.0))]), &|json| json["performance"]["site_number"] = serde_json::json!({ "from": "rest_number" })),
        (Stage::SiteNumber, "\"A\" 不是编号（应为十进制数字）".into())
    );

    // 字段定位：按表头文字找不到；按列号超出网格
    assert_eq!(
        one(&path, &|json| json["performance"]["fields"] = serde_json::json!({ "locator": "by_header_text", "u": "VOLT", "j": "Foo", "luminance": "Luminance", "eqe": "EQE" })),
        (Stage::Fields, "块上方与表头行里找不到含 \"Foo\" 的列".into())
    );
    assert_eq!(
        one(&path, &|json| json["performance"]["fields"]["eqe"] = serde_json::json!(9)),
        (Stage::Fields, "字段在第 10 列，超出网格宽度（7 列）".into())
    );
    fs::remove_dir_all(&dir).ok();
}

/// `match.header_text`：最后一个表头行里这些文字都要出现（不分大小写、忽略首尾空白）；
/// 与 `grid_width` 并用时都要满足；表头不在第一行时只看最后一个表头行
#[test]
fn header_text_is_looked_up_in_the_last_header_row() {
    let dir = unique_temp_dir("stages_header_text");
    let path = new_layout(&dir, STEM, &[Some(("Site1", 0.0)), Some(("Site1", 1.0))]);
    // 命中：大小写、首尾空白不计
    let hit = config(|json| json["match"] = serde_json::json!({ "header_text": [" volt ", "eqe"], "grid_width": 7 }));
    assert!(parse_full(&path, std::slice::from_ref(&hit)).is_ok());
    // 不命中：停在格式识别
    let miss = config(|json| json["match"]["header_text"] = serde_json::json!(["VOLT", "Radiance"]));
    assert_eq!(stop_of(&path, std::slice::from_ref(&miss)), (Stage::Match, "match.header_text：最后一个表头行里找不到 \"Radiance\"".into()));
    // 与 grid_width 并用：列宽不对时先报列宽
    let narrow = config(|json| json["match"] = serde_json::json!({ "header_text": "VOLT", "grid_width": 8 }));
    assert_eq!(stop_of(&path, std::slice::from_ref(&narrow)), (Stage::Match, "match.grid_width：表格宽度为 7 列，不在要求的范围内".into()));

    // 表头在第二行（上面一行是标题）：只看最后一个表头行
    let titled = dir.join("titled.xlsx");
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    ws.write(0, 0, "Test report").unwrap();
    for (col, text) in ["Site", "VOLT(V)", "CURR(mA)", "CD", "PDCURR(A)", "Luminance", "EQE(%)"].iter().enumerate() {
        ws.write(1, col as u16, *text).unwrap();
    }
    for row in 2..4u32 {
        ws.write(row, 0, "Site1").unwrap();
        ws.write(row, 1, (row - 2) as f64).unwrap();
        ws.write(row, 3, 0.1).unwrap();
        ws.write(row, 5, 10.0).unwrap();
        ws.write(row, 6, 5.0).unwrap();
    }
    wb.save(&titled).unwrap();
    let second = |text: &str| {
        config(|json| {
            json["performance"]["header"] = serde_json::json!({ "offset": 1, "size": 1 });
            json["match"] = serde_json::json!({ "header_text": text });
        })
    };
    assert!(parse_full(&titled, std::slice::from_ref(&second("VOLT"))).is_ok());
    assert_eq!(stop_of(&titled, std::slice::from_ref(&second("Report"))), (Stage::Match, "match.header_text：最后一个表头行里找不到 \"Report\"".into()));
    fs::remove_dir_all(&dir).ok();
}

/// 提示是可枚举的 `Notice`，渲染后的文案与以前逐字相同
#[test]
fn notices_are_enumerable() {
    let dir = unique_temp_dir("stages_notices");
    let configs = builtin::configs();
    let spectra = dir.join(format!("{SPEC}.csv"));

    // 光谱文件缺失 + 编号超出槽位数
    let path = new_layout(&dir, STEM, &[Some(("Site1", 0.0)), None, Some(("Site9", 1.0))]);
    let parsed = parse_full(&path, configs).unwrap();
    assert_eq!(parsed.notices, [Notice::SpectraMissing("光谱文件缺失".into()), Notice::SlotsOverflow { count: 1 }]);
    assert_eq!(parsed.notices.iter().map(Notice::stage).collect::<Vec<_>>(), [Stage::Spectra, Stage::Slots]);
    assert_eq!(parsed.warning, Some(format!("{STEM} 光谱文件缺失；{STEM} 配置槽位数不足，多余数据已跳过（1 个器件）")));

    // 光谱文件读不出来（内置配置没有单独给文案，与"缺失"同文案）
    fs::write(&spectra, b"SiteNumber,Voltage(V),\xc4\xe3\xba\xc3,401\nSite1,0,1\n").unwrap();
    let parsed = parse_full(&path, configs).unwrap();
    assert_eq!(parsed.notices[0], Notice::SpectraUnreadable("光谱文件缺失".into()));

    // 光谱文件对不上
    fs::write(&spectra, "SiteNumber,Voltage(V),400").unwrap();
    let parsed = parse_full(&path, configs).unwrap();
    assert_eq!(parsed.notices[0], Notice::SpectraMismatch("光谱文件不匹配".into()));

    // 旧格式：有器件没拿到光谱
    let devices: Vec<OldDeviceSpec> = (0..8)
        .map(|_| OldDeviceSpec { u: vec![0.0, 1.0], j: vec![0.1, 0.1], lumi: vec![10.0, 10.0], eqe: vec![5.0, 5.0] })
        .collect();
    let old = write_old_format_ex(&dir, "c13", &devices, None, OldVariant { infrared: false, sheet_count: 0 });
    let parsed = parse_full(&old, configs).unwrap();
    assert_eq!(parsed.config, "xpqy-columnbands");
    assert_eq!(parsed.notices, [Notice::SpectraMissing("光谱数据缺失".into())]);
    assert_eq!(parsed.warning.as_deref(), Some("c13 光谱数据缺失"));
    fs::remove_dir_all(&dir).ok();
}

/// 目录解析同样带着结构化信息：各片子用的配置、读不出的文件停在哪一步
#[test]
fn directory_outcome_keeps_the_details() {
    let dir = unique_temp_dir("stages_dir");
    new_layout(&dir, STEM, &[Some(("Site1", 0.0)), Some(("Site1", 1.0))]);
    new_layout(&dir, "c2", &[Some(("Site1", 0.0))]);
    let outcome = parse_dir(&dir).unwrap();
    assert_eq!(outcome.chips.len(), 1);
    assert_eq!(outcome.matched.len(), 1);
    assert_eq!(outcome.matched[0].config, "xpqy-rowblocks");
    assert_eq!(outcome.matched[0].attempts[0].config, "xpqy-columnbands");
    assert_eq!(outcome.errors, ["c2 表格的格式不受支持"]);
    assert_eq!(outcome.failures.len(), 1);
    assert_eq!(outcome.failures[0].stem, "c2");
    let stages = match &outcome.failures[0].error {
        ParseError::NotApplicable(attempts) => attempts.iter().map(|attempt| (attempt.config.as_str(), attempt.stop.stage())).collect::<Vec<_>>(),
        error => panic!("{error:?}"),
    };
    assert_eq!(stages, [("xpqy-columnbands", Stage::Match), ("xpqy-rowblocks", Stage::ChipName)]);
    // 单文件入口的错误里也带着
    let error = parse_file(&dir.join("c2.xlsx")).unwrap_err();
    assert!(matches!(&error, CoreError::UnsupportedFormat { attempts, .. } if attempts.len() == 2), "{error}");
    fs::remove_dir_all(&dir).ok();
}
