//! 解析管线的异常状态：全库唯一的登记处。
//!
//! 三个枚举管所有"出状况"的情况，文案只写在本文件里：
//! - [`Stage`]：停在哪一步，顺序与解析管线一致；
//! - [`Stop`]：这份配置为什么不适用于这个文件。其中 [`Stop::DuplicateSite`] 是致命的：
//!   配置对得上、数据本身有问题；
//! - [`Notice`]：不影响结果、但要告诉用户的事。
//!
//! 三个通道不变，都由这些状态组成：某份配置不适用（`Stop`，换下一份配置）、致命（进 errors）、
//! 提示（进 warnings）。新增一种异常状态 = 在这里登记一个变体，文案随变体写在一起。

use std::fmt;

/// 停在哪一步（顺序与解析管线一致）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// 读取层：文件 → 网格
    Read,
    /// 选网格
    Grid,
    /// 格式识别与变体
    Match,
    /// 芯片名
    ChipName,
    /// 表头、数据区、块切分
    Layout,
    /// 器件命名
    DeviceName,
    /// 编号
    SiteNumber,
    /// 字段定位
    Fields,
    /// 光谱
    Spectra,
    /// 槽位
    Slots,
    /// 配置本身
    Config,
}

impl Stage {
    /// 说给用户和 Agent 听的名字
    pub fn label(self) -> &'static str {
        match self {
            Stage::Read => "读取",
            Stage::Grid => "选网格",
            Stage::Match => "格式识别",
            Stage::ChipName => "芯片名",
            Stage::Layout => "数据区与块切分",
            Stage::DeviceName => "器件命名",
            Stage::SiteNumber => "编号",
            Stage::Fields => "字段定位",
            Stage::Spectra => "光谱",
            Stage::Slots => "槽位",
            Stage::Config => "配置",
        }
    }
}

impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// "这份配置不适用于这个文件"的具体原因
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// 文件读不出来；原因是读取层给的
    Unreadable(String),
    /// 配置要的那个网格不存在
    GridMissing { index: usize, total: usize },
    /// 表格特征（行数、列宽）不符；原因是配置校验的文案
    MatchRejected(String),
    /// 变体补丁合不进基础配置；原因是配置校验的文案
    VariantInvalid(String),
    /// 文件名主干（`dir` 为真时是目录名）不符合配置的名字规则 `files.name` / `files.dir_name`
    NameRuleRejected { dir: bool, text: String },
    /// 文件名主干（或目录名）对上了规则，但没有取到片名、编号要用的那一组（这一组在规则里写成了可选的）
    RuleGroupMissing { dir: bool, group: String, text: String },
    /// 文件名主干切不出芯片名那一段
    ChipNamePartMissing { separator: String, index: usize },
    /// 片名取自目录名，但取不到那个目录（文件在盘符根目录下，或往上不够那么多级）
    ChipDirMissing { up: usize },
    /// 目录名切不出芯片名那一段
    DirNamePartMissing { separator: String, index: usize, up: usize },
    /// 表头之后没有数据行；`header` 为 None 是表头的偏移与行数加起来溢出
    HeaderBeyondGrid { header: Option<usize>, height: usize },
    /// 数据区里没有切出器件块
    NoBlocks { rows: usize },
    /// 布局缺少必要参数（配置校验已拦下，走不到）
    LayoutIncomplete,
    /// 器件块的首格不是文字
    NameCellNotText { block: usize, row: usize, column: usize },
    /// 器件名不以配置要求去掉的前缀开头
    NamePrefixMissing { text: String, prefix: String },
    /// 器件名不够配置要求去掉的字符数
    NameTooShort { text: String, chars: usize },
    /// 配置用网格名作器件名，但网格没有名字
    GridUnnamed,
    /// 器件名取自目录名，但取不到那个目录
    NameDirMissing { up: usize },
    /// 器件没有来源文本，也没有可用的命名模板（配置校验已拦下，走不到）
    FallbackMissing,
    /// 编号取剩余文字的第几个字符，那个字符不是数字
    SiteCharNotDigit { text: String, index: usize },
    /// 编号应是整个剩余文字，它不是十进制数字
    SiteNotNumber { text: String },
    /// 编号为 0（编号从 1 起）
    SiteZero { text: String },
    /// 块上方与表头行里找不到含该关键字的列
    FieldHeaderMissing { keyword: String },
    /// 配置声明的字段列超出网格宽度
    FieldBeyondGrid { column: usize, width: usize },
    /// 光谱容器的配置不完整（配置校验已拦下，走不到）
    SpectraSetupInvalid,
    /// 器件编号重复：不是测试设备会导出的结果，不猜哪一块是对的
    DuplicateSite { site: usize },
    /// 按编号落位，却有一个器件取不到编号（编号写的是从器件名文字里取，而器件名没有来源文字）。
    /// 配置对得上、但编号与命名的来源不匹配：整个文件不读，不让器件悄悄消失
    SiteMissing { device: usize },
}

impl Stop {
    pub fn stage(&self) -> Stage {
        match self {
            Stop::Unreadable(_) => Stage::Read,
            Stop::GridMissing { .. } => Stage::Grid,
            Stop::MatchRejected(_) | Stop::VariantInvalid(_) | Stop::NameRuleRejected { .. } | Stop::RuleGroupMissing { .. } => Stage::Match,
            Stop::ChipNamePartMissing { .. } | Stop::ChipDirMissing { .. } | Stop::DirNamePartMissing { .. } => Stage::ChipName,
            Stop::HeaderBeyondGrid { .. } | Stop::NoBlocks { .. } | Stop::LayoutIncomplete => Stage::Layout,
            Stop::NameCellNotText { .. }
            | Stop::NamePrefixMissing { .. }
            | Stop::NameTooShort { .. }
            | Stop::GridUnnamed
            | Stop::NameDirMissing { .. }
            | Stop::FallbackMissing => Stage::DeviceName,
            Stop::SiteCharNotDigit { .. } | Stop::SiteNotNumber { .. } | Stop::SiteZero { .. } => Stage::SiteNumber,
            Stop::FieldHeaderMissing { .. } | Stop::FieldBeyondGrid { .. } => Stage::Fields,
            Stop::SpectraSetupInvalid => Stage::Spectra,
            Stop::DuplicateSite { .. } | Stop::SiteMissing { .. } => Stage::Slots,
        }
    }

    /// 致命：配置对得上、数据本身有问题。不换下一份配置，原因要带给用户
    pub fn is_fatal(&self) -> bool {
        matches!(self, Stop::DuplicateSite { .. } | Stop::SiteMissing { .. })
    }
}

/// `up` 级目录的说给人听的名字：0 是所在目录
fn dir_level(up: usize) -> String {
    if up == 0 { "所在目录".to_string() } else { format!("上 {up} 级目录") }
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stop::Unreadable(reason) => write!(f, "{reason}"),
            Stop::GridMissing { index, total } => write!(f, "配置要的第 {} 个网格不存在（文件里共 {total} 个）", index + 1),
            Stop::MatchRejected(reason) | Stop::VariantInvalid(reason) => write!(f, "{reason}"),
            Stop::NameRuleRejected { dir: false, text } => write!(f, "文件名主干 \"{text}\" 不符合 files.name 的规则"),
            Stop::NameRuleRejected { dir: true, text } => write!(f, "目录名 \"{text}\" 不符合 files.dir_name 的规则"),
            Stop::RuleGroupMissing { dir: false, group, text } => {
                write!(f, "文件名主干 \"{text}\" 对上了规则，但没有取到叫 {group} 的一组（规则里这一组不能是可选的）")
            }
            Stop::RuleGroupMissing { dir: true, group, text } => {
                write!(f, "目录名 \"{text}\" 对上了规则，但没有取到叫 {group} 的一组（规则里这一组不能是可选的）")
            }
            Stop::ChipNamePartMissing { separator, index } => {
                write!(f, "文件名主干按 \"{separator}\" 切不出第 {} 段", index + 1)
            }
            Stop::ChipDirMissing { up } | Stop::NameDirMissing { up } => {
                write!(f, "取不到数据文件{}的名字（文件在盘符根目录下，或往上不够那么多级）", dir_level(*up))
            }
            Stop::DirNamePartMissing { separator, index, up } => {
                write!(f, "{}按 \"{separator}\" 切不出第 {} 段", dir_level(*up), index + 1)
            }
            Stop::HeaderBeyondGrid { header: Some(header), height } => {
                write!(f, "表头之后没有数据行（表头 {header} 行，表格只有 {height} 行）")
            }
            Stop::HeaderBeyondGrid { header: None, .. } => write!(f, "表头的偏移与行数加起来溢出了"),
            Stop::NoBlocks { rows } => write!(f, "数据区共 {rows} 行，没有切出任何器件块"),
            Stop::LayoutIncomplete => write!(f, "布局缺少必要参数（列块宽度或块分隔方式）"),
            Stop::NameCellNotText { block, row, column } => {
                write!(f, "第 {} 个器件块的首格不是文字（第 {} 行第 {} 列）", block + 1, row + 1, column + 1)
            }
            Stop::NamePrefixMissing { text, prefix } => write!(f, "器件名 \"{text}\" 不以 \"{prefix}\" 开头"),
            Stop::NameTooShort { text, chars } => write!(f, "器件名 \"{text}\" 不足 {chars} 个字符"),
            Stop::GridUnnamed => write!(f, "配置用网格名作器件名，但网格没有名字"),
            Stop::FallbackMissing => write!(f, "器件没有来源文本，也没有可用的命名模板"),
            Stop::SiteCharNotDigit { text, index } => write!(f, "\"{text}\" 的第 {} 个字符不是数字", index + 1),
            Stop::SiteNotNumber { text } => write!(f, "\"{text}\" 不是编号（应为十进制数字）"),
            Stop::SiteZero { text } => write!(f, "编号 \"{text}\" 为 0（编号从 1 起）"),
            Stop::FieldHeaderMissing { keyword } => write!(f, "块上方与表头行里找不到含 \"{keyword}\" 的列"),
            Stop::FieldBeyondGrid { column, width } => write!(f, "字段在第 {} 列，超出网格宽度（{width} 列）", column + 1),
            Stop::SpectraSetupInvalid => write!(f, "光谱容器的配置不完整"),
            Stop::DuplicateSite { site } => write!(f, "器件编号重复：编号 {site} 出现了不止一次"),
            Stop::SiteMissing { device } => {
                write!(f, "第 {} 个器件没有编号，按编号落不了位（检查 performance.site_number 与 device_name 的来源是否对得上）", device + 1)
            }
        }
    }
}

/// 不影响结果、但要告诉用户的事
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// 光谱文件（或与器件配对的光谱网格）缺失；文案可由配置覆盖
    SpectraMissing(String),
    /// 光谱文件读不出来；文案可由配置覆盖
    SpectraUnreadable(String),
    /// 光谱存在但对不上（行数、列数、波长轴）；文案可由配置覆盖
    SpectraMismatch(String),
    /// 逐点光谱文件缺了几个电压点：这些电压点的光谱留 0
    SpectraPointsMissing { points: Vec<f64> },
    /// 器件多于配置的槽位数，多出的已跳过
    SlotsOverflow { count: usize },
    /// 同一次打开里不同的片子叫同一个名字（片名取自文件名的片子不合并）
    ChipNameDuplicate { name: String, count: usize },
    /// 配置目录里的一份配置有错，已忽略；`file` 是文件名
    ConfigInvalid { file: String, reason: String },
}

impl Notice {
    pub fn stage(&self) -> Stage {
        match self {
            Notice::SpectraMissing(_) | Notice::SpectraUnreadable(_) | Notice::SpectraMismatch(_) | Notice::SpectraPointsMissing { .. } => Stage::Spectra,
            Notice::SlotsOverflow { .. } => Stage::Slots,
            Notice::ChipNameDuplicate { .. } => Stage::ChipName,
            Notice::ConfigInvalid { .. } => Stage::Config,
        }
    }

    /// 说给用户听的文案。`stem` 是数据文件的文件名主干
    pub fn text(&self, stem: &str) -> String {
        match self {
            Notice::SpectraMissing(text) | Notice::SpectraUnreadable(text) | Notice::SpectraMismatch(text) => {
                format!("{stem} {text}")
            }
            // 最多列 5 个电压值，多的用省略号
            Notice::SpectraPointsMissing { points } => {
                let listed = points.iter().take(5).map(|point| format!("{point} V")).collect::<Vec<_>>().join("、");
                let more = if points.len() > 5 { " …" } else { "" };
                format!("{stem} 有 {} 个电压点没有光谱文件：{listed}{more}", points.len())
            }
            Notice::SlotsOverflow { count } => format!("{stem} 配置槽位数不足，多余数据已跳过（{count} 个器件）"),
            Notice::ChipNameDuplicate { name, count } => format!("有 {count} 个片子都叫 \"{name}\"：是不同的片子，没有合并"),
            Notice::ConfigInvalid { file, reason } => format!("配置文件 {file} 有错，已忽略：{reason}"),
        }
    }
}

/// 一个文件的全部提示连成一句话（按顺序用"；"连接）；没有提示时为 None
pub fn render(notices: &[Notice], stem: &str) -> Option<String> {
    (!notices.is_empty()).then(|| notices.iter().map(|notice| notice.text(stem)).collect::<Vec<_>>().join("；"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每一种状态归哪一步（逐个变体构造一个实例）
    #[test]
    fn every_state_has_a_stage_and_text() {
        let stops = [
            Stop::Unreadable("电子表格打不开：…".into()),
            Stop::GridMissing { index: 1, total: 1 },
            Stop::MatchRejected("match.min_rows：…".into()),
            Stop::VariantInvalid("performance.layout…".into()),
            Stop::NameRuleRejected { dir: false, text: "A1-R1-power".into() },
            Stop::NameRuleRejected { dir: true, text: "W1 2026".into() },
            Stop::RuleGroupMissing { dir: false, group: "chip".into(), text: "A1".into() },
            Stop::ChipNamePartMissing { separator: ",".into(), index: 2 },
            Stop::HeaderBeyondGrid { header: Some(3), height: 2 },
            Stop::HeaderBeyondGrid { header: None, height: 0 },
            Stop::NoBlocks { rows: 5 },
            Stop::LayoutIncomplete,
            Stop::NameCellNotText { block: 0, row: 1, column: 0 },
            Stop::NamePrefixMissing { text: "Unit1".into(), prefix: "Site".into() },
            Stop::NameTooShort { text: "abc".into(), chars: 4 },
            Stop::GridUnnamed,
            Stop::FallbackMissing,
            Stop::SiteCharNotDigit { text: "SiteX".into(), index: 0 },
            Stop::SiteNotNumber { text: "A1".into() },
            Stop::SiteZero { text: "0".into() },
            Stop::FieldHeaderMissing { keyword: "Luminance".into() },
            Stop::FieldBeyondGrid { column: 7, width: 7 },
            Stop::SpectraSetupInvalid,
            Stop::DuplicateSite { site: 2 },
            Stop::SiteMissing { device: 2 },
            Stop::ChipDirMissing { up: 1 },
            Stop::DirNamePartMissing { separator: "-".into(), index: 0, up: 2 },
            Stop::NameDirMissing { up: 0 },
        ];
        for stop in &stops {
            assert!(!stop.to_string().is_empty(), "{stop:?}");
        }
        assert_eq!(stops.iter().map(Stop::stage).collect::<Vec<_>>(), [
            Stage::Read, Stage::Grid, Stage::Match, Stage::Match, Stage::Match, Stage::Match, Stage::Match, Stage::ChipName, Stage::Layout, Stage::Layout,
            Stage::Layout, Stage::Layout, Stage::DeviceName, Stage::DeviceName, Stage::DeviceName, Stage::DeviceName, Stage::DeviceName,
            Stage::SiteNumber, Stage::SiteNumber, Stage::SiteNumber, Stage::Fields, Stage::Fields, Stage::Spectra, Stage::Slots, Stage::Slots,
            Stage::ChipName, Stage::ChipName, Stage::DeviceName,
        ]);
        // 致命的只有两种：编号重复、按编号落位却没有编号
        assert_eq!(stops.iter().filter(|stop| stop.is_fatal()).count(), 2);
        assert_eq!(Stop::DuplicateSite { site: 2 }.to_string(), "器件编号重复：编号 2 出现了不止一次");
        assert_eq!(Stop::SiteMissing { device: 2 }.to_string(), "第 3 个器件没有编号，按编号落不了位（检查 performance.site_number 与 device_name 的来源是否对得上）");
        assert_eq!(Stop::NameRuleRejected { dir: false, text: "A1-R1-power".into() }.to_string(), "文件名主干 \"A1-R1-power\" 不符合 files.name 的规则");
        assert_eq!(Stop::NameRuleRejected { dir: true, text: "W1 2026".into() }.to_string(), "目录名 \"W1 2026\" 不符合 files.dir_name 的规则");
        // 行、列、网格的序号从 1 起说给用户听
        assert_eq!(Stop::GridMissing { index: 2, total: 1 }.to_string(), "配置要的第 3 个网格不存在（文件里共 1 个）");
        assert_eq!(Stop::FieldBeyondGrid { column: 7, width: 7 }.to_string(), "字段在第 8 列，超出网格宽度（7 列）");
        assert_eq!(Stop::ChipDirMissing { up: 1 }.to_string(), "取不到数据文件上 1 级目录的名字（文件在盘符根目录下，或往上不够那么多级）");
        assert_eq!(Stop::NameDirMissing { up: 0 }.to_string(), "取不到数据文件所在目录的名字（文件在盘符根目录下，或往上不够那么多级）");
        assert_eq!(Stop::DirNamePartMissing { separator: "-".into(), index: 1, up: 0 }.to_string(), "所在目录按 \"-\" 切不出第 2 段");
    }

    /// 提示的文案与各自 `format!` 的旧写法逐字相同
    #[test]
    fn notices_render_like_before() {
        assert_eq!(render(&[], "c1"), None);
        let missing = Notice::SpectraMissing("光谱文件缺失".into());
        assert_eq!(render(&[missing.clone()], "c1").as_deref(), Some("c1 光谱文件缺失"));
        let both = [missing, Notice::SlotsOverflow { count: 2 }];
        assert_eq!(render(&both, "c1").as_deref(), Some("c1 光谱文件缺失；c1 配置槽位数不足，多余数据已跳过（2 个器件）"));
        assert_eq!(Notice::SpectraUnreadable("光谱文件无法解码".into()).text("c1"), "c1 光谱文件无法解码");
        assert_eq!(Notice::SpectraMismatch("光谱文件不匹配".into()).text("c1"), "c1 光谱文件不匹配");
        assert_eq!(Notice::SlotsOverflow { count: 1 }.stage(), Stage::Slots);
        let duplicate = Notice::ChipNameDuplicate { name: "PEQE".into(), count: 3 };
        assert_eq!(duplicate.stage(), Stage::ChipName);
        assert_eq!(render(&[duplicate], "x").as_deref(), Some("有 3 个片子都叫 \"PEQE\"：是不同的片子，没有合并"));
        let missing = Notice::SpectraPointsMissing { points: vec![2.6, 2.8, 3.0] };
        assert_eq!(missing.text("c1"), "c1 有 3 个电压点没有光谱文件：2.6 V、2.8 V、3 V");
        let many = Notice::SpectraPointsMissing { points: (0..7).map(|i| i as f64).collect() };
        assert!(many.text("c1").ends_with("：0 V、1 V、2 V、3 V、4 V …"));
        assert_eq!(Notice::ConfigInvalid { file: "a.json".into(), reason: "未知字段 foo".into() }.text("c1"), "配置文件 a.json 有错，已忽略：未知字段 foo");
        assert_eq!(Notice::ConfigInvalid { file: "a.json".into(), reason: String::new() }.stage(), Stage::Config);
    }
}
