//! 解析入口：发现数据文件，交给配置化引擎。
//! 对外行为与文案不变：单文件解析、目录批量解析、三类错误文案。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rayon::iter::{IntoParallelRefIterator, ParallelIterator};

use crate::catalog;
use crate::engine::{self, Attempt, DirEntry, FileContext, Parsed, ParseError};
use crate::error::CoreError;
use crate::format::FormatConfig;
use crate::model::Chip;

/// 目录批量解析结果；warnings / errors 与 GUI 弹窗、事件的文案逐字一致，
/// matched / failures 是同一批结果的结构化形式，给诊断用
#[derive(Debug)]
pub struct DirOutcome {
    pub chips: Vec<Chip>,
    /// 与 chips 一一对应：各片子用的配置，以及轮到它之前别的配置各停在哪一步
    pub matched: Vec<Matched>,
    pub warnings: Vec<String>,
    /// 与 failures 一一对应的文案
    pub errors: Vec<String>,
    /// 读不出结果的文件：文件名主干与失败原因（每份配置各停在哪一步）
    pub failures: Vec<Failure>,
}

/// 一个读出结果的文件用了哪份配置。`stem` 是文件名主干：片名可能与它不同（取自文件名的一段、目录名），
/// 或者一个片子由多个文件合成
#[derive(Debug)]
pub struct Matched {
    pub stem: String,
    pub config: String,
    pub attempts: Vec<Attempt>,
}

/// 一个读不出结果的文件
#[derive(Debug)]
pub struct Failure {
    pub stem: String,
    pub error: ParseError,
}

/// 单文件解析的结果
#[derive(Debug)]
pub struct FileOutcome {
    pub chip: Chip,
    /// 提示连成的一句话，没有提示时为 None
    pub warning: Option<String>,
    /// 用的配置，以及轮到它之前别的配置各停在哪一步
    pub matched: Matched,
}

/// 对应 GUI `open_one_file`：单文件解析，用当前可用的全部配置（内置 + 配置目录）
pub fn parse_file(path: &Path) -> Result<(Chip, Option<String>), CoreError> {
    parse_file_with(path, &catalog::load().configs).map(|outcome| (outcome.chip, outcome.warning))
}

/// 用给定的配置解析单个文件
pub fn parse_file_with(path: &Path, configs: &[FormatConfig]) -> Result<FileOutcome, CoreError> {
    let file_name = file_name_of(path);
    let dir = list_dir(parent_of(path)).unwrap_or_default();
    let ctx = FileContext { path, stem: engine::stem_of(&file_name), file_name, dir: &dir };
    engine::parse(&ctx, configs)
        .map(|parsed| FileOutcome {
            chip: parsed.chip,
            warning: parsed.warning,
            matched: Matched { stem: ctx.stem.clone(), config: parsed.config, attempts: parsed.attempts },
        })
        .map_err(|error| CoreError::from_parse(&ctx.stem, error))
}

/// 对应 GUI `open_path`：目录批量解析，用当前可用的全部配置（事件 emit 由宿主 GUI 层完成）
pub fn parse_dir(path: &Path) -> Result<DirOutcome, CoreError> {
    parse_dir_with(path, &catalog::load().configs)
}

/// 用给定的配置做目录批量解析：文件名落在某份配置 `files.include` 里的都是候选
pub fn parse_dir_with(path: &Path, configs: &[FormatConfig]) -> Result<DirOutcome, CoreError> {
    let entries = list_dir(path).ok_or(CoreError::EmptyDir)?;
    let candidates: Vec<&DirEntry> = entries.iter().filter(|entry| configs.iter().any(|c| c.files.matches(&entry.file_name))).collect();
    if candidates.is_empty() {
        return Err(CoreError::EmptyDir);
    }

    let results: Vec<Result<Parsed, ParseError>> = candidates
        .par_iter()
        .map(|entry| {
            let ctx = FileContext { path: &entry.path, stem: engine::stem_of(&entry.file_name), file_name: entry.file_name.clone(), dir: &entries };
            engine::parse(&ctx, configs)
        })
        .collect();

    // 被某个芯片当作光谱读过的文件是附属文件：不再当主数据文件，它的解析结果与报错都不要
    let consumed: HashSet<PathBuf> = results.iter().flatten().flat_map(|parsed| parsed.spectra_files.iter().cloned()).collect();

    let mut outcome = DirOutcome { chips: Vec::new(), matched: Vec::new(), warnings: Vec::new(), errors: Vec::new(), failures: Vec::new() };
    for (entry, result) in candidates.iter().zip(results) {
        if consumed.contains(&entry.path) {
            continue;
        }
        let stem = engine::stem_of(&entry.file_name);
        match result {
            Ok(Parsed { chip, warning: Some(warning), config, attempts, .. }) => {
                outcome.chips.push(chip);
                outcome.matched.push(Matched { stem: stem.clone(), config, attempts });
                outcome.warnings.push(warning);
            }
            Ok(Parsed { chip, config, attempts, .. }) => {
                outcome.chips.push(chip);
                outcome.matched.push(Matched { stem: stem.clone(), config, attempts });
            }
            // 报错文案由引擎给：一般是"表格的格式不受支持"，数据本身有问题时括号里说明原因
            Err(error) => {
                outcome.errors.push(error.message(&stem));
                outcome.failures.push(Failure { stem, error });
            }
        }
    }
    if outcome.chips.is_empty() {
        return Err(CoreError::NoSupportedData);
    }
    Ok(outcome)
}

/// 目录条目按系统迭代顺序返回，不排序（与旧实现一致）
fn list_dir(dir: &Path) -> Option<Vec<DirEntry>> {
    Some(std::fs::read_dir(dir).ok()?.filter_map(|entry| {
        let entry = entry.ok()?;
        let file_name = entry.file_name().into_string().ok()?;
        Some(DirEntry { path: entry.path(), file_name })
    }).collect())
}

fn file_name_of(path: &Path) -> String {
    path.file_name().and_then(|n| n.to_str()).map(str::to_string).unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// 光谱文件在数据文件所在的目录里找；路径没带目录时就是当前目录
fn parent_of(path: &Path) -> &Path {
    path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::Stop;

    // parse_file 对格式不支持文件的错误文案与原 GUI 逐字一致
    #[test]
    fn unsupported_format_message() {
        let e = CoreError::UnsupportedFormat { file: "bad".into(), attempts: Vec::new() };
        assert_eq!(e.to_string(), "bad 表格的格式不受支持");
        // 数据本身有问题：同一句话，括号里说明原因
        let data = CoreError::from_parse("c1", ParseError::Data(Stop::DuplicateSite { site: 2 }));
        assert_eq!(data.to_string(), "c1 表格的格式不受支持（器件编号重复：编号 2 出现了不止一次）");
        assert_eq!(CoreError::from_parse("c1", ParseError::NotApplicable(Vec::new())).to_string(), "c1 表格的格式不受支持");
        assert_eq!(CoreError::EmptyDir.to_string(), "该目录为空");
        assert_eq!(
            CoreError::NoSupportedData.to_string(),
            "该目录下没有找到符合支持格式的数据表格"
        );
    }

    #[test]
    fn path_helpers() {
        assert_eq!(file_name_of(Path::new(r"D:\data\a,b,c.xlsx")), "a,b,c.xlsx");
        assert_eq!(parent_of(Path::new("a.xlsx")), Path::new("."));
        assert_eq!(parent_of(Path::new("dir/a.xlsx")), Path::new("dir"));
        assert_eq!(parent_of(Path::new(r"D:\data\a.xlsx")), Path::new(r"D:\data"));
    }
}
