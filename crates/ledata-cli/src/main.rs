//! ledata-cli：ledata-core 之上的 clap 薄壳，无独立解析逻辑。
//! 默认输出摘要 JSON（保护 Agent 上下文）；--full 才输出全量。
//! 配置：默认用全部可用的配置（内置 + 配置目录）；--format / --config 只用一份；--list-formats 列清单；
//! --debug 把每份配置各停在哪一步报到 stderr（方案 P2 第 3 节的统一状态模型）。

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use clap::Parser;
use ledata_core::{Attempt, Chip, CoreError, FormatConfig, ParseError};
use serde_json::{json, Value};

#[derive(Parser)]
#[command(
    name = "ledata-cli",
    version,
    about = "LED 器件测试数据提取（xlsx / xls / xlsm / xlsb / ods / txt / tsv，以及配置目录里适配的其他格式），与 LEData GUI 同一解析核心",
    after_help = "退出码: 0 成功 / 1 数据类失败（--list-formats 发现有错的配置、或找不到内置配置目录时也是 1）/ 2 用法错误"
)]
struct Args {
    /// 数据文件或目录（自动识别，等价 GUI"打开文件/打开文件夹"）。省略时需要 --list-formats、--config-dir，或只校验 --config
    #[arg(required_unless_present_any = ["list_formats", "config_dir", "config"])]
    path: Option<String>,

    /// 只用这一份已安装的配置（按配置名，见 --list-formats）
    #[arg(long, conflicts_with = "config")]
    format: Option<String>,

    /// 只用这一份配置文件解析（适配新格式时实测用）；不带数据路径时只校验这份配置
    #[arg(long)]
    config: Option<String>,

    /// 在 stderr 报告读不出来时每份配置各停在哪一步，读出来时是哪份配置读的
    #[arg(long)]
    debug: bool,

    /// 列出内置配置目录、配置目录、可用的配置、有错的配置
    #[arg(long)]
    list_formats: bool,

    /// 只打印用户配置目录
    #[arg(long)]
    config_dir: bool,

    /// 指定电压：摘要中附加各器件在 V 处匹配的光谱段；--csv spectra 用其匹配索引
    #[arg(long)]
    voltage: Option<f64>,

    /// 器件过滤（Device 级粒度），如 "1A" 或 "S1A@chip"
    #[arg(long)]
    site: Option<String>,

    /// 输出全量数据（含原始数组与光谱矩阵，体积大；默认仅摘要）
    #[arg(long)]
    full: bool,

    /// 以 GUI 导出口径输出 TSV（Origin/Excel 可直接粘贴）: performance | spectra
    #[arg(long)]
    csv: Option<String>,

    /// JSON 缩进美化（默认紧凑单行）
    #[arg(long)]
    pretty: bool,
}

/// site 过滤：不匹配的器件槽位置 None（与 GUI 玻片槽位对齐）
fn filter_site(chip: &mut Chip, site: &str) {
    for device in chip.devices.iter_mut() {
        if let Some(d) = device {
            if !ledata_core::matches_site(&d.name, site) {
                *device = None;
            }
        }
    }
}

fn chip_to_value(chip: &Chip, full: bool, voltage: Option<f64>) -> Value {
    if full {
        serde_json::to_value(chip).expect("Chip 序列化")
    } else {
        serde_json::to_value(chip.summary(voltage)).expect("ChipSummary 序列化")
    }
}

fn usage(message: &str) -> ExitCode {
    eprintln!("{message}");
    ExitCode::from(2)
}

/// --debug：一个读不出结果的文件，每份配置各停在哪一步
fn debug_failure(stem: &str, error: &ParseError) {
    match error {
        ParseError::NotApplicable(attempts) => debug_attempts(stem, attempts),
        // 致命的状态：报错文案里已经带着原因
        ParseError::Data(stop) => eprintln!("[debug] {stem}：数据本身有问题，停在「{}」：{}", stop.stage().label(), stop),
    }
}

fn debug_attempts(stem: &str, attempts: &[Attempt]) {
    if attempts.is_empty() {
        eprintln!("[debug] {stem}：文件名不在任何配置的候选里");
    }
    for attempt in attempts {
        eprintln!("[debug] {stem}：{attempt}");
    }
}

/// 按终端显示宽度补空格到 `width` 列（中文等全角字符占 2 列）
fn pad(text: &str, width: usize) -> String {
    let shown: usize = text
        .chars()
        .map(|c| if matches!(c as u32, 0x1100..=0x2E7F | 0x3000..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFF60) { 2 } else { 1 })
        .sum();
    let mut padded = text.to_string();
    for _ in shown..width {
        padded.push(' ');
    }
    padded
}

fn list_formats() -> ExitCode {
    let set = ledata_core::load();
    // 内置配置目录找不到是个安装问题：内置的格式都读不了，要让人看得见
    let mut broken = false;
    match ledata_core::builtin_dir() {
        Some(dir) => println!("内置配置目录：{}（只读，随安装包更新）", dir.display()),
        None => {
            println!("内置配置目录：没有找到（内置的格式不可用；请重新安装 LEData，或用环境变量 LEDATA_BUILTIN_DIR 指定）");
            broken = true;
        }
    }
    match ledata_core::config_dir() {
        Some(dir) if dir.is_dir() => println!("配置目录：{}", dir.display()),
        Some(dir) => println!("配置目录：{}（还不存在；把配置 .json 文件放进去就生效，不用重启 App）", dir.display()),
        None => println!("配置目录：未设置（只有内置配置）"),
    }
    if let Some(dir) = ledata_core::config_backup_dir() {
        println!("配置备份目录：{}", dir.display());
    }
    println!("可用配置（按尝试顺序，priority 大的在前）：");
    for info in set.info() {
        let origin = if info.builtin {
            "内置".to_string()
        } else {
            info.file.file_name().map_or_else(|| info.file.display().to_string(), |name| name.to_string_lossy().into_owned())
        };
        println!("  {} priority {} {} {}", pad(&info.name, 18), pad(&info.priority.to_string(), 3), pad(&origin, 10), info.extensions.join(" "));
    }
    if set.problems.is_empty() && !broken {
        ExitCode::SUCCESS
    } else {
        if !set.problems.is_empty() {
            println!("有错的配置（已忽略）：");
            for notice in &set.problems {
                println!("  {}", notice.text(""));
            }
        }
        ExitCode::from(1)
    }
}

fn main() -> ExitCode {
    let args = Args::parse();

    // 内置配置在安装目录的 builtin-configs\ 下，CLI 在安装目录的 cli\ 子目录里
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().and_then(Path::parent).map(|install| install.join("builtin-configs"))) {
        ledata_core::set_builtin_dir(dir);
    }

    if args.config_dir {
        return match ledata_core::config_dir() {
            Some(dir) => {
                println!("{}", dir.display());
                ExitCode::SUCCESS
            }
            None => usage("取不到配置目录：APPDATA 没有设置，可以用环境变量 LEDATA_CONFIG_DIR 指定"),
        };
    }
    if args.list_formats {
        return list_formats();
    }

    // 这次用哪些配置
    let configs: Vec<FormatConfig> = match (&args.config, args.format.as_deref()) {
        // 还没装进配置目录的配置文件：实测，或者只校验
        (Some(file), _) => {
            if !Path::new(file).exists() {
                return usage(&format!("配置文件不存在: {file}"));
            }
            let config = match ledata_core::read_config(Path::new(file)) {
                Ok(config) => config,
                Err(reason) => return usage(&format!("配置文件 {file} 不合法：{reason}")),
            };
            if args.path.is_none() {
                println!("配置 \"{}\" 校验通过（能打开的文件：{}）", config.name, config.files.include.join(" / "));
                return ExitCode::SUCCESS;
            }
            vec![config]
        }
        (None, Some(name)) => {
            let set = ledata_core::load();
            match set.configs.iter().find(|config| config.name == name) {
                Some(config) => vec![config.clone()],
                None => {
                    let known: Vec<String> = set.info().iter().map(|info| info.name.clone()).collect();
                    return usage(&format!("没有名为 \"{name}\" 的配置，可用的是：{}", known.join("、")));
                }
            }
        }
        // 默认：全部可用的配置。配置目录里有出错的配置就提示一声，不影响其余配置
        (None, None) => {
            let set = ledata_core::load();
            for notice in &set.problems {
                eprintln!("{}", notice.text(""));
            }
            set.configs
        }
    };

    let Some(input) = args.path.as_deref() else {
        return usage("请指定数据文件或目录");
    };
    let path = Path::new(input);

    if !path.exists() {
        return usage(&format!("路径不存在: {input}"));
    }

    // 解析（目录 → DirOutcome；文件 → 单 chip 包装）
    let mut chips: Vec<Chip> = Vec::new();
    // 与 chips 一一对应：各片子实际用的配置名
    let mut formats: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    if path.is_dir() {
        match ledata_core::parse_dir_with(path, &configs) {
            Ok(outcome) => {
                if args.debug {
                    for (chip, matched) in outcome.chips.iter().zip(&outcome.matched) {
                        // 片名与文件名主干不同时、或片子由同一个目录的几个文件合成时，括号里说明，Agent 才对得上是哪个文件
                        let chip_note = match (chip.name == matched.stem, matched.merged > 1) {
                            (true, false) => String::new(),
                            (false, false) => format!("（芯片 {}）", chip.name),
                            (false, true) => format!("（芯片 {}，由 {} 个文件合成）", chip.name, matched.merged),
                            (true, true) => format!("（由 {} 个文件合成）", matched.merged),
                        };
                        eprintln!("[debug] {} 由 {} 读出{chip_note}", matched.stem, matched.config);
                        for attempt in &matched.attempts {
                            eprintln!("[debug] \t{attempt}");
                        }
                    }
                    for failure in &outcome.failures {
                        debug_failure(&failure.stem, &failure.error);
                    }
                }
                chips = outcome.chips;
                formats = outcome.matched.iter().map(|matched| matched.config.clone()).collect();
                warnings = outcome.warnings;
                errors = outcome.errors;
            }
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::from(1);
            }
        }
    } else {
        match ledata_core::parse_file_with(path, &configs) {
            Ok(outcome) => {
                if args.debug {
                    let stem = ledata_core::engine::stem_of(input);
                    eprintln!("[debug] {stem} 由 {} 读出", outcome.matched.config);
                    for attempt in &outcome.matched.attempts {
                        eprintln!("[debug] \t{attempt}");
                    }
                }
                chips.push(outcome.chip);
                formats.push(outcome.matched.config.clone());
                warnings.extend(outcome.warning);
            }
            Err(error) => {
                if args.debug {
                    if let CoreError::UnsupportedFormat { attempts, .. } = &error {
                        debug_attempts(&ledata_core::engine::stem_of(input), attempts);
                    }
                }
                eprintln!("{error}");
                return ExitCode::from(1);
            }
        }
    }

    // site 过滤（先于 CSV/摘要，保证各输出模式一致）
    if let Some(site) = &args.site {
        for chip in chips.iter_mut() {
            filter_site(chip, site);
        }
    }

    // TSV 导出（GUI 同口径）
    if let Some(csv) = &args.csv {
        match csv.as_str() {
            "performance" => {
                let devices: Vec<ledata_core::DeviceData> =
                    chips.iter().flat_map(|c| c.devices.iter().flatten()).cloned().collect();
                print!("{}", ledata_core::performance_csv(&devices));
            }
            "spectra" => {
                let Some(voltage) = args.voltage else {
                    return usage("--csv spectra 需要 --voltage 指定匹配电压");
                };
                for (i, chip) in chips.iter().enumerate() {
                    let devices: Vec<ledata_core::DeviceData> =
                        chip.devices.iter().flatten().cloned().collect();
                    if devices.is_empty() {
                        continue;
                    }
                    // 该 chip 的光谱电压索引取首个有数据器件的匹配
                    let u_index = ledata_core::nearest_voltage_index(&devices[0].u, voltage);
                    if i > 0 {
                        println!();
                    }
                    print!("{}", ledata_core::spectra_csv(&devices, u_index));
                }
            }
            other => {
                return usage(&format!("未知的 --csv 取值: {other}（可选 performance | spectra）"));
            }
        }
        let _ = std::io::stdout().flush();
        return ExitCode::SUCCESS;
    }

    // JSON 输出（默认摘要 / --full 全量）
    let chips_json: Vec<Value> = chips.iter().map(|c| chip_to_value(c, args.full, args.voltage)).collect();
    let payload = json!({
        "voltage": args.voltage,
        "site": args.site,
        "warnings": warnings,
        "errors": errors,
        "formats": formats,
        "chips": chips_json,
    });
    let text = if args.pretty {
        serde_json::to_string_pretty(&payload).expect("序列化")
    } else {
        serde_json::to_string(&payload).expect("序列化")
    };
    println!("{text}");
    ExitCode::SUCCESS
}
