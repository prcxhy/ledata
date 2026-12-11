//! 配置清单：内置配置加上配置目录里的用户配置。
//! 配置目录每次解析都重新读（就几个小文件），装好配置后不用重启。

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::builtin;
use crate::format::FormatConfig;
use crate::status::Notice;

/// 可用的配置与加载时出的问题
#[derive(Debug)]
pub struct FormatSet {
    /// 内置的在前、用户配置按文件名升序在后；实际的尝试顺序还看 `priority`（大的在前，相同时保持这个次序）
    pub configs: Vec<FormatConfig>,
    /// 与 configs 一一对应：用户配置所在的文件，内置配置为 None
    pub files: Vec<Option<PathBuf>>,
    /// 有错、已被跳过的配置
    pub problems: Vec<Notice>,
}

/// 一份可用配置的概况，给宿主列清单用
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FormatInfo {
    pub name: String,
    pub priority: i32,
    /// 这份配置能打开的文件扩展名
    pub extensions: Vec<String>,
    /// 用户配置所在的文件；内置配置为 None
    pub file: Option<PathBuf>,
}

/// 用户配置目录：环境变量 `LEDATA_CONFIG_DIR`，否则 `%APPDATA%\com.ledata.app\configs`。
/// 都取不到时为 None，即只有内置配置
pub fn config_dir() -> Option<PathBuf> {
    match std::env::var_os("LEDATA_CONFIG_DIR") {
        Some(dir) if !dir.is_empty() => Some(PathBuf::from(dir)),
        _ => std::env::var_os("APPDATA").map(|base| Path::new(&base).join("com.ledata.app").join("configs")),
    }
}

/// 当前可用的配置：内置配置 + 配置目录下的 `*.json`
pub fn load() -> FormatSet {
    load_from(config_dir().as_deref())
}

/// 内置配置 + `dir` 下的 `*.json`（不递归）。目录不存在、读不了，或 `dir` 为 None 时只有内置配置。
/// 有错的配置（读不出、校验不过、名字为空或重名）跳过并记一条提示，不影响其余配置
pub fn load_from(dir: Option<&Path>) -> FormatSet {
    let mut set = FormatSet { configs: builtin::configs().to_vec(), files: vec![None; builtin::configs().len()], problems: Vec::new() };
    let Some(files) = list_configs(dir) else { return set };
    let builtins = set.configs.len();
    let mut names: Vec<String> = set.configs.iter().map(|config| config.name.clone()).collect();
    for file in files {
        let loaded = read_config(&file).and_then(|config| {
            if config.name.trim().is_empty() {
                return Err("name：配置名不能为空".into());
            }
            match names.iter().position(|name| *name == config.name) {
                Some(index) if index < builtins => Err(format!("配置名 \"{}\" 与内置配置重名", config.name)),
                Some(_) => Err(format!("配置名 \"{}\" 与另一份用户配置重名", config.name)),
                None => Ok(config),
            }
        });
        match loaded {
            Ok(config) => {
                names.push(config.name.clone());
                set.configs.push(config);
                set.files.push(Some(file.clone()));
            }
            Err(reason) => set.problems.push(Notice::ConfigInvalid { file: file_name(&file), reason }),
        }
    }
    set
}

impl FormatSet {
    /// 各配置的概况，按实际的尝试顺序：`priority` 大的在前，相同时保持加载次序（与引擎一致）
    pub fn info(&self) -> Vec<FormatInfo> {
        let mut order: Vec<usize> = (0..self.configs.len()).collect();
        order.sort_by_key(|&index| std::cmp::Reverse(self.configs[index].priority));
        order
            .into_iter()
            .map(|index| FormatInfo {
                name: self.configs[index].name.clone(),
                priority: self.configs[index].priority,
                extensions: self.configs[index].files.extensions().map(str::to_string).collect(),
                file: self.files[index].clone(),
            })
            .collect()
    }
}

/// 读一份配置文件并校验：去掉 BOM，按配置结构解析
pub fn read_config(path: &Path) -> Result<FormatConfig, String> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::InvalidData { "文件不是 UTF-8 编码".to_string() } else { format!("读取失败：{error}") }
    })?;
    FormatConfig::parse(text.trim_start_matches('\u{feff}'))
}

/// 这些配置能打开的文件扩展名（按次序去重）。宿主用它生成打开对话框里的文件类型
pub fn extensions_of(configs: &[FormatConfig]) -> Vec<String> {
    let mut extensions: Vec<String> = Vec::new();
    for extension in configs.iter().flat_map(|config| config.files.extensions()) {
        if !extensions.iter().any(|known| known.eq_ignore_ascii_case(extension)) {
            extensions.push(extension.to_string());
        }
    }
    extensions
}

/// 当前可用的配置（含用户配置）能打开的扩展名
pub fn supported_extensions() -> Vec<String> {
    extensions_of(&load().configs)
}

/// 目录下的 `*.json`，按文件名升序
fn list_configs(dir: Option<&Path>) -> Option<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir?).ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")))
        .collect();
    files.sort();
    Some(files)
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}
