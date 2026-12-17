//! 配置目录（`.session/PLAN-P2-CONFIG-AI.md` 第 4 节）：内置配置之外，从配置目录加载用户配置。
//! 这里的几个测试都要改进程的 `LEDATA_CONFIG_DIR`，所以轮流做（环境变量是全局的）。

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use common::*;
use ledata_core::{catalog, parse_dir, parse_file, parse_file_with, supported_extensions, FormatConfig, Notice, Stage};

/// 一份用户配置：每器件一块（空行分隔）、按列号取字段、名字去掉前缀 "D" 后是编号、4 个槽位。
/// 器件名模板与内置配置不同，结果一眼能分清是哪份配置读的
const DEMO: &str = r#"
{
  "name": "demo",
  "files": { "include": ["*.xlsx"] },
  "reader": { "kind": "spreadsheet" },
  "match": { "header_text": "EQE" },
  "chip_name": { "source": "file_stem" },
  "performance": {
    "layout": { "type": "row_bands", "separator": { "type": "blank_line" } },
    "header": { "offset": 0, "size": 1 },
    "fields": { "locator": "by_index", "u": 1, "j": 3, "luminance": 5, "eqe": 6 },
    "device_name": { "source": "block_first_cell", "strip_prefix": "D", "template": "T{text}@{chip}" },
    "site_number": { "from": "rest_number" }
  },
  "device_slots": { "count": 4, "mapping": "site_minus_1", "tags": "letters" }
}
"#;

static TURN: Mutex<()> = Mutex::new(());

/// 让本测试独占"配置目录"这个设置：返回的哨兵存活期间别的测试不会来改
fn use_config_dir(dir: &Path) -> MutexGuard<'static, ()> {
    isolate_config_dir();
    let turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    std::env::set_var("LEDATA_CONFIG_DIR", dir);
    turn
}

/// 表头 + 器件块（块之间空一行），每块 2 个电压点。表头用的是设备软件的原话：内置行块配置按它认这种格式
fn sample(dir: &Path, stem: &str, devices: &[&str]) -> PathBuf {
    let path = dir.join(format!("{stem}.xlsx"));
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    for (col, text) in ["Site", "VOLT(V)", "CURR(mA)", "CD", "PDCURR(A)", "Luminance", "EQE(%)"].iter().enumerate() {
        ws.write(0, col as u16, *text).unwrap();
    }
    let mut row = 1;
    for (index, name) in devices.iter().enumerate() {
        if index > 0 {
            row += 1;
        }
        for i in 0..2u32 {
            ws.write(row, 0, *name).unwrap();
            ws.write(row, 1, i as f64).unwrap();
            ws.write(row, 3, 0.1).unwrap();
            ws.write(row, 5, 10.0).unwrap();
            ws.write(row, 6, 5.0).unwrap();
            row += 1;
        }
    }
    wb.save(&path).unwrap();
    path
}

/// 内置行块配置的副本：换了名字和器件名模板，`priority` 自定
fn mine(priority: i32) -> String {
    include_str!("../formats/xpqy-rowblocks.json")
        .replace("\"name\": \"xpqy-rowblocks\",", &format!("\"name\": \"mine\",\n  \"priority\": {priority},"))
        .replace("\"template\": \"S{text}@{chip}\"", "\"template\": \"X{text}@{chip}\"")
}

fn names_of(path: &Path) -> Vec<String> {
    parse_file(path).unwrap().0.devices.iter().flatten().map(|device| device.name.clone()).collect()
}

/// 配置目录里的配置，不带任何参数就能用；打开对话框的文件类型、清单也跟着变
#[test]
fn user_configs_are_used_by_the_default_entry_points() {
    let work = unique_temp_dir("p2_user");
    let configs = work.join("configs");
    fs::create_dir(&configs).unwrap();
    fs::write(configs.join("demo.json"), DEMO).unwrap();
    // 只认 *.dat 的配置：扩展名进了打开对话框的文件类型
    fs::write(configs.join("wide.json"), DEMO.replace("\"demo\"", "\"wide\"").replace("\"*.xlsx\"", "\"*.dat\"")).unwrap();
    let _turn = use_config_dir(&configs);
    let path = sample(&unique_temp_dir("p2_user_data"), "sample", &["D1", "D2"]);

    let (chip, warning) = parse_file(&path).unwrap();
    assert_eq!(warning, None);
    assert_eq!(chip.devices.len(), 4);
    let names: Vec<&str> = chip.devices.iter().flatten().map(|device| device.name.as_str()).collect();
    assert_eq!(names, ["T1@sample", "T2@sample"]);

    let outcome = parse_dir(path.parent().unwrap()).unwrap();
    assert_eq!(outcome.matched.iter().map(|matched| matched.config.as_str()).collect::<Vec<_>>(), ["demo"]);

    let set = catalog::load();
    assert_eq!(parse_file_with(&path, &set.configs).unwrap().matched.config, "demo");
    assert_eq!(catalog::config_dir().as_deref(), Some(configs.as_path()));
    let info = set.info();
    assert_eq!(info.iter().map(|info| info.name.as_str()).collect::<Vec<_>>(), ["xpqy-columnbands", "xpqy-rowblocks", "text-tsv", "demo", "wide"]);
    assert_eq!(info[3].file.as_deref(), Some(configs.join("demo.json").as_path()));
    assert!(info[0].file.is_none(), "内置配置没有文件");
    assert_eq!(info[4].extensions, ["dat"]);
    assert_eq!(supported_extensions(), ["xlsx", "xls", "xlsm", "xlsb", "ods", "txt", "tsv", "dat"]);
    fs::remove_dir_all(&work).ok();
}

/// 默认内置配置在前；用户配置把 `priority` 调大才排到前面。改了配置文件，下一次解析就按新的来
#[test]
fn builtins_go_first_unless_priority_is_higher() {
    let work = unique_temp_dir("p2_order");
    let configs = work.join("configs");
    fs::create_dir(&configs).unwrap();
    let _turn = use_config_dir(&configs);
    // 内置行块配置能读这份文件：名字去掉前 4 个字符后是编号
    let path = sample(&unique_temp_dir("p2_order_data"), "20260101 000000,Data,c1", &["Site1", "Site2"]);

    // 内置配置与用户配置都能读：默认走内置的
    fs::write(configs.join("mine.json"), mine(0)).unwrap();
    assert_eq!(names_of(&path), ["S1@c1", "S2@c1"]);
    let set = catalog::load();
    let full = parse_file_with(&path, &set.configs).unwrap();
    assert_eq!(full.matched.config, "xpqy-rowblocks");
    assert_eq!(full.matched.attempts.iter().map(|attempt| attempt.config.as_str()).collect::<Vec<_>>(), ["xpqy-columnbands"]);
    assert_eq!(set.info().iter().map(|info| info.name.as_str()).collect::<Vec<_>>(), ["xpqy-columnbands", "xpqy-rowblocks", "text-tsv", "mine"]);

    // priority 调大后排到内置前面
    fs::write(configs.join("mine.json"), mine(1)).unwrap();
    assert_eq!(names_of(&path), ["X1@c1", "X2@c1"]);
    let set = catalog::load();
    let full = parse_file_with(&path, &set.configs).unwrap();
    assert_eq!(full.matched.config, "mine");
    assert!(full.matched.attempts.is_empty(), "排在前面的配置成功时没有别的停点");
    assert_eq!((set.info()[0].name.as_str(), set.info()[0].priority), ("mine", 1));
    assert_eq!(FormatConfig::parse(&mine(1)).unwrap().priority, 1);
    fs::remove_dir_all(&work).ok();
}

/// 有错的配置跳过并记一条提示，不影响其余配置
#[test]
fn broken_configs_are_reported_and_skipped() {
    let work = unique_temp_dir("p2_broken");
    let configs = work.join("configs");
    fs::create_dir(&configs).unwrap();
    let _turn = use_config_dir(&configs);
    let renamed = |name: &str| DEMO.replace("\"demo\"", &format!("\"{name}\""));
    fs::write(configs.join("a1_broken.json"), "{ 这不是 JSON").unwrap();
    fs::write(configs.join("a2_invalid.json"), renamed("invalid").replace("\"name\": \"invalid\",", "\"name\": \"invalid\",\n  \"nope\": 1,")).unwrap();
    fs::write(configs.join("a3_builtin_name.json"), renamed("text-tsv")).unwrap();
    fs::write(configs.join("a4_twice.json"), renamed("twice")).unwrap();
    fs::write(configs.join("a5_twice_again.json"), renamed("twice")).unwrap();
    fs::write(configs.join("a6_empty_name.json"), renamed("  ")).unwrap();
    // GBK 编码的 JSON（里面有中文）
    fs::write(configs.join("a7_gbk.json"), [0x7b, 0x22, 0x6e, 0x61, 0x6d, 0x65, 0x22, 0x3a, 0x22, 0xc4, 0xe3, 0xba, 0xc3, 0x22, 0x7d]).unwrap();
    // 记事本保存时会带 BOM：照样能读
    fs::write(configs.join("z_demo.json"), format!("\u{feff}{DEMO}")).unwrap();
    fs::write(configs.join("notes.txt"), "不是配置").unwrap();

    let set = catalog::load();
    assert_eq!(set.configs.iter().map(|config| config.name.as_str()).collect::<Vec<_>>(), ["xpqy-columnbands", "xpqy-rowblocks", "text-tsv", "twice", "demo"]);
    let problems: Vec<(String, String)> = set
        .problems
        .iter()
        .map(|notice| match notice {
            Notice::ConfigInvalid { file, reason } => (file.clone(), reason.clone()),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(problems.iter().map(|(file, _)| file.as_str()).collect::<Vec<_>>(), ["a1_broken.json", "a2_invalid.json", "a3_builtin_name.json", "a5_twice_again.json", "a6_empty_name.json", "a7_gbk.json"]);
    let reason = |file: &str| -> &str {
        &problems.iter().find(|(name, _)| name == file).unwrap_or_else(|| panic!("{file} 没有被记录")).1
    };
    assert!(reason("a1_broken.json").starts_with("配置 JSON 无法解析"));
    assert!(reason("a2_invalid.json").contains("nope"));
    assert_eq!(reason("a3_builtin_name.json"), "配置名 \"text-tsv\" 与内置配置重名");
    assert_eq!(reason("a5_twice_again.json"), "配置名 \"twice\" 与另一份用户配置重名");
    assert_eq!(reason("a6_empty_name.json"), "name：配置名不能为空");
    assert_eq!(reason("a7_gbk.json"), "文件不是 UTF-8 编码");
    assert_eq!(set.problems[0].text(""), format!("配置文件 a1_broken.json 有错，已忽略：{}", reason("a1_broken.json")));
    assert_eq!(set.problems.iter().map(Notice::stage).collect::<Vec<_>>(), [Stage::Config; 6]);

    // 能读的配置照常起作用
    let path = sample(&unique_temp_dir("p2_broken_data"), "sample", &["D1"]);
    assert_eq!(names_of(&path), ["T1@sample"]);
    fs::remove_dir_all(&work).ok();
}

/// 配置目录不存在、或者根本没给：只有内置配置，不算错
#[test]
fn no_config_dir_means_builtins_only() {
    let work = unique_temp_dir("p2_none");
    let _turn = use_config_dir(&work.join("does-not-exist"));
    let set = catalog::load();
    assert_eq!(set.configs.len(), 3);
    assert!(set.problems.is_empty());
    assert!(set.files.iter().all(Option::is_none));
    assert_eq!(catalog::load_from(None).configs.len(), 3);

    // 目录里有、但不是 .json 的文件不算配置；扩展名不分大小写
    let configs = work.join("configs");
    fs::create_dir(&configs).unwrap();
    std::env::set_var("LEDATA_CONFIG_DIR", &configs);
    fs::write(configs.join("readme.txt"), DEMO).unwrap();
    fs::write(configs.join("demo.JSON"), DEMO).unwrap();
    assert_eq!(catalog::load().configs.len(), 4);
    fs::remove_dir_all(&work).ok();
}

/// 以字面的 `.扩展名` 结尾的写法（固定文件名、带片段的通配）也进打开对话框的文件类型；
/// 配置名的首尾空白不算数（ISSUES #22、#19）
#[test]
fn literal_suffixes_count_as_extensions_and_names_are_trimmed() {
    let work = unique_temp_dir("p2_suffix");
    let configs = work.join("configs");
    fs::create_dir(&configs).unwrap();
    let _turn = use_config_dir(&configs);
    let narrow = DEMO.replace("\"*.xlsx\"", "\"RESULT-*.dat\"");
    assert_eq!(FormatConfig::parse(&narrow.replace("\"demo\"", "\" narrow \"")).unwrap().name, "narrow");
    fs::write(configs.join("narrow.json"), narrow.replace("\"demo\"", "\" narrow \"")).unwrap();
    // 去掉空白后与上一份重名：照常按重名报
    fs::write(configs.join("z_again.json"), narrow.replace("\"demo\"", "\"narrow\"")).unwrap();
    // 两个通配取出同一个扩展名：清单里只列一次
    let twice = DEMO.replace("\"demo\"", "\"twice\"").replace("\"*.xlsx\"", "\"PEQE.txt\", \"*-PEQE.txt\"");
    fs::write(configs.join("twice.json"), twice).unwrap();

    let set = catalog::load();
    assert_eq!(set.configs.iter().map(|config| config.name.as_str()).collect::<Vec<_>>(), ["xpqy-columnbands", "xpqy-rowblocks", "text-tsv", "narrow", "twice"]);
    assert_eq!(set.info()[3].extensions, ["dat"]);
    assert_eq!(set.info()[4].extensions, ["txt"]);
    assert_eq!(supported_extensions(), ["xlsx", "xls", "xlsm", "xlsb", "ods", "txt", "tsv", "dat"]);
    assert_eq!(set.problems, [Notice::ConfigInvalid { file: "z_again.json".into(), reason: "配置名 \"narrow\" 与另一份用户配置重名".into() }]);
    fs::remove_dir_all(&work).ok();
}
