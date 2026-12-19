//! ledata-cli 集成测试：退出码、错误路径、JSON/TSV 输出（合成 fixture）。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use assert_cmd::Command;

fn unique_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("ledata_cli_{tag}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// 最小新格式 fixture（结构与 ledata-core/tests/common 一致），含光谱文件
fn write_new_format_fixture(dir: &Path, chip: &str) -> PathBuf {
    let devices = 2usize;
    let rows = 3usize; // 每器件数据行数
    let wl_full = 800usize;

    let path = dir.join(format!("20260101 000000,Data,{chip}.xlsx"));
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    let headers = ["Site", "VOLT(V)", "CURR(mA)", "CD", "PDCURR(A)", "Luminance", "EQE(%)", "PeakWL"];
    for (c, h) in headers.iter().enumerate() {
        ws.write(0, c as u16, *h).unwrap();
    }
    let mut row: u32 = 1;
    for d in 0..devices {
        for i in 0..rows {
            ws.write(row, 0, &format!("Site{}", d + 1)).unwrap();
            let u = (i + 1) as f64;
            ws.write(row, 1, u).unwrap();
            ws.write(row, 2, u * 0.5).unwrap();
            ws.write(row, 3, u).unwrap();
            ws.write(row, 5, u * 10.0).unwrap();
            ws.write(row, 6, u).unwrap();
            row += 1;
        }
        if d + 1 < devices {
            row += 1; // 分隔空行
        }
    }
    wb.save(&path).unwrap();

    let spc = dir.join(format!("20260101 000000,VASpectrum,{chip}.csv"));
    let mut content = String::from("SiteNumber,Voltage(V),");
    content += &(0..wl_full).map(|i| (200.0 + i as f64 * 0.5).to_string()).collect::<Vec<_>>().join(",");
    content += "\n";
    for d in 0..devices {
        for i in 0..rows {
            content += &format!("Site{},", (i + 1) as f64);
            content += &(0..wl_full)
                .map(|w| ((d * 100 + i * 10 + w) as f64 * 0.001).to_string())
                .collect::<Vec<_>>()
                .join(",");
            content += "\n";
        }
    }
    fs::write(spc, content).unwrap();
    path
}

/// 仓库里的内置配置（随安装包进安装目录 `builtin-configs\` 的源文件）：测试里让 CLI 到这里找内置配置，
/// 不看可执行文件旁边的目录
const BUILTIN_CONFIGS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../src-tauri/resources/builtin-configs");

/// 只用内置配置：不去读开发机上配置目录里的用户配置
fn cmd() -> Command {
    let mut command = Command::cargo_bin("ledata-cli").unwrap();
    command.env("LEDATA_CONFIG_DIR", unique_temp_dir("no_user_configs"));
    command.env("LEDATA_BUILTIN_DIR", BUILTIN_CONFIGS_DIR);
    command
}

/// 配置目录指向指定目录
fn cmd_with(configs: &Path) -> Command {
    let mut command = Command::cargo_bin("ledata-cli").unwrap();
    command.env("LEDATA_CONFIG_DIR", configs).env("LEDATA_BUILTIN_DIR", BUILTIN_CONFIGS_DIR);
    command
}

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

/// DEMO 配置能读的表：表头 + 器件块（块之间空一行），每块 2 个电压点
fn write_demo_fixture(dir: &Path, stem: &str, devices: &[&str]) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let path = dir.join(format!("{stem}.xlsx"));
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    for (col, text) in ["Device", "V", "I", "J", "P", "L", "EQE"].iter().enumerate() {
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

fn stdout_json(output: &assert_cmd::assert::Assert) -> serde_json::Value {
    serde_json::from_slice(&output.get_output().stdout).unwrap()
}

fn stderr_text(output: &assert_cmd::assert::Assert) -> String {
    String::from_utf8_lossy(&output.get_output().stderr).into_owned()
}

/// `--list-formats` 的清单里以 name 开头的那一行，按空白切开
fn listed(text: &str, name: &str) -> Vec<String> {
    text.lines()
        .find(|line| line.trim_start().starts_with(name))
        .unwrap_or_else(|| panic!("{name} 不在清单里：\n{text}"))
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

#[test]
fn nonexistent_path_exit_2() {
    cmd()
        .arg("Z:/definitely/not/here.xlsx")
        .assert()
        .failure()
        .code(2)
        .stderr(predicates::str::contains("路径不存在"));
}

#[test]
fn empty_dir_exit_1() {
    let dir = unique_temp_dir("empty");
    cmd()
        .arg(&dir)
        .assert()
        .failure()
        .code(1)
        .stderr(predicates::str::contains("该目录为空"));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn summary_json_and_voltage_segment() {
    let dir = unique_temp_dir("summary");
    let path = write_new_format_fixture(&dir, "c1");

    // 默认摘要：无数组字段，无光谱段
    let out = cmd().arg(&path).assert().success().code(0).get_output().stdout.clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["voltage"], serde_json::Value::Null);
    let d0 = &v["chips"][0]["devices"][0];
    assert_eq!(d0["name"], "S1@c1");
    assert!(d0.get("u").is_none(), "摘要不应含原始数组");
    assert!(d0["spectra"].is_null());

    // 指定电压 → 光谱段
    let out = cmd()
        .arg(&path)
        .args(["--voltage", "2.9"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    let d0 = &v["chips"][0]["devices"][0];
    let sp = &d0["spectra"];
    assert!(!sp.is_null());
    assert_eq!(sp["matched_index"], 2); // u=[1,2,3] → 2.9 最近 3
    assert_eq!(sp["matched_voltage"], 3.0);

    // --full：含原始数组
    let out = cmd()
        .arg(&path)
        .arg("--full")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    let d0 = &v["chips"][0]["devices"][0];
    assert_eq!(d0["u"].as_array().unwrap().len(), 3);
    assert_eq!(d0["spectra"].as_array().unwrap().len(), 3);

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn site_filter_and_csv_outputs() {
    let dir = unique_temp_dir("csv");
    let path = write_new_format_fixture(&dir, "c2");

    // site 过滤后只剩 1 个器件
    let out = cmd()
        .arg(&path)
        .args(["--site", "2"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert!(v["chips"][0]["devices"][0].is_null());
    assert!(!v["chips"][0]["devices"][1].is_null());

    // performance TSV：GUI 同口径表头
    let out = cmd()
        .arg(&path)
        .args(["--csv", "performance"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(out).unwrap();
    let expected = concat!(
        "U\tJ\tLuminance\tEQE\tJ\tLuminance\tEQE\n",
        "V\tmA/cm²\tcd/m²\t%\tmA/cm²\tcd/m²\t%\n",
        "\tS1@c2\tS1@c2\tS1@c2\tS2@c2\tS2@c2\tS2@c2\n"
    );
    assert!(text.starts_with(expected));

    // spectra TSV 需要 --voltage
    cmd()
        .arg(&path)
        .args(["--csv", "spectra"])
        .assert()
        .failure()
        .code(2)
        .stderr(predicates::str::contains("--csv spectra 需要 --voltage"));

    let out = cmd()
        .arg(&path)
        .args(["--csv", "spectra", "--voltage", "2.0"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("Wavelength\tIntensity\tIntensity\nnm\n\tS1@c2\tS2@c2"));
    // 波长列 = 全量 [115..770] 窗口 → 655 数据行 + 3 表头行
    assert_eq!(text.lines().count(), 3 + 655);

    // 未知 --csv 取值
    cmd()
        .arg(&path)
        .args(["--csv", "bogus"])
        .assert()
        .failure()
        .code(2);

    fs::remove_dir_all(&dir).ok();
}

/// `--config-dir` 打印配置目录；`--list-formats` 列出可用配置与有错的配置（有错 → 退出码 1）
#[test]
fn config_dir_and_list_formats() {
    let work = unique_temp_dir("list");
    let configs = work.join("configs");

    // 目录还不存在：只有内置配置，不算错
    let output = cmd_with(&configs).arg("--config-dir").assert().success();
    assert_eq!(String::from_utf8(output.get_output().stdout.clone()).unwrap().trim(), configs.display().to_string());

    let output = cmd_with(&configs).arg("--list-formats").assert().success().code(0);
    let text = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(text.contains(&format!("内置配置目录：{BUILTIN_CONFIGS_DIR}（只读，随安装包更新）")), "{text}");
    if cfg!(windows) {
        assert!(text.contains("配置备份目录："), "{text}");
    }
    assert!(text.contains(&format!("配置目录：{}（还不存在", configs.display())), "{text}");
    assert!(text.contains("可用配置（按尝试顺序"));
    for name in ["xpqy-columnbands", "xpqy-rowblocks"] {
        assert_eq!(listed(&text, name), [name, "priority", "0", "内置", "xlsx", "xls", "xlsm", "xlsb", "ods"]);
    }
    assert_eq!(listed(&text, "text-tsv"), ["text-tsv", "priority", "0", "内置", "txt", "tsv"]);
    assert!(!text.contains("有错的配置"));

    // 装了一份用户配置和一份坏配置：用户配置排在内置之后并注明来自哪个文件，坏配置列出原因
    fs::create_dir(&configs).unwrap();
    fs::write(configs.join("demo.json"), DEMO).unwrap();
    fs::write(configs.join("broken.json"), "{ 这不是 JSON").unwrap();

    let output = cmd_with(&configs).arg("--list-formats").assert().failure().code(1);
    let text = String::from_utf8(output.get_output().stdout.clone()).unwrap();
    assert!(text.contains(&format!("配置目录：{}\n", configs.display())), "{text}");
    assert_eq!(listed(&text, "demo"), ["demo", "priority", "0", "demo.json", "xlsx"]);
    let position = |name: &str| text.lines().position(|line| line.trim_start().starts_with(name)).unwrap();
    assert!(position("text-tsv") < position("demo"), "内置配置在前");
    assert!(text.contains("有错的配置（已忽略）："));
    assert!(text.contains("配置文件 broken.json 有错，已忽略：配置 JSON 无法解析"));
    fs::remove_dir_all(&work).ok();
}

/// 安装目录的布局：CLI 在 `cli\` 下、内置配置在 `builtin-configs\` 下——不靠环境变量也找得到内置配置；
/// 找不到时 `--list-formats` 说明情况，退出码 1
#[test]
fn builtin_configs_are_found_in_the_install_layout() {
    let work = unique_temp_dir("install");
    let cli = work.join("cli");
    fs::create_dir(&cli).unwrap();
    let exe = cli.join("ledata-cli.exe");
    fs::copy(assert_cmd::cargo::cargo_bin("ledata-cli"), &exe).unwrap();
    let stdout = |assert: assert_cmd::assert::Assert| String::from_utf8(assert.get_output().stdout.clone()).unwrap();

    // 安装目录里还没有内置配置目录：内置的格式用不了，要说得明白
    let output = Command::new(&exe)
        .env("LEDATA_CONFIG_DIR", work.join("configs"))
        .env_remove("LEDATA_BUILTIN_DIR")
        .arg("--list-formats")
        .assert()
        .failure()
        .code(1);
    let text = stdout(output);
    assert!(text.contains("内置配置目录：没有找到"), "{text}");
    assert!(!text.contains("xpqy-rowblocks"), "{text}");

    // 与安装包相同的布局：`cli\` 的上一级有 `builtin-configs\`
    let builtin = work.join("builtin-configs");
    fs::create_dir(&builtin).unwrap();
    for file in fs::read_dir(BUILTIN_CONFIGS_DIR).unwrap().flatten() {
        if file.path().extension().is_some_and(|extension| extension == "json") {
            fs::copy(file.path(), builtin.join(file.file_name())).unwrap();
        }
    }
    let output = Command::new(&exe)
        .env("LEDATA_CONFIG_DIR", work.join("configs"))
        .arg("--list-formats")
        .assert()
        .success()
        .code(0);
    let text = stdout(output);
    assert!(text.contains(&format!("内置配置目录：{}（只读，随安装包更新）", builtin.display())), "{text}");
    assert_eq!(listed(&text, "xpqy-rowblocks"), ["xpqy-rowblocks", "priority", "0", "内置", "xlsx", "xls", "xlsm", "xlsb", "ods"]);
    fs::remove_dir_all(&work).ok();
}

/// 配置目录里的用户配置默认就能用（`formats` 指明是哪份配置读的）；`--format` 只用点名的那份
#[test]
fn user_config_is_used_by_default_and_by_name() {
    let work = unique_temp_dir("select");
    let configs = work.join("configs");
    fs::create_dir(&configs).unwrap();
    fs::write(configs.join("demo.json"), DEMO).unwrap();
    let path = write_demo_fixture(&work.join("data"), "sample", &["D1", "D2"]);
    let device_names = |v: &serde_json::Value| -> Vec<String> {
        v["chips"][0]["devices"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|device| device["name"].as_str())
            .map(str::to_string)
            .collect()
    };

    let output = cmd_with(&configs).arg(&path).assert().success();
    let v = stdout_json(&output);
    assert_eq!(v["formats"], serde_json::json!(["demo"]));
    assert_eq!(device_names(&v), ["T1@sample", "T2@sample"]);

    // 用读不了它的配置：只有这一份被尝试，报不支持
    let output = cmd_with(&configs).arg(&path).args(["--format", "demo"]).assert().success();
    assert_eq!(stdout_json(&output)["formats"], serde_json::json!(["demo"]));
    cmd_with(&configs)
        .arg(&path)
        .args(["--format", "text-tsv"])
        .assert()
        .failure()
        .code(1)
        .stderr(predicates::str::contains("sample 表格的格式不受支持"));

    // 点名一份不存在的配置 → 2，并列出可用的
    cmd_with(&configs)
        .arg(&path)
        .args(["--format", "nope"])
        .assert()
        .failure()
        .code(2)
        .stderr(predicates::str::contains("没有名为 \"nope\" 的配置"))
        .stderr(predicates::str::contains("xpqy-columnbands、xpqy-rowblocks、text-tsv、demo"));
    fs::remove_dir_all(&work).ok();
}

/// `--config`：不带数据路径时只校验；没装进配置目录的配置文件也能直接拿来解析
#[test]
fn config_file_can_be_checked_and_used_before_install() {
    let work = unique_temp_dir("config_file");
    // 配置目录不存在：这份配置文件没安装
    let configs = work.join("configs");
    let file = work.join("demo.json");
    fs::write(&file, DEMO).unwrap();
    let path = write_demo_fixture(&work.join("data"), "sample", &["D1"]);

    let output = cmd_with(&configs).arg("--config").arg(&file).assert().success();
    assert_eq!(String::from_utf8(output.get_output().stdout.clone()).unwrap().trim(), "配置 \"demo\" 校验通过（能打开的文件：*.xlsx）");

    // 文件范围是固定文件名时，提示里照写 include 的写法（不是留空）
    let fixed = work.join("fixed.json");
    fs::write(&fixed, DEMO.replace("\"demo\"", "\"fixed\"").replace("\"*.xlsx\"", "\"PEQE.txt\"")).unwrap();
    let output = cmd_with(&configs).arg("--config").arg(&fixed).assert().success();
    assert_eq!(String::from_utf8(output.get_output().stdout.clone()).unwrap().trim(), "配置 \"fixed\" 校验通过（能打开的文件：PEQE.txt）");

    let output = cmd_with(&configs).arg("--config").arg(&file).arg(&path).assert().success();
    assert_eq!(stdout_json(&output)["formats"], serde_json::json!(["demo"]));
    // 不指定的话读不了：没装进配置目录的配置不参与
    cmd_with(&configs).arg(&path).assert().failure().code(1);

    // 有问题的配置文件 → 2
    let bad = work.join("bad.json");
    fs::write(&bad, "{ 这不是 JSON").unwrap();
    cmd_with(&configs)
        .arg("--config")
        .arg(&bad)
        .assert()
        .failure()
        .code(2)
        .stderr(predicates::str::contains("配置文件 "))
        .stderr(predicates::str::contains("不合法"));
    cmd_with(&configs)
        .arg("--config")
        .arg(work.join("missing.json"))
        .assert()
        .failure()
        .code(2)
        .stderr(predicates::str::contains("配置文件不存在"));

    // 与 --format 互斥
    cmd_with(&configs)
        .arg("--config")
        .arg(&file)
        .args(["--format", "demo"])
        .arg(&path)
        .assert()
        .failure()
        .code(2);
    fs::remove_dir_all(&work).ok();
}

/// 配置目录里有坏配置：提示一次（stderr），其余配置照常工作；`--format` / `--config` 不经配置目录，不提示
#[test]
fn broken_config_is_reported_once_and_the_rest_still_work() {
    let work = unique_temp_dir("broken");
    let configs = work.join("configs");
    fs::create_dir(&configs).unwrap();
    fs::write(configs.join("demo.json"), DEMO).unwrap();
    fs::write(configs.join("broken.json"), "{ 这不是 JSON").unwrap();
    let dir = work.join("data");
    write_demo_fixture(&dir, "a", &["D1"]);
    write_demo_fixture(&dir, "b", &["D2"]);

    let output = cmd_with(&configs).arg(&dir).assert().success();
    assert_eq!(stderr_text(&output).matches("配置文件 broken.json 有错").count(), 1);
    assert_eq!(stdout_json(&output)["formats"], serde_json::json!(["demo", "demo"]));

    let output = cmd_with(&configs).arg(&dir).args(["--format", "demo"]).assert().success();
    assert!(output.get_output().stderr.is_empty());
    let output = cmd_with(&configs).arg(&dir).arg("--config").arg(configs.join("demo.json")).assert().success();
    assert!(output.get_output().stderr.is_empty());
    fs::remove_dir_all(&work).ok();
}

/// `--debug`（stderr）：读出来时报哪份配置读的、其余配置各停在哪一步；读不出来时每份配置各停在哪一步
#[test]
fn debug_reports_the_stop_of_every_config() {
    let dir = unique_temp_dir("debug");
    let path = write_new_format_fixture(&dir, "c3");

    // 不带 --debug：stderr 干净
    let output = cmd().arg(&path).assert().success();
    assert!(output.get_output().stderr.is_empty());

    let output = cmd().arg(&path).arg("--debug").assert().success();
    let stderr = stderr_text(&output);
    assert!(stderr.contains("[debug] 20260101 000000,Data,c3 由 xpqy-rowblocks 读出"), "{stderr}");
    assert!(stderr.contains("[debug] \txpqy-columnbands：停在「"), "{stderr}");

    // 读不出来的文件：每份适用的配置各一行，随后是原有的报错
    let junk = dir.join("junk.xlsx");
    fs::write(&junk, "这不是表格").unwrap();
    let output = cmd().arg(&junk).arg("--debug").assert().failure().code(1);
    let stderr = stderr_text(&output);
    assert!(stderr.contains("[debug] junk：xpqy-columnbands：停在「读取」："), "{stderr}");
    assert!(stderr.contains("[debug] junk：xpqy-rowblocks：停在「读取」："), "{stderr}");
    assert!(stderr.contains("junk 表格的格式不受支持"), "{stderr}");

    // 文件名不在任何配置的候选里
    let other = dir.join("notes.pdf");
    fs::write(&other, "x").unwrap();
    let output = cmd().arg(&other).arg("--debug").assert().failure().code(1);
    assert!(stderr_text(&output).contains("[debug] notes：文件名不在任何配置的候选里"));

    // 目录：读出来的（文件名主干在前，片名不同时一并报）和失败的（按文件名）都报
    let output = cmd().arg(&dir).arg("--debug").assert().success();
    let stderr = stderr_text(&output);
    assert!(stderr.contains("[debug] 20260101 000000,Data,c3 由 xpqy-rowblocks 读出（芯片 c3）"), "{stderr}");
    assert!(stderr.contains("[debug] junk：xpqy-columnbands：停在「读取」："), "{stderr}");
    fs::remove_dir_all(&dir).ok();
}
