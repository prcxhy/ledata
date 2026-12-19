//! 配置驱动的解析引擎。一份配置描述一种表格格式。解析停在哪一步、为什么，用 `Stop` 说清楚；
//! 由入口层决定尝试下一份配置还是报"格式不受支持"。读取层之上的步骤只认 Grid。

use std::borrow::Cow;
use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::format::*;
use crate::grid::Grid;
use crate::model::{Chip, DeviceData};
use crate::names;
use crate::ops;
use crate::reader;
use crate::status::{self, Notice, Stop};

/// 目录里的一个条目
#[derive(Debug, Clone)]
pub struct DirEntry {
    pub file_name: String,
    pub path: PathBuf,
}

/// 待解析的数据文件及其所在目录
pub struct FileContext<'a> {
    pub path: &'a Path,
    pub file_name: String,
    /// 文件名主干（不含目录与扩展名）
    pub stem: String,
    /// 所在目录的全部条目，光谱文件在这里定位
    pub dir: &'a [DirEntry],
    /// 目录解析时，数据文件在打开的目录下的深度（0 = 就在打开的目录里）。
    /// 只交给 `files.depth` 不小于它的配置
    pub depth: usize,
}

/// 引擎内部"这份配置不适用"的信号：停在哪一步、为什么
pub type NotApplicable = Stop;

/// 一份配置在一个文件上停住的地方
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub config: String,
    pub stop: Stop,
}

impl fmt::Display for Attempt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}：停在「{}」：{}", self.config, self.stop.stage().label(), self.stop)
    }
}

/// 解析失败的原因。绝大多数情况是"这份配置不适用"，换下一份配置再试；
/// 个别情况配置对得上、数据本身有问题（例如器件编号重复），带一句说给用户听的原因
#[derive(Debug)]
pub enum ParseError {
    /// 试过的每一份配置各停在哪一步（至少一条）
    NotApplicable(Vec<Attempt>),
    /// 配置对得上、数据本身有问题
    Data(Stop),
}

impl ParseError {
    /// 入口层的报错文案。`stem` 是文件名主干
    pub fn message(&self, stem: &str) -> String {
        match self {
            ParseError::NotApplicable(_) => format!("{stem} 表格的格式不受支持"),
            ParseError::Data(stop) => format!("{stem} 表格的格式不受支持（{stop}）"),
        }
    }
}

/// 文件名主干（不含目录与扩展名）
pub fn stem_of(file_name: &str) -> String {
    ops::file_stem(file_name)
}

/// 入座前定下来的命名材料。名字在入座之后才渲染：`{tag}`、`{site}` 要用器件最终所在的槽位
#[derive(Debug, Clone)]
pub struct Naming {
    /// 用哪个模板：通常是 device_name.template；paired_grid_name 没有配对的光谱网格时是 fallback
    template: String,
    /// 去前缀后的来源文字；没有来源文本时为空
    text: String,
    /// 切出器件时的次序标签。单个文件、按顺序入座时 `{tag}` 用它（与旧实现一致）
    order_tag: String,
    /// 名字规则取到的命名组与内容：文件名主干的在前，目录名的在后
    groups: Vec<(String, String)>,
}

/// 器件名：`{text}`、`{chip}` 入座前就定了；`{tag}`、`{site}` 看入座之后的槽位。
/// `{tag}` 的口径：按编号入座、或多个文件合成一片时，是器件最终所在槽位的标签；
/// 单个文件、按顺序入座时，是切出器件时的次序标签
fn render_name(naming: &Naming, chip: &str, tag: &str, slot: usize) -> String {
    ops::render_template(&naming.template, |placeholder| match placeholder {
        "text" => Some(naming.text.clone()),
        "tag" => Some(tag.to_string()),
        "chip" => Some(chip.to_string()),
        "site" => Some((slot + 1).to_string()),
        other => naming.groups.iter().find(|(group, _)| group == other).map(|(_, text)| text.clone()),
    })
}

/// 入座前的器件：性能数据已读入，可能带槽位号；名字等入座之后再定
#[derive(Debug, Clone)]
pub struct DraftDevice {
    pub device: DeviceData,
    pub site: Option<usize>,
    pub naming: Naming,
}

/// 片子以目录为单位时（片名取自目录名，或取自文件名规则）：那个目录，和这次读到的入座前的器件。
/// 目录解析时，落在同一个目录下（或目录名里取出同一段、文件名里取出同一个片名）的数据文件合成一片：器件拼到一起再入座
#[derive(Debug)]
pub struct ChipGroup {
    pub name: String,
    /// 片子对应的目录：片名取自目录名时是那个目录；取自目录名的一段时，是装着这些目录的上一级目录。
    /// 合成一片按它认（同一个目录），不按片名的文字认
    pub dir: PathBuf,
    /// 数据文件自己的路径：合成一片时按它排序
    pub path: PathBuf,
    pub drafts: Vec<DraftDevice>,
    pub slots: DeviceSlots,
    pub empty_filter: EmptyFilter,
    /// 入座之前的提示连成的一句话（例如光谱缺失）；入座的提示等合成之后再给
    pub warning: Option<String>,
}

/// 一次成功的解析
#[derive(Debug)]
pub struct Parsed {
    /// 实际适用的配置
    pub config: String,
    /// 轮到这份配置之前，别的配置各停在哪一步
    pub attempts: Vec<Attempt>,
    /// 这一个文件自己成一片时的结果（片名取自目录名时，目录解析可能把它和同目录的文件合成一片）
    pub chip: Chip,
    /// 片名取自目录名时有值
    pub group: Option<ChipGroup>,
    /// `notices` 连成的一句话（按顺序用"；"连接），没有提示时为 None
    pub warning: Option<String>,
    pub notices: Vec<Notice>,
    /// 当作光谱读过的文件。它们是附属文件，目录批量解析时不再当主数据文件
    pub spectra_files: Vec<PathBuf>,
}

/// 依次尝试适用于该文件名的各份配置。
/// 都不成功时返回每份配置各停在哪一步；其中有"数据有问题"的（例如器件编号重复），
/// 原因比"不适用"更有用，作为失败原因带回
pub fn parse(ctx: &FileContext, configs: &[FormatConfig]) -> Result<Parsed, ParseError> {
    // 文件名通配对得上的配置都进来（名字规则不符的也记一条原因：单文件打开时用户看得到它为什么不行）
    let mut applicable: Vec<&FormatConfig> = configs.iter().filter(|config| config.files.matches(&ctx.file_name) && config.files.depth >= ctx.depth).collect();
    applicable.sort_by_key(|config| std::cmp::Reverse(config.priority));
    // 同一种读取器的结果只读一次；读不出的换下一份配置再试（读取器可能不同）
    let mut cache: Vec<(FileReader, Result<Vec<Grid>, String>)> = Vec::new();
    let mut attempts: Vec<Attempt> = Vec::new();
    let mut data_problem: Option<Stop> = None;
    for config in applicable {
        // 名字规则不符的文件在读之前就停下
        if let Some(stop) = name_rule_stop(config, ctx.path, &ctx.file_name) {
            attempts.push(Attempt { config: config.name.clone(), stop });
            continue;
        }
        let read = match cache.iter().position(|(reader, _)| *reader == config.reader) {
            Some(index) => index,
            None => {
                let grids = reader::read_grids(&config.reader, ctx.path).map_err(|error| error.to_string());
                cache.push((config.reader.clone(), grids));
                cache.len() - 1
            }
        };
        let attempt = |stop: Stop| Attempt { config: config.name.clone(), stop };
        match &cache[read].1 {
            Ok(grids) => match run(config, ctx, grids) {
                Ok(mut parsed) => {
                    parsed.attempts = attempts;
                    return Ok(parsed);
                }
                Err(stop) if stop.is_fatal() => data_problem = Some(stop),
                Err(stop) => attempts.push(attempt(stop)),
            },
            // 文件读不出来：用这种读取器的配置都停在读取这一步
            Err(reason) => attempts.push(attempt(Stop::Unreadable(reason.clone()))),
        }
    }
    if let Some(stop) = data_problem {
        return Err(ParseError::Data(stop));
    }
    Err(ParseError::NotApplicable(attempts))
}

/// 目录解析筛候选文件用：这个文件归不归这份配置。文件名通配、`files.name` 规则、深度都要过；
/// 写了 `files.dir_name` 规则的，目录名也要对得上——对不上的文件在读之前就筛掉，不报成"格式不受支持"
pub fn accepts(config: &FormatConfig, path: &Path, file_name: &str, depth: usize) -> bool {
    config.files.accepts(file_name) && config.files.depth >= depth && name_rule_stop(config, path, file_name).is_none()
}

/// 名字规则对这个文件不成立时的停点（`files.name` 对文件名主干，`files.dir_name` 对目录名）；都成立时为 None。
/// 取不到目录名（文件在盘符根目录下）时不在这一步报，留给后面按片名、器件名的需要去报
fn name_rule_stop(config: &FormatConfig, path: &Path, file_name: &str) -> Option<Stop> {
    let stem = stem_of(file_name);
    if let Some(rule) = &config.files.name {
        if names::matches(rule, &stem).is_none() {
            return Some(Stop::NameRuleRejected { dir: false, text: stem });
        }
    }
    let rule = config.files.dir_name.as_ref()?;
    let name = dir_name_of(path, config.dir_rule_up())?;
    names::matches(rule, &name).is_none().then_some(Stop::NameRuleRejected { dir: true, text: name })
}

/// 性能网格里的一个器件数据块
struct Block {
    /// 所在网格在 perf_grids 里的序号
    grid: usize,
    /// 块内的数据行号
    rows: Vec<usize>,
    first_col: usize,
    /// 块的列数（列块布局 = 列块宽度），按表头找字段时只在这一段里找
    width: usize,
}

/// 解析中的一个器件：已读入性能数据，可能带槽位号；名字等入座之后再渲染
struct Draft {
    device: DeviceData,
    site: Option<usize>,
    naming: Naming,
    /// 是否拿到了光谱数据；没有也照常返回（光谱是附加数据）
    has_spectra: bool,
}

/// 用一份配置解析一个文件；不适用时返回停在哪一步
fn run(cfg: &FormatConfig, ctx: &FileContext, grids: &[Grid]) -> Result<Parsed, Stop> {
    // 格式识别与变体判断看第一个性能网格：行数、列宽按原始方向数；表头文字按记录方向摆正后、在最后一个表头行里找
    // （变体不改表头的位置，所以在变体判断之前）
    let head = match &cfg.performance.grid {
        GridSelect::ByIndex { index } => *index,
        GridSelect::All => 0,
    };
    let head = grids.get(head).ok_or(Stop::GridMissing { index: head, total: grids.len() })?;
    // 横向记录（along_columns）的先做逻辑转置，之后的所有步骤都按"记录沿行"处理，只认转置后的网格
    let along_columns = cfg.performance.record_axis == RecordAxis::AlongColumns;
    let first = oriented(head, along_columns);
    let header_row = cfg.performance.header.offset.checked_add(cfg.performance.header.size).filter(|&end| end > 0).map(|end| end - 1);
    let header = header_row.and_then(|row| first.rows.get(row).map(Vec::as_slice));
    cfg.matcher.check(head, header).map_err(Stop::MatchRejected)?;
    let cfg = &cfg.resolve(head, header).map_err(Stop::VariantInvalid)?;
    // 名字规则取到的内容：文件名主干的（细筛已保证对得上）；目录名的按规则要的那一级取
    let file_caps = cfg.files.name.as_deref().and_then(|rule| names::matches(rule, &ctx.stem));
    let dir_caps: Option<names::Captures> = match &cfg.files.dir_name {
        None => None,
        Some(rule) => {
            let up = cfg.dir_rule_up();
            let name = dir_name_of(ctx.path, up).ok_or(Stop::NameDirMissing { up })?;
            Some(names::matches(rule, &name).ok_or(Stop::NameRuleRejected { dir: true, text: name })?)
        }
    };
    let chip_name = chip_name(&cfg.chip_name, ctx, file_caps.as_ref(), dir_caps.as_ref())?;
    let is_vis = cfg.device_kind == DeviceKind::Visible;
    let perf = &cfg.performance;

    // 参与性能解析的网格：默认只有选中的那一个，layout = per_grid 时是全部网格
    let perf_grids: Vec<Cow<'_, Grid>> = match (&perf.grid, perf.layout.kind) {
        (GridSelect::All, _) | (_, LayoutKind::PerGrid) => grids.iter().map(|grid| oriented(grid, along_columns)).collect(),
        (GridSelect::ByIndex { index }, _) => vec![oriented(grids.get(*index).ok_or(Stop::GridMissing { index: *index, total: grids.len() })?, along_columns)],
    };

    // 数据区从表头之后开始；最后一个表头行用来识别"重复的表头行"
    let data_start = perf.header.offset.checked_add(perf.header.size).ok_or(Stop::HeaderBeyondGrid { header: None, height: 0 })?;
    let header_last = (perf.header.size > 0).then_some(data_start - 1);
    let mut blocks = Vec::new();
    for (index, grid) in perf_grids.iter().enumerate() {
        grid.height().checked_sub(data_start).ok_or(Stop::HeaderBeyondGrid { header: Some(data_start), height: grid.height() })?;
        blocks.extend(layout_blocks(grid, index, data_start, header_last, perf)?);
    }
    let (spectra, spectra_files) = Spectra::open(&cfg.spectra, grids, &perf_grids, ctx, &chip_name)?;
    // 与器件按序配对的光谱网格（同文件容器）：器件名可能取自它们；其他容器没有
    let paired_grids: Vec<&Grid> = match (&cfg.spectra.container, cfg.spectra.split_kind()) {
        (Container::SameFileGrids { from_index }, DeviceSplitKind::PerGrid) => grids.iter().skip(*from_index).collect(),
        _ => Vec::new(),
    };
    // 每个器件一张表时各表统一的行数（行 = 波长点时作为波长行数）
    let spc_length = match &spectra {
        Spectra::PerGrid { rows, .. } => *rows,
        _ => 0,
    };

    // 模板里可以用的命名组：文件名主干的在前，目录名的在后
    let rule_groups: Vec<(String, String)> = [file_caps.as_ref(), dir_caps.as_ref()].into_iter().flatten().flat_map(|caps| caps.groups().iter().cloned()).collect();

    // 槽位号 = 编号 - 1。编号的来源：器件名的来源文字（去前缀后的第 n 个字符，或整个文字）、名字规则捕获的 site 组、出现顺序。
    // 编号独立于器件名计算：器件名来源是 constant、或没有配对的光谱网格时，规则与顺序照样给得出编号
    let site_of = |text: Option<&str>, order: usize| -> Result<Option<usize>, NotApplicable> {
        // 编号从 1 起：解析不出来、或为 0，都带着原文报错
        let number = |digits: &str| {
            ops::parse_site_number(digits)
                .ok_or_else(|| Stop::SiteNotNumber { text: digits.to_string() })?
                .checked_sub(1)
                .ok_or(Stop::SiteZero { text: digits.to_string() })
        };
        Ok(match perf.site_number {
            // 器件名没有来源文字时取不到；按编号落位的话，入座时会报错，不让器件悄悄消失
            SiteNumber::RestChar { index } => match text {
                Some(text) => Some(
                    ops::digit_at(text, index)
                        .ok_or(Stop::SiteCharNotDigit { text: text.to_string(), index })?
                        .checked_sub(1)
                        .ok_or(Stop::SiteZero { text: text.to_string() })?,
                ),
                None => None,
            },
            SiteNumber::RestNumber => match text {
                Some(text) => Some(number(text)?),
                None => None,
            },
            // 规则对上了、site 组却没有参与匹配：规则里把这一组写成了可选的
            SiteNumber::FileRule => match file_caps.as_ref().and_then(|caps| caps.get("site")) {
                Some(digits) => Some(number(digits)?),
                None => return Err(Stop::RuleGroupMissing { dir: false, group: "site".into(), text: ctx.stem.clone() }),
            },
            SiteNumber::DirRule => match dir_caps.as_ref().and_then(|caps| caps.get("site")) {
                Some(digits) => Some(number(digits)?),
                None => return Err(Stop::RuleGroupMissing { dir: true, group: "site".into(), text: dir_name_of(ctx.path, cfg.dir_rule_up()).unwrap_or_default() }),
            },
            SiteNumber::Order => Some(order),
            SiteNumber::Unspecified => None,
        })
    };
    let name_spec = &perf.device_name;
    // 名字来源：块首格、器件所在网格的名字、与器件配对的光谱网格名，或不取数据直接套模板。
    // 来源格为空、或不够要去掉的字符数，都算不适用（对照表 D5、D6）；
    // 没有配对的光谱网格则是"这个器件没有光谱"，属正常情况，改用 fallback 模板（按槽位标签命名）
    let named = |index: usize, block: &Block| -> Result<(Naming, Option<usize>), NotApplicable> {
        let order_tag = cfg.device_slots.tags.render(index);
        let raw = match name_spec.source {
            NameSource::BlockFirstCell => Some(
                perf_grids[block.grid]
                    .cell(block.rows[0], block.first_col)
                    .as_text()
                    .ok_or(Stop::NameCellNotText { block: index, row: block.rows[0], column: block.first_col })?,
            ),
            // 器件所在网格的名字（例如 sheet 名）
            NameSource::OwnGridName => Some(perf_grids[block.grid].name.clone().ok_or(Stop::GridUnnamed)?),
            // 数据文件所在（或上 up 级）目录的名字、数据文件自己的名字：之后照常去前缀、取编号
            NameSource::DirName => {
                let up = name_spec.up.unwrap_or(0);
                Some(dir_name_of(ctx.path, up).ok_or(Stop::NameDirMissing { up })?)
            }
            NameSource::FileStem => Some(ctx.stem.clone()),
            NameSource::PairedGridName => match paired_grids.get(index) {
                Some(grid) => Some(grid.name.clone().ok_or(Stop::GridUnnamed)?),
                None => None,
            },
            // 不取数据，直接套模板
            NameSource::Constant => None,
        };
        let Some(raw) = raw else {
            // 没有来源文本：模板用 constant 的 template 或 fallback；编号照 site_number 的来源取（规则、顺序）
            let own = (name_spec.source == NameSource::Constant).then_some(name_spec.template.as_str());
            let template = own.or(name_spec.fallback.as_deref()).ok_or(Stop::FallbackMissing)?;
            let naming = Naming { template: template.to_string(), text: String::new(), order_tag, groups: rule_groups.clone() };
            return Ok((naming, site_of(None, index)?));
        };
        let text = ops::strip_name(&raw, name_spec.strip_prefix.as_deref(), name_spec.strip_chars)
            .ok_or_else(|| name_unusable(&raw, name_spec))?;
        let site = site_of(Some(text), index)?;
        Ok((Naming { template: name_spec.template.clone(), text: text.to_string(), order_tag, groups: rule_groups.clone() }, site))
    };

    // 器件清单只来自性能数据：一个数据块一个器件。光谱是附加数据，有没有都不影响器件的有无
    let mut drafts: Vec<Draft> = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let (naming, site) = named(index, block)?;
        // 入座之前先按次序标签给一个名字占位；入座之后按最终槽位重新渲染
        let mut device = DeviceData::new(&render_name(&naming, &chip_name, &naming.order_tag, index), is_vis, block.rows.len(), spc_length);
        read_performance(&perf_grids, block, perf, header_last, &mut device)?;
        drafts.push(Draft { device, site, naming, has_spectra: false });
    }
    // 一个器件都没有：表格不合该格式
    if drafts.is_empty() {
        let rows = perf_grids.iter().map(|grid| grid.height() - data_start).sum();
        return Err(Stop::NoBlocks { rows });
    }

    let mut notices: Vec<Notice> = Vec::new();
    match &spectra {
        Spectra::None => {}
        // 每个器件一张表：与器件按序配对的光谱网格
        Spectra::PerGrid { tables, rows: spc_length, spec } => {
            for (i, draft) in drafts.iter_mut().enumerate() {
                // 这个器件没有配对的光谱表：光谱留空，性能数据照常返回
                let Some(rows) = tables.get(i).and_then(Option::as_ref) else { continue };
                draft.has_spectra = rows.len() > spec.coordinate.data_start_row;
                let points = draft.device.u.len();
                let cols = own_columns(spec, rows.first().map_or(0, Vec::len), points);
                let (wavelength, values) = match spec.axis {
                    // 行数以首个非空表为准（对照表 D8）：矮的补 0，高的截断
                    Axis::RowsWavelength => extract(spec, rows, spec.coordinate.data_start_row..rows.len(), cols, *spc_length),
                    // 行是电压点，与器件的电压点一一对应
                    Axis::RowsVoltage => extract(spec, rows, spec.coordinate.data_start_row..rows.len(), cols, points),
                };
                store(draft, spec, wavelength, values);
            }
        }
        // 全部器件共一张表：独立文件，或同一张网格里的一个区域
        Spectra::OneTable { table, notice: found, spec } => {
            notices = found.iter().cloned().collect();
            if let Some(rows) = table {
                let points = drafts.first().map_or(0, |d| d.device.u.len());
                if let Some(groups) = table_groups(spec, rows, drafts.len(), points) {
                    for (i, draft) in drafts.iter_mut().enumerate() {
                        let (row_range, cols) = groups.device(spec, i);
                        draft.has_spectra = true;
                        // 输出的行是电压点：行 = 电压点时每个器件 group 行；行 = 波长点时全部波长行转过来
                        let rows_out = match spec.axis {
                            Axis::RowsVoltage => groups.group,
                            Axis::RowsWavelength => row_range.len(),
                        };
                        let (wavelength, values) = extract(spec, rows, row_range, cols, rows_out);
                        store(draft, spec, wavelength, values);
                    }
                } else {
                    // 波长轴缺失、行数或列数对不上、不够窗口：整份光谱按"不匹配"处理（对照表 D3）
                    notices = vec![Notice::SpectraMismatch(spec.mismatch_text().to_string())];
                }
            }
        }
        // 每个电压点一个文件：按电压值对齐到器件的电压点上
        Spectra::PerPoint { tables, notices: found, spec } => {
            notices = found.clone();
            if tables.is_empty() {
                // 一个文件都没读出来：读不出、对不上的提示已经在了；连文件都没找到时按缺失处理
                if !notices.iter().any(|notice| matches!(notice, Notice::SpectraUnreadable(_) | Notice::SpectraMismatch(_))) {
                    notices = vec![Notice::SpectraMissing(spec.missing_text().to_string())];
                }
            } else {
                for draft in drafts.iter_mut() {
                    store_points(draft, tables, spec, &mut notices);
                }
            }
        }
    }

    // 空器件过滤必须在电压截断之前（与旧实现一致）
    let kept = |draft: &Draft| match cfg.empty_filter {
        EmptyFilter::FilterNoValidPoint => draft.device.u.iter().zip(draft.device.luminance.iter()).any(|(u, l)| *u > 0.0 && *l > 0.0),
        EmptyFilter::AbsentByLayout => true,
    };
    // 有保留下来的器件没拿到光谱：提示一声（对照表 D13）。被空器件过滤掉的不算
    if let Spectra::PerGrid { spec, .. } = &spectra {
        if drafts.iter().any(|draft| kept(draft) && !draft.has_spectra) {
            notices = vec![Notice::SpectraMissing(spec.missing_text().to_string())];
        }
    }
    let drafts: Vec<DraftDevice> = drafts.into_iter().map(|draft| DraftDevice { device: draft.device, site: draft.site, naming: draft.naming }).collect();

    // 片名取自目录名：那个目录就是片子。目录解析时同一个目录的文件要合成一片，把入座前的器件清单带出去。
    // 入座的提示留到合成之后再给，所以这里记的是入座之前的提示
    let group = match cfg.chip_name.dir_up() {
        Some(up) => {
            let mut dir = dir_path_of(ctx.path, up).ok_or(Stop::ChipDirMissing { up })?;
            // 目录名切段、或按规则从目录名里取片名时，片子是"装着这些目录的上一级目录"里取出同一个片名的那一组
            // （一个目录一个器件点、目录名里同时有片名和编号的放法）
            if matches!(cfg.chip_name, ChipName::DirNameParts { .. } | ChipName::DirRule { .. }) {
                dir = dir.parent().map(Path::to_path_buf).ok_or(Stop::ChipDirMissing { up: up + 1 })?;
            }
            Some(ChipGroup {
                name: chip_name.clone(),
                dir,
                path: ctx.path.to_path_buf(),
                drafts: drafts.clone(),
                slots: cfg.device_slots.clone(),
                empty_filter: cfg.empty_filter,
                warning: status::render(&notices, &ctx.stem),
            })
        }
        None => None,
    };
    let devices = place(&cfg.device_slots, cfg.empty_filter, &chip_name, false, drafts, &mut notices)?;
    Ok(Parsed {
        config: cfg.name.clone(),
        attempts: Vec::new(),
        chip: Chip { name: chip_name, devices },
        group,
        warning: status::render(&notices, &ctx.stem),
        notices,
        spectra_files,
    })
}

/// 器件入座：先按 empty_filter 去掉空器件，再按槽位映射放进槽位，然后按最终槽位渲染器件名，
/// 最后截断无效电压并汇总。槽位数放不下而有器件被跳过时记一条提示。
/// 一个文件自己成一片、同一个目录的文件合成一片，走的都是这一段；`merged` 说明是不是后者
pub fn place(
    slots: &DeviceSlots,
    empty_filter: EmptyFilter,
    chip: &str,
    merged: bool,
    drafts: Vec<DraftDevice>,
    notices: &mut Vec<Notice>,
) -> Result<Vec<Option<DeviceData>>, Stop> {
    // 空器件过滤必须在电压截断之前（与旧实现一致）
    let has_valid_point =
        |draft: &DraftDevice| draft.device.u.iter().zip(draft.device.luminance.iter()).any(|(u, l)| *u > 0.0 && *l > 0.0);
    let kept: Vec<Option<DraftDevice>> = drafts
        .into_iter()
        .map(|draft| match empty_filter {
            EmptyFilter::FilterNoValidPoint => has_valid_point(&draft).then_some(draft),
            EmptyFilter::AbsentByLayout => Some(draft),
        })
        .collect();
    let sites: Vec<Option<usize>> = kept.iter().map(|draft| draft.as_ref().and_then(|draft| draft.site)).collect();

    // 槽位数：配置给定的数字（片子上就那么多槽位），或性能数据的块数（被滤掉的器件也占着一个空位）。不够数的槽位留空
    let count = match slots.count {
        Count::Number(n) => n,
        Count::DeriveBlocks => kept.len(),
    };
    // 配置的槽位数放不下的器件：跳过，最后提示一声
    let mut overflow = 0usize;
    let seated: Vec<Option<DraftDevice>> = match slots.mapping {
        Mapping::Order => {
            overflow = kept.len().saturating_sub(count);
            let mut seated = kept;
            seated.truncate(count);
            seated.resize(count, None);
            seated
        }
        Mapping::SiteMinus1 => {
            // 器件编号重复不是测试设备会导出的结果，不去猜哪一块是对的：整个文件不读
            let mut seen = vec![false; sites.iter().flatten().map(|site| site + 1).max().unwrap_or(0)];
            for site in sites.iter().flatten() {
                if std::mem::replace(&mut seen[*site], true) {
                    return Err(Stop::DuplicateSite { site: site + 1 });
                }
            }
            // 编号减一就是槽位：编号跳号时中间的槽位为空，编号超出槽位数的器件跳过
            let mut seated = vec![None; count];
            for (index, (site, draft)) in sites.iter().zip(kept).enumerate() {
                match site {
                    Some(site) if *site < count => seated[*site] = draft,
                    Some(_) => overflow += 1,
                    // 按编号落位却没有编号：不让器件悄悄消失
                    None if draft.is_some() => return Err(Stop::SiteMissing { device: index }),
                    None => {}
                }
            }
            seated
        }
    };
    // 器件名在这里才定：`{tag}`、`{site}` 用的是器件最终所在的槽位
    let mut devices: Vec<Option<DeviceData>> = seated
        .into_iter()
        .enumerate()
        .map(|(slot, draft)| {
            draft.map(|draft| {
                // 单个文件、按顺序入座时维持切出器件时的次序标签；其余情况取最终槽位的标签
                let tag = if slots.mapping == Mapping::SiteMinus1 || merged { slots.tags.render(slot) } else { draft.naming.order_tag.clone() };
                let mut device = draft.device;
                device.name = render_name(&draft.naming, chip, &tag, slot);
                device
            })
        })
        .collect();
    for device in devices.iter_mut().flatten() {
        device.remove_invalid_voltage();
        device.calc_summary_data();
    }
    if overflow > 0 {
        notices.push(Notice::SlotsOverflow { count: overflow });
    }
    Ok(devices)
}

/// 横向记录的网格转成"记录沿行"；其余原样借用
fn oriented(grid: &Grid, along_columns: bool) -> Cow<'_, Grid> {
    if along_columns {
        Cow::Owned(grid.transposed())
    } else {
        Cow::Borrowed(grid)
    }
}

/// 一个网格切出的器件数据块。按数据区规则裁过：终止行之后、重复的表头行、首格不是数值的行都不算数据
fn layout_blocks(grid: &Grid, grid_index: usize, data_start: usize, header_last: Option<usize>, perf: &PerformanceSpec) -> Result<Vec<Block>, NotApplicable> {
    let (layout, rules) = (&perf.layout, &perf.data);
    let data_end = data_end(grid, data_start, rules);
    // 与最后一个表头行相同的行不算数据
    let header = header_last.map(|row| row_texts(grid, row));
    // 按表头定位字段时：一行里同时出现四个字段的关键字，就是一行表头。
    // 这样每个器件块各带表头、甚至各块列序不同的表也能认，表头行不会混进数据
    let keywords: Vec<String> = [&perf.fields.u, &perf.fields.j, &perf.fields.luminance, &perf.fields.eqe]
        .into_iter()
        .filter_map(|field| match field {
            FieldLoc::Header(text) => Some(text.trim().to_lowercase()),
            FieldLoc::Index(_) => None,
        })
        .collect();
    let is_header_row = |row: usize| {
        if keywords.len() < 4 {
            return false;
        }
        let texts: Vec<String> = row_texts(grid, row).iter().map(|text| text.trim().to_lowercase()).collect();
        keywords.iter().all(|keyword| texts.iter().any(|text| text.contains(keyword)))
    };
    let is_skipped = |row: usize| {
        is_header_row(row) || (rules.skip_repeated_header && header.as_ref().is_some_and(|texts| texts == &row_texts(grid, row)))
    };
    // 块内首格不是数值的行起不算数据
    let cut = |first_col: usize, mut rows: Vec<usize>| {
        if rules.stop_at_non_numeric_first_cell {
            let cut = rows.iter().position(|&row| grid.cell(row, first_col).as_f64().is_none()).unwrap_or(rows.len());
            rows.truncate(cut);
        }
        rows
    };
    let rows: Vec<usize> = (data_start..data_end).filter(|&row| !is_skipped(row)).collect();
    let block = |rows: Vec<usize>, first_col, width| Block { grid: grid_index, rows, first_col, width };
    let mut blocks = match layout.kind {
        // 整张表的数据区就是一个器件；per_grid 时调用方会对每个网格各调一次，效果相同
        LayoutKind::WholeGrid | LayoutKind::PerGrid => vec![block(cut(0, rows), 0, grid.width())],
        LayoutKind::ColumnBands => {
            let band_width = layout.band_width.filter(|w| *w > 0).ok_or(Stop::LayoutIncomplete)?;
            // 只取完整落在网格内的列块
            (0..grid.width() / band_width).map(|i| block(cut(i * band_width, rows.clone()), i * band_width, band_width)).collect()
        }
        LayoutKind::RowBands => {
            let separator = layout.separator.as_ref().ok_or(Stop::LayoutIncomplete)?;
            let SeparatorKind::BlankLine = separator.kind;
            let trim = separator.trim;
            ops::row_bands(grid, data_start, data_end, |row| is_skipped(row) || ops::blank_first_cell(grid, row, trim))
                .into_iter()
                .map(|(from, to)| block(cut(0, (from..to).filter(|&row| !is_skipped(row)).collect()), 0, grid.width()))
                .collect()
        }
    };
    // 被规则裁空的块不是器件
    blocks.retain(|block| !block.rows.is_empty());
    Ok(blocks)
}

/// 数据区到哪一行为止（不含）：遇到含关键字的行即止，否则到表尾
fn data_end(grid: &Grid, data_start: usize, rules: &DataRules) -> usize {
    if rules.stop_keywords.is_empty() {
        return grid.height();
    }
    let keyword = |text: &str| rules.stop_keywords.iter().any(|k| k.trim().eq_ignore_ascii_case(text.trim()));
    (data_start..grid.height())
        .find(|&row| (0..grid.width()).any(|col| grid.cell(row, col).as_text().is_some_and(|text| keyword(&text))))
        .unwrap_or(grid.height())
}

/// 一行的文本，取不出文本的单元格记空串
fn row_texts(grid: &Grid, row: usize) -> Vec<String> {
    (0..grid.width()).map(|col| grid.cell(row, col).as_text().unwrap_or_default()).collect()
}

/// 表头行里第一列文字含 `keyword` 的列（忽略大小写与首尾空白），只在 `cols` 范围里找
fn header_column(grid: &Grid, row: usize, cols: Range<usize>, keyword: &str) -> Option<usize> {
    let wanted = keyword.trim().to_lowercase();
    let end = cols.end.min(grid.width());
    (cols.start.min(end)..end).find(|&col| grid.cell(row, col).as_text().is_some_and(|text| text.trim().to_lowercase().contains(&wanted)))
}

fn read_performance<'a>(grids: &[Cow<'a, Grid>], block: &Block, perf: &PerformanceSpec, header_last: Option<usize>, device: &mut DeviceData) -> Result<(), NotApplicable> {
    let grid = &grids[block.grid];
    let fields = &perf.fields;
    // 四个字段在网格里的列号
    let column = |field: &FieldLoc| -> Result<usize, NotApplicable> {
        match field {
            FieldLoc::Index(index) => Ok(block.first_col + index),
            // 先看紧挨着块上方的行（每个器件块各带表头的情况），再看全局表头行
            FieldLoc::Header(text) => {
                let above = block.rows.first().and_then(|&row| row.checked_sub(1));
                [above, header_last]
                    .into_iter()
                    .flatten()
                    .find_map(|row| header_column(grid, row, block.first_col..block.first_col + block.width, text))
                    .ok_or_else(|| Stop::FieldHeaderMissing { keyword: text.trim().to_string() })
            }
        }
    };
    let (u, j, luminance, eqe) = (column(&fields.u)?, column(&fields.j)?, column(&fields.luminance)?, column(&fields.eqe)?);
    // 配置声明的字段必须落在网格内（旧实现在这里越界崩溃）
    let last = u.max(j).max(luminance).max(eqe);
    if fields.locator == Locator::ByIndex && last >= grid.width() {
        return Err(Stop::FieldBeyondGrid { column: last, width: grid.width() });
    }
    for (index, &row) in block.rows.iter().enumerate() {
        let value = |col: usize| grid.cell(row, col).as_f64().unwrap_or(0.0);
        // 先做单位换算，再做 transforms 与汇总：后面的步骤都在换算后的数值上进行
        let scale = &perf.unit_scale;
        let (volts, mut current, mut lum, mut eff) = (value(u) * scale.u, value(j) * scale.j, value(luminance) * scale.luminance, value(eqe) * scale.eqe);
        for transform in &perf.transforms {
            match transform {
                Transform::ClampNonneg => {
                    current = current.max(0.0);
                    lum = lum.max(0.0);
                    eff = eff.max(0.0);
                }
                Transform::EqeGatedByLuminance => {
                    // 写成 !(x > 0.0) 而不是 x <= 0.0：与旧实现逐字对应，NaN 也按"亮度不大于 0"处理
                    #[allow(clippy::neg_cmp_op_on_partial_ord)]
                    if !(lum > 0.0) {
                        eff = 0.0;
                    }
                }
            }
        }
        device.u[index] = volts;
        device.j[index] = current;
        device.luminance[index] = lum;
        device.eqe[index] = eff;
    }
    Ok(())
}

/// 片名。`file_caps` / `dir_caps` 是名字规则在这个文件的主干、目录名上取到的内容（写了规则才有）
fn chip_name(spec: &ChipName, ctx: &FileContext, file_caps: Option<&names::Captures>, dir_caps: Option<&names::Captures>) -> Result<String, NotApplicable> {
    match spec {
        ChipName::FileStem => Ok(ctx.stem.clone()),
        ChipName::FilenameParts { separator, index } => ctx
            .stem
            .split(separator.as_str())
            .nth(*index)
            .map(str::to_string)
            .ok_or(Stop::ChipNamePartMissing { separator: separator.clone(), index: *index }),
        ChipName::DirName { up } => dir_name_of(ctx.path, *up).ok_or(Stop::ChipDirMissing { up: *up }),
        ChipName::DirNameParts { separator, index, up } => dir_name_of(ctx.path, *up)
            .ok_or(Stop::ChipDirMissing { up: *up })?
            .split(separator.as_str())
            .nth(*index)
            .map(str::to_string)
            .ok_or(Stop::DirNamePartMissing { separator: separator.clone(), index: *index, up: *up }),
        // 名字规则捕获的 chip 组（配置校验保证规则里有这一组；没取到说明它写成了可选的）
        ChipName::FileRule => Ok(file_caps
            .and_then(|caps| caps.get("chip"))
            .map(str::to_string)
            .ok_or(Stop::RuleGroupMissing { dir: false, group: "chip".into(), text: ctx.stem.clone() })?),
        ChipName::DirRule { up } => Ok(dir_caps
            .and_then(|caps| caps.get("chip"))
            .map(str::to_string)
            .ok_or(Stop::RuleGroupMissing { dir: true, group: "chip".into(), text: dir_name_of(ctx.path, *up).unwrap_or_default() })?),
    }
}

/// 数据文件上 `up` 级目录的路径（0 = 所在目录）。
/// 相对路径没带目录时先取绝对路径——目录就是当前目录
fn dir_path_of(path: &Path, up: usize) -> Option<PathBuf> {
    let absolute = if path.parent().is_some_and(|parent| !parent.as_os_str().is_empty()) { None } else { std::fs::canonicalize(path).ok() };
    let base = absolute.as_deref().unwrap_or(path);
    let mut dir = base.parent()?;
    for _ in 0..up {
        dir = dir.parent()?;
    }
    Some(dir.to_path_buf())
}

/// 数据文件上 `up` 级目录的名字
fn dir_name_of(path: &Path, up: usize) -> Option<String> {
    dir_path_of(path, up)?.file_name().map(|name| name.to_string_lossy().into_owned())
}

/// 器件名的来源文本按配置去前缀 / 去字符，却去不掉（对照表 D5、D6）
fn name_unusable(raw: &str, spec: &DeviceName) -> Stop {
    match (spec.strip_prefix.as_deref(), spec.strip_chars) {
        (Some(prefix), _) => Stop::NamePrefixMissing { text: raw.to_string(), prefix: prefix.to_string() },
        (_, Some(chars)) => Stop::NameTooShort { text: raw.to_string(), chars },
        // 两样都没指定时去前缀这一步不会失败
        _ => Stop::NameTooShort { text: raw.to_string(), chars: raw.chars().count() },
    }
}

// ---------- 光谱 ----------
/// 一张光谱表的数值行
type Table = Vec<Vec<f64>>;

/// 逐点光谱的一个文件：从文件名里取出的电压、波长轴、各波长上的强度
struct PointTable {
    voltage: f64,
    wavelength: Vec<f64>,
    values: Vec<f64>,
}

/// 已定位的光谱来源
enum Spectra<'a> {
    None,
    /// 每个器件一张表（与器件按序配对）。`rows` 是各表统一的数据行数，以首个非空表为准
    PerGrid { tables: Vec<Option<Table>>, rows: usize, spec: &'a SpectraSpec },
    /// 全部器件共一张表：独立文件，或同一张网格里的一个区域。
    /// table 为 None 表示整份光谱不可用，这时 notice 一定有值
    OneTable { table: Option<Table>, notice: Option<Notice>, spec: &'a SpectraSpec },
    /// 每个电压点一个文件：读出来的各张单点表，以及读不出的文件的提示
    PerPoint { tables: Vec<PointTable>, notices: Vec<Notice>, spec: &'a SpectraSpec },
}

impl<'a> Spectra<'a> {
    /// 返回 (光谱来源, 当作光谱读过的文件)。后者只有独立文件的容器才有
    fn open(spec: &'a SpectraSpec, grids: &'a [Grid], perf_grids: &[Cow<'_, Grid>], ctx: &FileContext, chip_name: &str) -> Result<(Self, Vec<PathBuf>), NotApplicable> {
        let data_start_row = spec.coordinate.data_start_row;
        // 各器件各一张表；不按网格分时，第一张表装全部器件
        let split = |tables: Vec<Option<Table>>| {
            let rows = uniform_rows(&tables, data_start_row);
            if spec.split_kind() == DeviceSplitKind::PerGrid {
                Spectra::PerGrid { tables, rows, spec }
            } else {
                Spectra::OneTable { table: tables.into_iter().next().flatten(), notice: None, spec }
            }
        };
        let (spectra, files) = match &spec.container {
            Container::None => (Spectra::None, Vec::new()),
            Container::SameFileGrids { from_index } => (split(grids.iter().skip(*from_index).map(|grid| Some(grid_numbers(grid))).collect()), Vec::new()),
            // 光谱与性能同在一张网格里，占右下角的一个区域
            Container::SameGridRegion { start_row, start_column } => {
                (split(perf_grids.iter().map(|grid| Some(region_numbers(grid, *start_row, *start_column))).collect()), Vec::new())
            }
            Container::ExternalFile { reader } => {
                let Located { tables, notice, file } = open_external(spec, reader, ctx, chip_name)?;
                // 整份光谱不可用（找不到文件、读不出）时提示文案已经定好，按"一张表"带回；
                // 否则分节的文本文件一节一个器件，不分节的整份是一张表
                let spectra = if notice.is_some() || spec.split_kind() != DeviceSplitKind::PerGrid {
                    Spectra::OneTable { table: tables.into_iter().next().flatten(), notice, spec }
                } else {
                    let rows = uniform_rows(&tables, data_start_row);
                    Spectra::PerGrid { tables, rows, spec }
                };
                (spectra, file.into_iter().collect())
            }
            Container::ExternalPerPoint { reader } => open_per_point(spec, reader, ctx, chip_name)?,
        };
        Ok((spectra, files))
    }
}

/// 网格转数值表：取不到数值的单元格记 0
fn grid_numbers(grid: &Grid) -> Vec<Vec<f64>> {
    (0..grid.height()).map(|row| (0..grid.width()).map(|col| grid.cell(row, col).as_f64().unwrap_or(0.0)).collect()).collect()
}

/// 文本网格转数值表。与电子表格不同，这里有两处不算数：
/// 整行为空的行（文件里的空行，网格为了分块把它们留成了空行）、每行结尾的空字段（网格补齐行宽用的，
/// 表头比数据行短时短出来的那一段不是波长点，对照表 D3）。取不到数值的单元格记 0
fn text_table(grid: &Grid) -> Table {
    grid.rows
        .iter()
        .filter(|row| row.iter().any(|cell| !cell.is_empty()))
        .map(|row| {
            let used = row.iter().rposition(|cell| !cell.is_empty()).map_or(0, |last| last + 1);
            row[..used].iter().map(|cell| cell.as_f64().unwrap_or(0.0)).collect()
        })
        .collect()
}

/// 各表统一的数据行数：以首个非空表为准（行数减去数据起始行）；一个都没有则为 0，即光谱缺失
fn uniform_rows(tables: &[Option<Table>], data_start_row: usize) -> usize {
    tables.iter().flatten().find(|table| !table.is_empty()).map_or(0, |table| table.len().saturating_sub(data_start_row))
}

/// 网格里从 (start_row, start_column) 起的右下角区域，转成数值表。
/// 区域末尾整行、整列都为空的不算在内（性能数据通常比光谱区域长）
fn region_numbers(grid: &Grid, start_row: usize, start_column: usize) -> Table {
    let blank = |row: usize, col: usize| grid.cell(row, col).is_empty();
    let last_row = (start_row..grid.height()).rev().find(|&row| (start_column..grid.width()).any(|col| !blank(row, col)));
    let last_column = (start_column..grid.width()).rev().find(|&col| (start_row..grid.height()).any(|row| !blank(row, col)));
    let (Some(last_row), Some(last_column)) = (last_row, last_column) else { return Vec::new() };
    (start_row..=last_row).map(|row| (start_column..=last_column).map(|col| grid.cell(row, col).as_f64().unwrap_or(0.0)).collect()).collect()
}

/// 一个器件占的列范围：rows_voltage 时是全部波长列；rows_wavelength 时是它的电压点列
fn own_columns(spec: &SpectraSpec, width: usize, points: usize) -> Range<usize> {
    let skip = spec.coordinate.skip_fields;
    match spec.axis {
        Axis::RowsVoltage => skip..width,
        Axis::RowsWavelength => skip..skip + points,
    }
}

/// 整张光谱表怎么切给各器件：每个器件占连续 group 行（rows_voltage）或 group 列（rows_wavelength）
struct Groups {
    first_row: usize,
    group: usize,
    width: usize,
    rows: usize,
}

impl Groups {
    /// 第 index 个器件在表里的行范围与列范围
    fn device(&self, spec: &SpectraSpec, index: usize) -> (Range<usize>, Range<usize>) {
        let skip = spec.coordinate.skip_fields;
        let (start, group) = (self.first_row, self.group);
        match spec.axis {
            Axis::RowsVoltage => (start + index * group..start + (index + 1) * group, skip..self.width),
            Axis::RowsWavelength => (start..self.rows, skip + index * group..skip + (index + 1) * group),
        }
    }
}

/// 按器件数、电压点数核对整张光谱表的结构；对不上返回 None。
/// 波长轴一个点都没有、行数或列数不等于"器件数 × 每器件点数"、不够波长窗口，都算不匹配
fn table_groups(spec: &SpectraSpec, rows: &[Vec<f64>], devices: usize, points: usize) -> Option<Groups> {
    let coord = spec.coordinate;
    let single = spec.split_kind() == DeviceSplitKind::Single;
    let group = match spec.device_split.as_ref().and_then(|split| split.group_size) {
        Some(GroupSize::VoltagePoints) => points,
        Some(GroupSize::Fixed(n)) => n,
        // single 表示整张表就是一个器件，不必写 group_size
        None if single => points,
        None => return None,
    };
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let (wavelength_len, device_len, expected) = match spec.axis {
        // 波长轴在某一行；其后每一行是一个电压点
        Axis::RowsVoltage => {
            let axis = coord.axis_row?;
            let wavelength = rows.get(axis).map_or(0, |row| row.len().saturating_sub(coord.skip_fields));
            (wavelength, rows.len().saturating_sub(coord.data_start_row), devices * group)
        }
        // 每一行是一个波长点；波长在某一行首列，其后是各电压点的强度
        Axis::RowsWavelength => (rows.len().saturating_sub(coord.data_start_row), width.saturating_sub(coord.skip_fields), devices * group),
    };
    if group == 0 || wavelength_len == 0 || device_len != expected {
        return None;
    }
    if spec.window.is_some_and(|w| wavelength_len < w.end) {
        return None;
    }
    Some(Groups { first_row: coord.data_start_row, group, width, rows: rows.len() })
}

/// 从光谱表里取出一个器件的光谱，规约成"行 = 电压点、列 = 波长"。
/// `row_range` 是它在表里的行范围，`cols` 是列范围；`rows_out` 是输出应有的行数，不足补 0、超出截断
fn extract(spec: &SpectraSpec, rows: &[Vec<f64>], row_range: Range<usize>, cols: Range<usize>, rows_out: usize) -> (Vec<f64>, Vec<Vec<f64>>) {
    let at = |row: usize, col: usize| rows.get(row).and_then(|cells| cells.get(col)).copied().unwrap_or(0.0);
    match spec.axis {
        Axis::RowsVoltage => {
            let axis = spec.coordinate.axis_row.unwrap_or(0);
            let wavelength = cols.clone().map(|col| at(axis, col)).collect();
            let values = (0..rows_out).map(|v| cols.clone().map(|col| at(row_range.start + v, col)).collect()).collect();
            (wavelength, values)
        }
        Axis::RowsWavelength => {
            let axis = spec.coordinate.axis_column.unwrap_or(0);
            let mut wavelength = vec![0.0; rows_out];
            let mut values = vec![vec![0.0; rows_out]; cols.len()];
            for (w, row) in row_range.clone().enumerate().take(rows_out) {
                wavelength[w] = at(row, axis);
                for (v, col) in cols.clone().enumerate() {
                    values[v][w] = at(row, col);
                }
            }
            (wavelength, values)
        }
    }
}

/// 裁波长窗口后写进器件
fn store(draft: &mut Draft, spec: &SpectraSpec, wavelength: Vec<f64>, values: Vec<Vec<f64>>) {
    let (start, end) = spec.window.map_or((0, usize::MAX), |w| (w.start, w.end));
    draft.device.wavelength = ops::window(&wavelength, start, end).to_vec();
    draft.device.spectra = values.iter().map(|row| ops::window(row, start, end).to_vec()).collect();
}

/// 找到的光谱文件读出的各张表（分节的文本文件一节一张）；tables 为空时 notice 说明原因。
/// file 是读过的那个文件（哪怕没读出来），它属于这个芯片，是附属文件
struct Located {
    tables: Vec<Option<Table>>,
    notice: Option<Notice>,
    file: Option<PathBuf>,
}

/// 光谱文件名字的定位规则：通配（`stem_glob`）或正则（`stem_regex`），规则里的 `{stem}`、`{chip}` 已替换。
/// 配置校验保证两种写法只出现一种；逐点光谱的电压在通配的 `<u>` 处或正则的 `u` 组里
enum NameRule {
    Glob(String),
    Regex { regex: regex::Regex, per_point: bool },
}

impl NameRule {
    /// 配置校验已拦下不合法的写法；这里读到不合法的按"光谱容器不完整"处理
    fn new(locate: &Locate, stem: &str, chip: &str) -> Result<Self, NotApplicable> {
        match (&locate.stem_glob, &locate.stem_regex) {
            (Some(glob), _) => Ok(NameRule::Glob(glob.replace("{stem}", stem).replace("{chip}", chip))),
            (None, Some(rule)) => {
                let regex = names::compile(rule, stem, chip).map_err(|_| Stop::SpectraSetupInvalid)?;
                let per_point = regex.capture_names().flatten().any(|name| name == "u");
                Ok(NameRule::Regex { regex, per_point })
            }
            (None, None) => Err(Stop::SpectraSetupInvalid),
        }
    }

    /// 这个文件名主干对得上规则吗；对得上时给出文件名里的电压（逐点光谱），不是逐点的规则为 None。
    /// 逐点光谱的规则只认电压是数字的文件
    fn hit(&self, stem: &str) -> Option<Option<f64>> {
        match self {
            NameRule::Glob(pattern) if pattern.contains("<u>") => ops::captured_number(pattern, stem, "u").map(Some),
            NameRule::Glob(pattern) => ops::wildcard_match(pattern, stem).then_some(None),
            NameRule::Regex { regex, per_point: false } => regex.is_match(stem).then_some(None),
            NameRule::Regex { regex, per_point: true } => voltage_in(regex, stem).map(Some),
        }
    }
}

/// 正则 `u` 组里的电压：对不上规则、这一组没有参与匹配、或取出来的不是有限数字时为 None
fn voltage_in(regex: &regex::Regex, stem: &str) -> Option<f64> {
    regex.captures(stem)?.name("u")?.as_str().parse().ok().filter(|voltage: &f64| voltage.is_finite())
}

/// 按定位方式在数据文件所在目录里找光谱文件，按文件名排序。每个命中带着文件名里的电压（逐点光谱；其余为 None）：
/// 通配在 `<u>` 处、正则在 `u` 组里取，取出来不是数字的不算命中
fn locate_hits<'a>(locate: &Locate, ctx: &FileContext<'a>, chip_name: &str) -> Result<Vec<(&'a DirEntry, Option<f64>)>, NotApplicable> {
    let rule = match locate.strategy {
        Strategy::NamePattern => Some(NameRule::new(locate, &ctx.stem, chip_name)?),
        Strategy::SameStem => None,
    };
    let mut hits: Vec<(&DirEntry, Option<f64>)> = ctx
        .dir
        .iter()
        .filter_map(|entry| {
            let stem = stem_of(&entry.file_name);
            let voltage = match &rule {
                Some(rule) => rule.hit(&stem)?,
                // 与数据文件同主干、扩展名不同的文件；数据文件自己不算
                None => (stem == ctx.stem && entry.path != ctx.path).then_some(None)?,
            };
            has_extension(&locate.extensions, &entry.file_name).then_some((entry, voltage))
        })
        .collect();
    hits.sort_by(|(a, _), (b, _)| a.file_name.cmp(&b.file_name));
    Ok(hits)
}

fn open_external(spec: &SpectraSpec, reader: &FileReader, ctx: &FileContext, chip_name: &str) -> Result<Located, NotApplicable> {
    let locate = spec.locate.as_ref().ok_or(Stop::SpectraSetupInvalid)?;
    if !matches!(reader, FileReader::Text(_)) {
        return Err(Stop::SpectraSetupInvalid);
    }
    // 同一芯片有多个匹配时取文件名排序后的第一个（对照表 D11）
    let hits = locate_hits(locate, ctx, chip_name)?;

    let failed = |notice: Notice, file: Option<PathBuf>| Located { tables: Vec::new(), notice: Some(notice), file };
    let Some((entry, _)) = hits.first() else {
        return Ok(failed(Notice::SpectraMissing(spec.missing_text().to_string()), None));
    };
    let file = Some(entry.path.clone());
    let grids = match reader::read_grids(reader, &entry.path) {
        Ok(grids) => grids,
        // 读不出来（含按配置的编码解不出）按读不了处理（对照表 D1）
        Err(_) => return Ok(failed(Notice::SpectraUnreadable(spec.unreadable_text().to_string()), file)),
    };
    // 文件里没有任何数据行：与找不到文件是同一回事
    if grids.is_empty() {
        return Ok(failed(Notice::SpectraMissing(spec.missing_text().to_string()), file));
    }
    // 结构对不上（例如只有一行表头，对照表 D2）由调用方按"不匹配"处理
    Ok(Located { tables: grids.iter().map(|grid| Some(text_table(grid))).collect(), notice: None, file })
}

fn has_extension(allowed: &[String], file_name: &str) -> bool {
    allowed.is_empty()
        || Path::new(file_name).extension().and_then(|e| e.to_str()).is_some_and(|ext| allowed.iter().any(|a| a.eq_ignore_ascii_case(ext)))
}

/// 每个电压点一个文件：按名字规则（通配的 `<u>` 或正则的 `u` 组是电压）找出全部文件，逐个读成"只有一个电压点"的光谱表。
/// 返回光谱来源，以及读过的全部文件——它们都是附属文件，目录模式下不再当主数据文件
fn open_per_point<'a>(spec: &'a SpectraSpec, reader: &FileReader, ctx: &FileContext, chip_name: &str) -> Result<(Spectra<'a>, Vec<PathBuf>), NotApplicable> {
    let locate = spec.locate.as_ref().ok_or(Stop::SpectraSetupInvalid)?;
    if !matches!(reader, FileReader::Text(_)) || locate.stem_glob.is_none() && locate.stem_regex.is_none() {
        return Err(Stop::SpectraSetupInvalid);
    }
    let mut files = Vec::new();
    let mut tables = Vec::new();
    let mut notices: Vec<Notice> = Vec::new();
    // 同一种提示只记一条（读不出的文件可能有好几个）
    let note = |notices: &mut Vec<Notice>, notice: Notice| {
        if !notices.contains(&notice) {
            notices.push(notice);
        }
    };
    for (entry, voltage) in locate_hits(locate, ctx, chip_name)? {
        files.push(entry.path.clone());
        let grids = match reader::read_grids(reader, &entry.path) {
            Ok(grids) => grids,
            // 读不出来（含按配置的编码解不出）按读不了处理（对照表 D1）
            Err(_) => {
                note(&mut notices, Notice::SpectraUnreadable(spec.unreadable_text().to_string()));
                continue;
            }
        };
        let Some(voltage) = voltage else { continue };
        match read_point(spec, grids.first()) {
            Some((wavelength, values)) => tables.push(PointTable { voltage, wavelength, values }),
            // 结构对不上（含文件里没有任何数据行）
            None => note(&mut notices, Notice::SpectraMismatch(spec.mismatch_text().to_string())),
        }
    }
    Ok((Spectra::PerPoint { tables, notices, spec }, files))
}

/// 一个逐点文件的结构核对与取数范围：相当于"一个器件、一个电压点"的表
fn point_range(spec: &SpectraSpec, table: &Table) -> Option<(Range<usize>, Range<usize>)> {
    let coord = spec.coordinate;
    let width = table.iter().map(Vec::len).max().unwrap_or(0);
    let (wavelength_len, device_len) = match spec.axis {
        // 波长轴在某一行；其后应当只有一行数据
        Axis::RowsVoltage => {
            let axis = coord.axis_row?;
            (table.get(axis).map_or(0, |row| row.len().saturating_sub(coord.skip_fields)), table.len().saturating_sub(coord.data_start_row))
        }
        // 每一行是一个波长点；波长在首列，其后只有一列强度
        Axis::RowsWavelength => (table.len().saturating_sub(coord.data_start_row), width.saturating_sub(coord.skip_fields)),
    };
    // 波长轴一个点都没有、电压点多于一个、不够波长窗口：结构对不上
    if wavelength_len == 0 || device_len != 1 || spec.window.is_some_and(|w| wavelength_len < w.end) {
        return None;
    }
    Some(Groups { first_row: coord.data_start_row, group: 1, width, rows: table.len() }.device(spec, 0))
}

/// 一个逐点文件读成单点光谱（波长轴、各波长上的强度）；结构对不上时为 None
fn read_point(spec: &SpectraSpec, grid: Option<&Grid>) -> Option<(Vec<f64>, Vec<f64>)> {
    let table = text_table(grid?);
    let (row_range, cols) = point_range(spec, &table)?;
    // 行 = 波长点时输出全部波长行（只有一列强度）；行 = 电压点时只有 1 行
    let rows_out = match spec.axis {
        Axis::RowsWavelength => row_range.len(),
        Axis::RowsVoltage => 1,
    };
    let (wavelength, values) = extract(spec, &table, row_range, cols, rows_out);
    Some((wavelength, values.into_iter().next().unwrap_or_default()))
}

/// 逐点光谱挂到器件上：每个文件归到数值最接近的电压点上（容差之内），光谱的行与器件的电压点一一对应。
/// 没有文件的电压点光谱留 0，并记一条提示。波长轴以第一个读出的文件为准，各文件的点数向它看齐
/// （短的补 0、长的截断），`window` 照常裁
fn store_points(draft: &mut Draft, tables: &[PointTable], spec: &SpectraSpec, notices: &mut Vec<Notice>) {
    let points = &draft.device.u;
    let tolerance = spec.point_tolerance(points);
    let width = tables[0].values.len();
    let mut rows: Vec<Vec<f64>> = vec![vec![0.0; width]; points.len()];
    let mut missing = Vec::new();
    for (index, &point) in points.iter().enumerate() {
        let distance = |table: &PointTable| (table.voltage - point).abs();
        let nearest = tables.iter().min_by(|a, b| distance(a).total_cmp(&distance(b)));
        match nearest {
            // 两个文件离得一样近时取排在前面的那个
            Some(table) if distance(table) <= tolerance => {
                let used = table.values.len().min(width);
                rows[index][..used].copy_from_slice(&table.values[..used]);
            }
            _ => missing.push(point),
        }
    }
    draft.has_spectra = true;
    store(draft, spec, tables[0].wavelength.clone(), rows);
    if !missing.is_empty() {
        notices.push(Notice::SpectraPointsMissing { points: missing });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stem_and_extension() {
        assert_eq!(stem_of("20260703 101750,Data,c1.xlsx"), "20260703 101750,Data,c1");
        let any: Vec<String> = vec![];
        assert!(has_extension(&any, "a.CSV"));
        let csv = vec!["csv".to_string()];
        assert!(has_extension(&csv, "a.CSV"));
        assert!(!has_extension(&csv, "a.xlsx"));
    }

    /// 按编号落位却有一个器件没有编号：报错，不让它悄悄消失（致命错误，整个文件不读）
    #[test]
    fn a_device_without_a_site_cannot_be_seated_by_site() {
        let slots = DeviceSlots { count: Count::Number(4), mapping: Mapping::SiteMinus1, tags: Tags::Letters };
        // `lit`：有一个亮度大于 0 的电压点（空器件过滤时留得下来）
        let draft = |site: Option<usize>, tag: &str, lit: bool| {
            let mut device = DeviceData::new(tag, false, 2, 0);
            if lit {
                device.u = vec![0.0, 3.0];
                device.luminance = vec![0.0, 100.0];
            }
            DraftDevice { device, site, naming: Naming { template: "{tag}@{chip}".into(), text: String::new(), order_tag: tag.into(), groups: Vec::new() } }
        };
        let mut notices = Vec::new();
        let error = place(&slots, EmptyFilter::AbsentByLayout, "W1", false, vec![draft(Some(0), "A", true), draft(None, "B", true), draft(Some(2), "C", true)], &mut notices).unwrap_err();
        assert_eq!(error, Stop::SiteMissing { device: 1 });
        assert!(error.is_fatal());
        // 被空器件过滤掉的器件没有编号也不要紧：它本来就不占槽位
        let devices = place(&slots, EmptyFilter::FilterNoValidPoint, "W1", false, vec![draft(Some(0), "A", true), draft(None, "B", false), draft(Some(2), "C", true)], &mut notices).unwrap();
        // 每个器件都有编号时照常入座，名字按最终槽位渲染
        assert_eq!(devices.iter().map(|device| device.as_ref().map(|device| device.name.as_str())).collect::<Vec<_>>(), [Some("A@W1"), None, Some("C@W1"), None]);
    }
}
