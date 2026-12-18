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
use crate::status::{self, Notice};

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

/// 一个读出结果的片子用了哪份配置。`stem` 是文件名主干：片名可能与它不同（取自文件名的一段、目录名），
/// 或者一个片子由同一个目录的几个文件合成（这时是那个目录的名字，`merged` 是文件数；通常是 1）
#[derive(Debug)]
pub struct Matched {
    pub stem: String,
    pub config: String,
    pub attempts: Vec<Attempt>,
    pub merged: usize,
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
    let ctx = FileContext { path, stem: engine::stem_of(&file_name), file_name, dir: &dir, depth: 0 };
    engine::parse(&ctx, configs)
        .map(|parsed| FileOutcome {
            chip: parsed.chip,
            warning: parsed.warning,
            matched: Matched { stem: ctx.stem.clone(), config: parsed.config, attempts: parsed.attempts, merged: 1 },
        })
        .map_err(|error| CoreError::from_parse(&ctx.stem, error))
}

/// 对应 GUI `open_path`：目录批量解析，用当前可用的全部配置（事件 emit 由宿主 GUI 层完成）
pub fn parse_dir(path: &Path) -> Result<DirOutcome, CoreError> {
    parse_dir_with(path, &catalog::load().configs)
}

/// 用给定的配置做目录批量解析。文件名落在某份配置 `files.include` 里的都是候选，连子目录一起找的层数由各配置的
/// `files.depth` 决定。片名取自目录名时，同一个目录（或目录名里取出同一段）的数据文件合成一片
pub fn parse_dir_with(path: &Path, configs: &[FormatConfig]) -> Result<DirOutcome, CoreError> {
    let walked = walk(path, configs.iter().map(|config| config.files.depth).max().unwrap_or(0)).ok_or(CoreError::EmptyDir)?;
    let candidates: Vec<&Found> = walked
        .files
        .iter()
    // 比配置要求的深度更深的文件不交给它（内置配置不进子目录）；写了名字规则的配置，文件名主干、目录名对不上的也不算
    .filter(|found| configs.iter().any(|config| engine::accepts(config, &found.entry.path, &found.entry.file_name, found.depth)))
        .collect();
    if candidates.is_empty() {
        return Err(CoreError::EmptyDir);
    }

    let mut results: Vec<Option<Result<Parsed, ParseError>>> = candidates
        .par_iter()
        .map(|found| {
            // 光谱在数据文件自己那个目录里找
            let ctx = FileContext {
                path: &found.entry.path,
                stem: engine::stem_of(&found.entry.file_name),
                file_name: found.entry.file_name.clone(),
                dir: &walked.dirs[found.dir],
                depth: found.depth,
            };
            Some(engine::parse(&ctx, configs))
        })
        .collect();

    // 被某个芯片当作光谱读过的文件是附属文件：不再当主数据文件，它的解析结果与报错都不要
    let consumed: HashSet<PathBuf> = results.iter().flatten().flatten().flat_map(|parsed| parsed.spectra_files.iter().cloned()).collect();

    // 片名取自目录名的结果按（配置、目录、片名）归组，保留首次出现的次序
    let mut groups: Vec<((String, PathBuf, String), Vec<usize>)> = Vec::new();
    for (index, result) in results.iter().enumerate() {
        if let Some(Ok(parsed)) = result {
            if let Some(group) = &parsed.group {
                let key = (parsed.config.clone(), group.dir.clone(), group.name.clone());
                match groups.iter_mut().find(|(known, _)| *known == key) {
                    Some((_, members)) => members.push(index),
                    None => groups.push((key, vec![index])),
                }
            }
        }
    }

    /// 记一个读出结果的片子；同名的片子数着，最后提示
    fn record(outcome: &mut DirOutcome, named: &mut Vec<(String, usize)>, chip: Chip, warning: Option<String>, matched: Matched) {
        match named.iter_mut().find(|(name, _)| *name == chip.name) {
            Some((_, count)) => *count += 1,
            None => named.push((chip.name.clone(), 1)),
        }
        outcome.chips.push(chip);
        outcome.matched.push(matched);
        if let Some(warning) = warning {
            outcome.warnings.push(warning);
        }
    }

    let mut outcome = DirOutcome { chips: Vec::new(), matched: Vec::new(), warnings: Vec::new(), errors: Vec::new(), failures: Vec::new() };
    let mut named: Vec<(String, usize)> = Vec::new();
    for (index, found) in candidates.iter().enumerate() {
        if consumed.contains(&found.entry.path) {
            results[index].take();
            continue;
        }
        let Some(result) = results[index].take() else { continue };
        let stem = engine::stem_of(&found.entry.file_name);
        match result {
            Ok(parsed) if parsed.group.is_none() => {
                record(&mut outcome, &mut named, parsed.chip, parsed.warning, Matched { stem, config: parsed.config, attempts: parsed.attempts, merged: 1 });
            }
            Ok(parsed) => {
                let group = parsed.group.as_ref().unwrap();
                let (dir, name, config) = (group.dir.clone(), group.name.clone(), parsed.config.clone());
                let members = groups
                    .iter()
                    .find(|((known, directory, title), _)| *known == config && *directory == dir && *title == name)
                    .map(|(_, members)| members.as_slice())
                    .unwrap_or(&[]);
                // 只在这个片子的第一个文件处输出；其余成员的器件到这里来合
                if members[0] != index {
                    results[index] = Some(Ok(parsed));
                    continue;
                }
                let mut parts = vec![parsed];
                for other in &members[1..] {
                    parts.push(results[*other].take().and_then(|result| result.ok()).expect("同组的成员读出过"));
                }
                if parts.len() == 1 {
                    let Parsed { chip, warning, attempts, .. } = parts.pop().unwrap();
                    record(&mut outcome, &mut named, chip, warning, Matched { stem, config, attempts, merged: 1 });
                    continue;
                }
                // 这几个文件合起来才是"这个片子"：文案里的名字用目录名
                let stem = dir_stem(&dir);
                match merge(parts) {
                    Ok((chip, warning, attempts)) => record(&mut outcome, &mut named, chip, warning, Matched { stem, config, attempts, merged: members.len() }),
                    Err(error) => {
                        outcome.errors.push(error.message(&name));
                        outcome.failures.push(Failure { stem: name, error });
                    }
                }
            }
            // 报错文案由引擎给：一般是"表格的格式不受支持"，数据本身有问题时括号里说明原因
            Err(error) => {
                outcome.errors.push(error.message(&stem));
                outcome.failures.push(Failure { stem, error });
            }
        }
    }
    // 不同的片子叫同一个名字：提示一声（片名取自文件名的片子不合并）
    for (name, count) in named.into_iter().filter(|(_, count)| *count > 1) {
        outcome.warnings.push(Notice::ChipNameDuplicate { name, count }.text(""));
    }
    if outcome.chips.is_empty() {
        return Err(CoreError::NoSupportedData);
    }
    Ok(outcome)
}

/// 目录扫描找到的一个文件：在哪个目录（`dirs` 的序号）、离打开的目录几层
struct Found {
    dir: usize,
    entry: DirEntry,
    depth: usize,
}

/// 打开的目录下各层目录的条目（第 0 个是打开的目录），与找到的文件
struct Walked {
    dirs: Vec<Vec<DirEntry>>,
    files: Vec<Found>,
}

/// 从 `root` 起往下找 `depth` 层：root 下的文件深度为 0。
/// 目录条目按系统迭代顺序返回（与旧实现一致），子目录按发现的先后进入；读不出来的子目录跳过
fn walk(root: &Path, depth: usize) -> Option<Walked> {
    let mut dirs = vec![list_dir(root)?];
    let mut files = Vec::new();
    let mut queue = std::collections::VecDeque::from([(0usize, 0usize)]);
    while let Some((index, level)) = queue.pop_front() {
        for entry in dirs[index].clone() {
            if entry.path.is_dir() {
                if level < depth {
                    dirs.push(list_dir(&entry.path).unwrap_or_default());
                    queue.push_back((dirs.len() - 1, level + 1));
                }
            } else {
                files.push(Found { dir: index, entry, depth: level });
            }
        }
    }
    Some(Walked { dirs, files })
}

/// 同一个目录下几个文件的器件合成一片：按文件路径排序后拼到一起，再入座。
/// 提示是各文件的提示加上入座时的提示（去重）；文案里的名字用片名
fn merge(mut parts: Vec<Parsed>) -> Result<(Chip, Option<String>, Vec<Attempt>), ParseError> {
    parts.sort_by(|a, b| a.group.as_ref().map(|group| &group.path).cmp(&b.group.as_ref().map(|group| &group.path)));
    let first = parts.first().and_then(|part| part.group.as_ref()).expect("合成的成员都带着目录");
    let mut drafts = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for part in &parts {
        let group = part.group.as_ref().expect("合成的成员都带着目录");
        drafts.extend(group.drafts.iter().cloned());
        // 只要入座之前的提示：各文件自己入座时的提示对合成的片子不成立
        if let Some(warning) = &group.warning {
            if !warnings.contains(warning) {
                warnings.push(warning.clone());
            }
        }
    }
    let mut notices = Vec::new();
    let devices = engine::place(&first.slots, first.empty_filter, &first.name, true, drafts, &mut notices).map_err(ParseError::Data)?;
    if let Some(text) = status::render(&notices, &first.name) {
        if !warnings.contains(&text) {
            warnings.push(text);
        }
    }
    Ok((Chip { name: first.name.clone(), devices }, (!warnings.is_empty()).then(|| warnings.join("；")), parts[0].attempts.clone()))
}

/// 合成的片子在 `--debug` 里当"文件名"用的：它那个目录的名字
fn dir_stem(dir: &Path) -> String {
    dir.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| dir.display().to_string())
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
