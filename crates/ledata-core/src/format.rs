//! 格式配置（FormatConfig）：描述一种表格格式怎么读。
//! 这里只有数据模型、组合合法性校验与变体解析，不含解析逻辑。
//! 报错文案面向编写配置的 AI：给出字段路径与原因。

use serde::{Deserialize, Deserializer};

use crate::grid::{Cell, Grid};
use crate::names;
use crate::ops;

pub type ConfigError = String;

/// 接受单个值或列表：`"grid_width": 88` 与 `[320, 88]` 等价
fn one_or_many<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<usize>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(usize),
        Many(Vec<usize>),
    }
    Ok(match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(v) => vec![v],
        OneOrMany::Many(v) => v,
    })
}

/// 同上，文字版：`"header_text": "Voltage"` 与 `["Voltage", "EQE"]` 等价
fn one_or_many_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    Ok(match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(v) => vec![v],
        OneOrMany::Many(v) => v,
    })
}

/// 波长窗口 `[起, 止)`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub start: usize,
    pub end: usize,
}

impl<'de> Deserialize<'de> for Window {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (start, end) = <(usize, usize)>::deserialize(deserializer)?;
        Ok(Window { start, end })
    }
}

// ---------- 取值枚举 ----------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    #[default]
    Visible,
    Infrared,
}

/// 读取器，由配置声明。电子表格按扩展名分派（xlsx / xls / xlsm / xlsb / ods）
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FileReader {
    Spreadsheet,
    Text(TextOptions),
}

/// 文本读取器的参数（读取层 L2–L6）
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextOptions {
    /// 分列方式：单个字符（如 ","、"\t"、";"、"|"）按该字符切，字段可以带引号；
    /// `"whitespace"` 按空白切、连续空白算一个；多个字符按该字符串切
    pub delimiter: String,
    #[serde(default)]
    pub encoding: Encoding,
    /// 跳过文件开头的行数（设备信息、日期）
    #[serde(default)]
    pub skip_lines: usize,
    /// 以这段文字开头的行整行忽略
    #[serde(default)]
    pub comment_prefix: Option<String>,
    /// 多节（多个网格）怎么切
    #[serde(default)]
    pub sections: Sections,
    /// 数字怎么认
    #[serde(default)]
    pub numbers: Numbers,
    /// 字段是否可以带引号。数据里的引号不是字段界定符（例如英寸记号）时关掉
    #[serde(default = "yes")]
    pub quotes: bool,
}

impl FileReader {
    /// 读取器参数自检；`path` 是报错时的字段路径
    pub fn check(&self, path: &str) -> Result<(), ConfigError> {
        match self {
            FileReader::Spreadsheet => Ok(()),
            FileReader::Text(options) => options.check(path),
        }
    }
}

impl TextOptions {
    fn check(&self, path: &str) -> Result<(), ConfigError> {
        if self.delimiter.is_empty() {
            return Err(format!("{path}.delimiter：分列方式不能为空"));
        }
        if self.numbers.decimal_comma && self.numbers.thousands_separator.as_deref() == Some(",") {
            return Err(format!("{path}.numbers：小数点是逗号时，千分位分隔符不能再是逗号（例如千分位用 \".\"）"));
        }
        Ok(())
    }
}

fn yes() -> bool {
    true
}

/// 文本文件怎么分成多个网格（文本版的"多 Sheet"）
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(tag = "split", rename_all = "snake_case")]
pub enum Sections {
    /// 整个文件是一个网格
    #[default]
    None,
    /// 空行分节，连续空行只算一个分隔
    BlankLine,
    /// 以 `prefix` 开头的行是节标题：标题行起一节，整行（去首尾空白）是网格名；第一个标题之前的内容忽略
    Heading { prefix: String },
}

/// 文本里的数字怎么认。默认就是 Rust 标准解析（与电子表格、光谱 CSV 一致），其余都是显式开启的扩展
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Numbers {
    /// 取数值前先去掉字段首尾的空白
    pub trim: bool,
    /// 小数点是逗号：`1,5` 即 1.5
    pub decimal_comma: bool,
    /// 千分位分隔符，出现即去掉
    pub thousands_separator: Option<String>,
    /// `D` 指数：`1.5D+03` 即 1.5e3（大小写均可）
    pub d_exponent: bool,
    /// 表示"没有值"的记号，按空单元格处理
    pub null_markers: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Encoding {
    #[default]
    Utf8,
    Gbk,
    Utf16,
    Auto,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum ChipName {
    #[default]
    FileStem,
    FilenameParts { separator: String, index: usize },
    /// 数据文件上 `up` 级目录的名字（`up` 默认 0，即所在目录）。那个目录就是片子：
    /// 目录解析时落在同一个目录下的数据文件合成一片
    DirName {
        #[serde(default)]
        up: usize,
    },
    /// 所在目录（或上 `up` 级目录）的名字按 `separator` 切，取第 `index` 段。
    /// 同一个目录下取出同一段的文件合成一片
    DirNameParts {
        separator: String,
        index: usize,
        #[serde(default)]
        up: usize,
    },
    /// 数据文件主干按 `files.name` 规则捕获的 `chip` 组。
    /// 同一个目录里片名相同的文件合成一片
    FileRule,
    /// 数据文件所在（或上 `up` 级）目录的名字按 `files.dir_name` 规则捕获的 `chip` 组。
    /// 目录解析时，同一个上级目录下取出同一个片名的文件合成一片（目录名里同时有片名和器件编号、
    /// 一个目录一个器件点的放法也能合成）
    DirRule {
        #[serde(default)]
        up: usize,
    },
}

impl ChipName {
    /// 片子以目录为单位时：那个目录是数据文件上第几级（`file_rule` 时是所在目录——按它所在的目录合成）
    pub fn dir_up(&self) -> Option<usize> {
        match self {
            ChipName::DirName { up } | ChipName::DirNameParts { up, .. } | ChipName::DirRule { up } => Some(*up),
            ChipName::FileRule => Some(0),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "select", rename_all = "snake_case")]
pub enum GridSelect {
    ByIndex { index: usize },
    /// 全部网格，每个网格一个器件（配合 layout = per_grid）
    All,
}

impl Default for GridSelect {
    fn default() -> Self {
        Self::ByIndex { index: 0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutKind {
    /// 器件上下堆叠，用分隔行分开
    RowBands,
    /// 器件左右并排，每个器件占固定宽度的列块
    ColumnBands,
    /// 整张表的数据区就是一个器件
    WholeGrid,
    /// 每个网格（sheet、文本的一节）就是一个器件
    PerGrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeparatorKind {
    BlankLine,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Separator {
    #[serde(rename = "type")]
    pub kind: SeparatorKind,
    /// 为真时，只含空白的文本格也算分隔行
    #[serde(default)]
    pub trim: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    #[serde(rename = "type")]
    pub kind: LayoutKind,
    pub band_width: Option<usize>,
    pub separator: Option<Separator>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordAxis {
    /// 一条记录占一行
    #[default]
    AlongRows,
    /// 一条记录占一列：引擎先做逻辑转置，其余配置都按转置后的网格来写
    AlongColumns,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    /// 表头之前的说明行数
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "one")]
    pub size: usize,
}

impl Default for Header {
    fn default() -> Self {
        Self { offset: 0, size: 1 }
    }
}

fn one() -> usize {
    1
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Locator {
    /// 按列号：行块布局用网格内的列号，列块布局用块内偏移
    #[default]
    ByIndex,
    /// 按表头文字：取表头行里含这段文字的第一列（忽略大小写与首尾空白）
    #[serde(rename = "by_header_text")]
    HeaderText,
}

/// 字段位置的两种写法：列号，或表头文字。与 `locator` 保持一致
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldLoc {
    Index(usize),
    Header(String),
}

impl<'de> Deserialize<'de> for FieldLoc {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct NumberOrText;
        impl<'de> serde::de::Visitor<'de> for NumberOrText {
            type Value = FieldLoc;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("列号（数字）或表头文字（字符串）")
            }

            fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<FieldLoc, E> {
                usize::try_from(value).map(FieldLoc::Index).map_err(|_| E::custom("列号超出范围"))
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<FieldLoc, E> {
                Ok(FieldLoc::Header(value.to_string()))
            }
        }
        deserializer.deserialize_any(NumberOrText)
    }
}

/// 四个字段（U、J、亮度、EQE）的位置：列号或表头文字，写法要与 `locator` 一致。
/// 列号在行块布局里是网格内的列号，在列块布局里是块内偏移；
/// `record_axis: along_columns` 时是转置后的列号，也就是原表的行号。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    #[serde(default)]
    pub locator: Locator,
    pub u: FieldLoc,
    pub j: FieldLoc,
    pub luminance: FieldLoc,
    pub eqe: FieldLoc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transform {
    ClampNonneg,
    EqeGatedByLuminance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameSource {
    /// 块首行第 0 格
    BlockFirstCell,
    /// 按器件顺序配对的光谱网格名；没有配对网格（该器件没有光谱）时改用 fallback
    PairedGridName,
    /// 器件所在网格自己的名字（例如 sheet 名）
    OwnGridName,
    /// 数据文件所在目录的名字（上级目录用 `DeviceName.up` 指定）
    DirName,
    /// 数据文件自己的名字（主干，不含目录和扩展名）
    FileStem,
    /// 不取数据，直接套模板（可用 {tag}、{chip}）
    Constant,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceName {
    pub source: NameSource,
    pub strip_prefix: Option<String>,
    pub strip_chars: Option<usize>,
    /// 占位符：`{text}` 处理后的来源文本、`{tag}` 槽位标签、`{chip}` 芯片名
    pub template: String,
    /// 来源拿不到文本时的模板。目前只有一种情况：`paired_grid_name` 没有配对的光谱网格
    pub fallback: Option<String>,
    /// `source = dir_name` 时：数据文件上 `up` 级目录（默认 0，即所在目录）
    #[serde(default)]
    pub up: Option<usize>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum SiteNumber {
    /// 去前缀后剩余文本的第 index 个字符
    RestChar { index: usize },
    /// 去前缀后剩余的文本整个是编号：十进制整数，可以是多位数（`Site12` → 12）
    RestNumber,
    /// 数据文件主干按 `files.name` 规则捕获的 `site` 组（十进制整数，可以多位）
    FileRule,
    /// 数据文件所在目录的名字按 `files.dir_name` 规则捕获的 `site` 组
    DirRule,
    Order,
    #[serde(rename = "none")]
    #[default]
    Unspecified,
}

/// 数据区的终止与跳过规则，都是可选项。
/// 性能与光谱上下同表、每个器件块上方重复表头、表尾有统计行这类表格会用到
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DataRules {
    /// 某一行出现这些文本之一（任意列，忽略大小写与首尾空白）→ 数据区到这一行为止
    pub stop_keywords: Vec<String>,
    /// 块内首格不是数值的行起，不算数据。适用于首格本身就是数据的表
    pub stop_at_non_numeric_first_cell: bool,
    /// 与表头行相同的行不算数据
    pub skip_repeated_header: bool,
}

/// 单位换算（上位方案 P7 预留的 `unit_scale`）：读出的数值乘以对应的系数，四个字段都可写，默认 1。
/// 在 `transforms` 之前做。LEData 的口径是 J = mA/cm²、亮度 = cd/m²、电压 = V、EQE = %
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UnitScale {
    #[serde(default = "unit")]
    pub u: f64,
    #[serde(default = "unit")]
    pub j: f64,
    #[serde(default = "unit")]
    pub luminance: f64,
    #[serde(default = "unit")]
    pub eqe: f64,
}

impl Default for UnitScale {
    /// 整个字段都不写：四个系数都是 1
    fn default() -> Self {
        Self { u: 1.0, j: 1.0, luminance: 1.0, eqe: 1.0 }
    }
}

fn unit() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PerformanceSpec {
    #[serde(default)]
    pub grid: GridSelect,
    pub layout: Layout,
    #[serde(default)]
    pub record_axis: RecordAxis,
    #[serde(default)]
    pub header: Header,
    #[serde(default)]
    pub data: DataRules,
    pub fields: Fields,
    /// 单位换算：读出的数值先乘它，再做 transforms
    #[serde(default)]
    pub unit_scale: UnitScale,
    #[serde(default)]
    pub transforms: Vec<Transform>,
    pub device_name: DeviceName,
    #[serde(default)]
    pub site_number: SiteNumber,
}

// ---------- 光谱 ----------

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Container {
    #[default]
    None,
    /// 同文件的其他网格，从 `from_index` 起
    SameFileGrids { from_index: usize },
    /// 与性能同在一张网格里，占从 (start_row, start_column) 起的右下角区域。
    /// 坐标按记录沿行的方向计（along_columns 时是转置后的坐标）
    SameGridRegion {
        #[serde(default)]
        start_row: usize,
        #[serde(default)]
        start_column: usize,
    },
    ExternalFile { reader: FileReader },
    /// 每个电压点一个独立的文本文件，文件名里带着电压（通配里的 `<u>`，或正则里的 `u` 组）；各文件按电压值对齐到器件的电压点上。
    /// 每个文件是一张"只有一个电压点"的光谱表，轴向与坐标的规则与 `external_file` 相同
    ExternalPerPoint { reader: FileReader },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    /// 按文件名主干的通配模式找
    NamePattern,
    /// 与数据文件同主干、扩展名不同的文件
    SameStem,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    #[default]
    SameDir,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Locate {
    pub strategy: Strategy,
    /// 文件名主干的通配模式；`{chip}`、`{stem}` 会被替换。与 `stem_regex` 二选一
    pub stem_glob: Option<String>,
    /// 文件名主干的名字规则（正则，整段匹配；`{chip}`、`{stem}` 按字面替换）。
    /// 逐点光谱用 `u` 组标出电压，例如 "P.*(?<u>[0-9.]+)V"
    pub stem_regex: Option<String>,
    /// 为空表示不限扩展名
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub scope: Scope,
}

impl Locate {
    /// `name_pattern` 定位的两条规则只能写一条、至少写一条；正则要编译得出来
    fn check(&self, path: &str) -> Result<(), ConfigError> {
        if self.stem_glob.is_some() == self.stem_regex.is_some() {
            return Err(format!("{path}：name_pattern 定位要给出文件名主干的通配模式 stem_glob 或正则 stem_regex，只能写一个"));
        }
        if let Some(rule) = &self.stem_regex {
            names::group_names(rule).map_err(|error| format!("{path}.stem_regex：正则表达式无法解析：{}", names::error_text(&error)))?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    /// 行 = 电压点、列 = 波长
    #[default]
    RowsVoltage,
    /// 行 = 波长、列 = 电压点
    RowsWavelength,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceSplitKind {
    /// 每个光谱网格（或文本的一节）是一个器件
    #[default]
    PerGrid,
    /// 每个器件占连续的若干行（行 = 电压点）
    PerRowGroup,
    /// 每个器件占连续的若干列（行 = 波长点）
    PerColumnGroup,
    /// 整张表就是一个器件
    Single,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupSize {
    Fixed(usize),
    /// 每组行数 = 器件的电压点数
    VoltagePoints,
}

impl<'de> Deserialize<'de> for GroupSize {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        number_or_name(deserializer, &[("voltage_points", GroupSize::VoltagePoints)], GroupSize::Fixed)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceSplit {
    #[serde(rename = "type")]
    pub kind: DeviceSplitKind,
    pub group_size: Option<GroupSize>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlignBy {
    /// 按顺序：第 i 个对第 i 个
    #[default]
    Order,
    /// 按电压值：各光谱的电压归到数值最接近的电压点上（目前只有逐点光谱文件用）
    ByUValue,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Align {
    /// 器件与光谱表怎么配对：不写或 `order`
    #[serde(default)]
    pub device: Option<AlignBy>,
    /// 光谱的电压点怎么对齐：不写或 `order` 是按顺序；`by_u_value` 只用于逐点光谱文件（不写也是它）
    #[serde(default)]
    pub voltage: Option<AlignBy>,
    /// 按电压值对齐时的容差（V）；不写时取相邻电压点最小间距的一半
    #[serde(default)]
    pub tolerance: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coordinate {
    pub axis_row: Option<usize>,
    pub axis_column: Option<usize>,
    /// 波长轴之后、第一个电压点之前要跳过的字段数
    #[serde(default)]
    pub skip_fields: usize,
    #[serde(default)]
    pub data_start_row: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowsEqual {
    DevicesTimesPoints,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WarnTexts {
    pub missing: Option<String>,
    pub mismatch: Option<String>,
    pub unreadable: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    #[serde(default)]
    pub rows_equal: Option<RowsEqual>,
    #[serde(default)]
    pub warnings: WarnTexts,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpectraSpec {
    #[serde(default)]
    pub container: Container,
    pub locate: Option<Locate>,
    #[serde(default)]
    pub axis: Axis,
    /// 表怎么切给各器件；不写时每个光谱网格（或文本的一节）是一个器件
    #[serde(default)]
    pub device_split: Option<DeviceSplit>,
    /// 只接受按顺序对齐；写出来是为了让配置显式。逐点光谱文件（`external_per_point`）按电压值对齐
    pub align: Option<Align>,
    #[serde(default)]
    pub coordinate: Coordinate,
    pub window: Option<Window>,
    pub check: Option<Check>,
}

impl SpectraSpec {
    /// 表怎么切给各器件
    pub fn split_kind(&self) -> DeviceSplitKind {
        self.device_split.as_ref().map_or(DeviceSplitKind::PerGrid, |split| split.kind)
    }

    /// 逐点光谱按电压值对齐的容差：配置给了就用配置的；否则取相邻电压点最小间距的一半，
    /// 不足 2 个点、或相邻电压点没有间距时等于要求相等（留 1e-6 的误差）
    pub fn point_tolerance(&self, u: &[f64]) -> f64 {
        if let Some(tolerance) = self.align.and_then(|align| align.tolerance) {
            return tolerance;
        }
        u.windows(2).map(|pair| (pair[0] - pair[1]).abs()).filter(|gap| *gap > 0.0).min_by(f64::total_cmp).map_or(1e-6, |gap| gap / 2.0)
    }
}

impl SpectraSpec {
    /// 找不到光谱文件时的告警文案
    pub fn missing_text(&self) -> &str {
        self.text_of(|w| w.missing.as_deref()).unwrap_or("光谱文件缺失")
    }

    /// 光谱文件存在但对不上时的告警文案
    pub fn mismatch_text(&self) -> &str {
        self.text_of(|w| w.mismatch.as_deref()).unwrap_or("光谱文件不匹配")
    }

    /// 光谱文件读不出来时的告警文案；没单独配置时与"缺失"同文案
    pub fn unreadable_text(&self) -> &str {
        self.text_of(|w| w.unreadable.as_deref().or(w.missing.as_deref())).unwrap_or("光谱文件缺失")
    }

    fn text_of<'a>(&'a self, pick: impl FnOnce(&'a WarnTexts) -> Option<&'a str>) -> Option<&'a str> {
        self.check.as_ref().and_then(|c| pick(&c.warnings))
    }
}

// ---------- 器件槽位与空器件 ----------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Count {
    Number(usize),
    /// 器件个数 = 性能数据切出的块数
    #[default]
    DeriveBlocks,
}

impl<'de> Deserialize<'de> for Count {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        number_or_name(deserializer, &[("derive_blocks", Count::DeriveBlocks)], Count::Number)
    }
}

/// 反序列化为"数字，或若干名字之一"
fn number_or_name<'de, D, T>(deserializer: D, names: &[(&'static str, T)], number: fn(usize) -> T) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Clone,
{
    struct NumberOrName<'a, T> {
        names: &'a [(&'static str, T)],
        number: fn(usize) -> T,
    }

    impl<'de, T: Clone> serde::de::Visitor<'de> for NumberOrName<'_, T> {
        type Value = T;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            let names: Vec<&str> = self.names.iter().map(|(name, _)| *name).collect();
            write!(formatter, "数字，或以下名字之一：{}", names.join(" / "))
        }

        fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<T, E> {
            usize::try_from(value).map(self.number).map_err(|_| E::custom("数值超出范围"))
        }

        fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<T, E> {
            match self.names.iter().find(|(name, _)| *name == value) {
                Some((_, item)) => Ok(item.clone()),
                None => Err(E::custom(format!("不认识的名字 {value:?}，可选：{}", self.names.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(" / ")))),
            }
        }
    }

    deserializer.deserialize_any(NumberOrName { names, number })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mapping {
    /// 槽位 = site 编号 − 1
    #[serde(rename = "site_minus_1")]
    SiteMinus1,
    #[default]
    Order,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tags {
    #[default]
    Letters,
    Numbers,
}

impl Tags {
    /// 第 index 个槽位（从 0 起）的标签
    pub fn render(&self, index: usize) -> String {
        match self {
            Tags::Letters => ops::slot_letters(index),
            Tags::Numbers => (index + 1).to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceSlots {
    pub count: Count,
    pub mapping: Mapping,
    pub tags: Tags,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmptyFilter {
    /// 没有"U > 0 且亮度 > 0"的点的器件不占槽位
    FilterNoValidPoint,
    /// 块不存在即无器件，存在的块一律保留
    #[default]
    AbsentByLayout,
}

// ---------- 预筛与变体 ----------

/// 格式识别用的廉价特征，只用于加速和消歧；真正的判定是解析成败
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Match {
    pub min_rows: Option<usize>,
    #[serde(default, deserialize_with = "one_or_many")]
    pub grid_width: Vec<usize>,
    /// 最后一个表头行里都要出现的文字（写一个字符串或数组）；不分大小写、忽略首尾空白
    #[serde(default, deserialize_with = "one_or_many_text")]
    pub header_text: Vec<String>,
}

impl Match {
    /// `header` 是按记录方向摆正后的最后一个表头行；配置的表头行不在表格里时为 None——
    /// 这时核对不了表头文字，留给后面"数据区"那一步去报原因
    pub fn check(&self, grid: &Grid, header: Option<&[Cell]>) -> Result<(), ConfigError> {
        if let Some(min) = self.min_rows {
            if grid.height() < min {
                return Err(format!("match.min_rows：表格只有 {} 行，少于要求的 {min} 行", grid.height()));
            }
        }
        if !self.grid_width.is_empty() && !self.grid_width.contains(&grid.width()) {
            return Err(format!("match.grid_width：表格宽度为 {} 列，不在要求的范围内", grid.width()));
        }
        if let Some(want) = self.missing_header_text(header) {
            return Err(format!("match.header_text：最后一个表头行里找不到 \"{want}\""));
        }
        Ok(())
    }

    /// 表头文字里第一个在表头行中找不到的；核对不了（表头行不在表格里）时为 None
    fn missing_header_text(&self, header: Option<&[Cell]>) -> Option<&str> {
        let cells = header?;
        self.header_text.iter().map(String::as_str).find(|want| {
            let want = want.trim().to_lowercase();
            !cells.iter().any(|cell| cell.as_text().is_some_and(|text| text.trim().to_lowercase().contains(&want)))
        })
    }

    /// 变体的触发条件；没写任何条件时恒成立
    pub fn holds(&self, grid: &Grid, header: Option<&[Cell]>) -> bool {
        self.check(grid, header).is_ok()
    }
}

/// 哪些文件归这份配置解析（文件名通配，不区分大小写）
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Files {
    /// 主数据文件的文件名通配
    pub include: Vec<String>,
    /// 从 include 里再排除的文件名通配：附属文件（例如独立的光谱文件）不当作主数据文件
    #[serde(default)]
    pub exclude: Vec<String>,
    /// 打开文件夹时连子目录一起找，几层就是几层（默认 0：只看打开的这一层）。
    /// 子目录里比这更深的数据文件不归这份配置
    #[serde(default)]
    pub depth: usize,
    /// 主数据文件文件名主干的名字规则（正则，整段匹配）。不符合的不算这份配置的文件——在读文件之前就筛掉；
    /// 命名的捕获组供片名、器件编号、器件名取用
    #[serde(default)]
    pub name: Option<String>,
    /// 目录名的名字规则（正则，整段匹配），用在数据文件所在的目录上
    #[serde(default)]
    pub dir_name: Option<String>,
}

impl Files {
    pub fn matches(&self, file_name: &str) -> bool {
        // Windows、macOS 的文件名不区分大小写，通配也照此办理
        let file_name = file_name.to_lowercase();
        self.include.iter().any(|pattern| ops::wildcard_match(&pattern.to_lowercase(), &file_name))
            && !self.exclude.iter().any(|pattern| ops::wildcard_match(&pattern.to_lowercase(), &file_name))
    }

    /// 这个文件归不归这份配置：文件名通配要匹配，`name` 规则（写了的话）也要匹配文件名主干。
    /// 目录解析筛候选文件时用（连同目录名规则，见 `engine::accepts`）；单文件解析挑配置只看通配与深度，
    /// 名字规则不符的记一条停点，让用户看得到原因
    pub fn accepts(&self, file_name: &str) -> bool {
        self.matches(file_name) && self.name.as_deref().is_none_or(|rule| names::matches(rule, &ops::file_stem(file_name)).is_some())
    }

    /// 每种写法对应的扩展名：最后一个通配符之后、以字面的 `.扩展名` 结尾的都算——`*.txt`、`PEQE.txt`、`export-*.dat`、`*Data,*.xlsx`。
    /// 结尾不是字面扩展名的（`*`、`data*`、`*.t?t`）不产生扩展名
    pub fn extensions(&self) -> impl Iterator<Item = &str> {
        self.include.iter().filter_map(|pattern| {
            let (head, tail) = pattern.split_at(pattern.rfind(['*', '?']).map_or(0, |at| at + 1));
            // 没有通配符时，开头就是点的（如 ".txt" 这样的隐藏文件名）不算扩展名
            let dot = tail.rfind('.').filter(|&at| at > 0 || !head.is_empty())?;
            let extension = &tail[dot + 1..];
            (!extension.is_empty() && !extension.contains(['*', '?'])).then_some(extension)
        })
    }
}

/// 变体能覆盖的字段，都是可选的补丁
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutPatch {
    pub band_width: Option<usize>,
    pub separator: Option<Separator>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldPatch {
    #[serde(default)]
    pub locator: Option<Locator>,
    pub u: FieldLoc,
    pub j: FieldLoc,
    pub luminance: FieldLoc,
    pub eqe: FieldLoc,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerformancePatch {
    pub layout: Option<LayoutPatch>,
    pub fields: Option<FieldPatch>,
    pub device_name: Option<DeviceName>,
    pub site_number: Option<SiteNumber>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoordinatePatch {
    pub axis_row: Option<usize>,
    pub axis_column: Option<usize>,
    pub skip_fields: Option<usize>,
    pub data_start_row: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpectraPatch {
    pub coordinate: Option<CoordinatePatch>,
    pub window: Option<Window>,
}

/// 顶层变体：命中 `when` 即覆盖下面给出的字段，只允许改这些键
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variant {
    #[serde(rename = "when")]
    pub when_: Match,
    pub device_kind: Option<DeviceKind>,
    pub performance: Option<PerformancePatch>,
    pub spectra: Option<SpectraPatch>,
}

/// 名称模板里只能用认识的占位符：三个固定占位符、`{site}`，加上名字规则里的命名组
fn check_template(path: &str, template: &str, known: &[&str]) -> Result<(), ConfigError> {
    match ops::unknown_placeholder(template, known) {
        Some(unknown) => Err(format!(
            "{path}：不认识的占位符 {unknown}（可用：{{text}} 来源文本、{{tag}} 槽位标签、{{chip}} 芯片名、{{site}} 器件编号，以及名字规则里的命名组）"
        )),
        None => Ok(()),
    }
}

/// 通配里 `<u>` 之外的占位符（如 `<device>`）：有就返回它
fn other_placeholder(pattern: &str) -> Option<&str> {
    let mut rest = pattern;
    while let Some(at) = rest.find('<') {
        let end = rest[at..].find('>')? + at;
        let found = &rest[at..=end];
        if found != "<u>" {
            return Some(found);
        }
        rest = &rest[end + 1..];
    }
    None
}

// ---------- 配置本体 ----------

/// 一份格式配置，对应一种表格格式
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormatConfig {
    pub name: String,
    /// 多份配置都适用时的尝试顺序，数值大的在前
    #[serde(default)]
    pub priority: i32,
    pub files: Files,
    pub reader: FileReader,
    #[serde(default, rename = "match")]
    pub matcher: Match,
    #[serde(default)]
    pub chip_name: ChipName,
    #[serde(default)]
    pub device_kind: DeviceKind,
    pub performance: PerformanceSpec,
    #[serde(default)]
    pub spectra: SpectraSpec,
    #[serde(default)]
    pub device_slots: DeviceSlots,
    #[serde(default)]
    pub empty_filter: EmptyFilter,
    #[serde(default)]
    pub variants: Vec<Variant>,
}

impl FormatConfig {
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let mut config: FormatConfig = serde_json::from_str(text).map_err(|e| format!("配置 JSON 无法解析：{e}"))?;
        // 配置名去首尾空白：清单、按名字选配置、重名判断都按去过的算
        config.name = config.name.trim().to_string();
        config.validate()?;
        Ok(config)
    }

    /// 目录名规则用在哪一级目录上：片名取自目录名时按它的 `up`，否则按器件名的 `up`，都没有就是所在目录
    pub fn dir_rule_up(&self) -> usize {
        self.chip_name.dir_up().filter(|_| !matches!(self.chip_name, ChipName::FileRule)).or(self.performance.device_name.up).unwrap_or(0)
    }

    /// 按表格特征命中第一条变体并覆盖对应字段，随后校验组合合法性。
    /// `header` 是第一个性能网格按记录方向摆正后的最后一个表头行（变体的 `when` 可以核对表头文字）
    pub fn resolve(&self, grid: &Grid, header: Option<&[Cell]>) -> Result<FormatConfig, ConfigError> {
        let mut config = self.clone();
        if let Some(variant) = self.variants.iter().find(|v| v.when_.holds(grid, header)) {
            if let Some(kind) = variant.device_kind {
                config.device_kind = kind;
            }
            if let Some(patch) = &variant.performance {
                if let Some(layout) = &patch.layout {
                    if let Some(band_width) = layout.band_width {
                        config.performance.layout.band_width = Some(band_width);
                    }
                    if let Some(separator) = &layout.separator {
                        config.performance.layout.separator = Some(separator.clone());
                    }
                }
                if let Some(fields) = &patch.fields {
                    config.performance.fields = Fields {
                        locator: fields.locator.unwrap_or(config.performance.fields.locator),
                        u: fields.u.clone(),
                        j: fields.j.clone(),
                        luminance: fields.luminance.clone(),
                        eqe: fields.eqe.clone(),
                    };
                }
                if let Some(device_name) = &patch.device_name {
                    config.performance.device_name = device_name.clone();
                }
                if let Some(site_number) = patch.site_number {
                    config.performance.site_number = site_number;
                }
            }
            if let Some(patch) = &variant.spectra {
                if let Some(coordinate) = patch.coordinate {
                    let target = &mut config.spectra.coordinate;
                    target.axis_row = coordinate.axis_row.or(target.axis_row);
                    target.axis_column = coordinate.axis_column.or(target.axis_column);
                    target.skip_fields = coordinate.skip_fields.unwrap_or(target.skip_fields);
                    target.data_start_row = coordinate.data_start_row.unwrap_or(target.data_start_row);
                }
                if let Some(window) = patch.window {
                    config.spectra.window = Some(window);
                }
            }
        }
        config.validate()?;
        Ok(config)
    }

    /// 器件名模板里可以用的占位符：三个固定占位符、`{site}`，加上两条名字规则里的命名组
    fn name_placeholders(&self) -> Vec<String> {
        let mut known: Vec<String> = ["text", "tag", "chip", "site"].iter().map(|name| (*name).to_string()).collect();
        for rule in [&self.files.name, &self.files.dir_name].into_iter().flatten() {
            known.extend(names::group_names(rule).unwrap_or_default());
        }
        known
    }

    /// 维度之间的组合合法性
    pub fn validate(&self) -> Result<(), ConfigError> {
        self.reader.check("reader")?;
        // 名字规则：写得出来才行（整段匹配的正则）
        for (path, rule) in [("files.name", &self.files.name), ("files.dir_name", &self.files.dir_name)] {
            if let Some(rule) = rule {
                names::group_names(rule).map_err(|error| format!("{path}：正则表达式无法解析：{}", names::error_text(&error)))?;
            }
        }
        // 片名、编号取自名字规则：规则要在，约定的那一组也要在
        let needs_rule = |path: &str, source: &str, rule: Option<&String>, field: &str, group: &str| -> Result<(), ConfigError> {
            match rule {
                Some(rule) if names::group_names(rule).is_ok_and(|groups| groups.iter().any(|name| name == group)) => Ok(()),
                _ => Err(format!("{path}：{source} 需要 files.{field} 的名字规则，且规则里要有叫 {group} 的捕获组（例如 (?<{group}>…)）")),
            }
        };
        match &self.chip_name {
            ChipName::FileRule => needs_rule("chip_name", "file_rule", self.files.name.as_ref(), "name", "chip")?,
            ChipName::DirRule { .. } => needs_rule("chip_name", "dir_rule", self.files.dir_name.as_ref(), "dir_name", "chip")?,
            _ => {}
        }
        match self.performance.site_number {
            SiteNumber::FileRule => needs_rule("performance.site_number", "file_rule", self.files.name.as_ref(), "name", "site")?,
            SiteNumber::DirRule => needs_rule("performance.site_number", "dir_rule", self.files.dir_name.as_ref(), "dir_name", "site")?,
            // 按编号落位时，编号从器件名的来源文字里取、名字来源却不去文字：一定取不到，配置加载时就拦下
            // （按顺序入位时编号用不上，这样的组合照旧允许）
            SiteNumber::RestChar { .. } | SiteNumber::RestNumber
                if self.performance.device_name.source == NameSource::Constant && self.device_slots.mapping == Mapping::SiteMinus1 =>
            {
                return Err("performance.site_number：rest_char / rest_number 从器件名的来源文字里取编号，device_name.source 不能是 constant（编号在文件名或目录名里时写 file_rule / dir_rule）".into());
            }
            _ => {}
        }
        let perf = &self.performance;
        match perf.layout.kind {
            LayoutKind::ColumnBands => {
                if perf.layout.band_width.unwrap_or(0) == 0 {
                    return Err("performance.layout.band_width：column_bands 布局必须指定大于 0 的列块宽度".into());
                }
            }
            LayoutKind::RowBands => {
                if perf.layout.separator.is_none() {
                    return Err("performance.layout.separator：row_bands 布局必须指定块分隔方式".into());
                }
            }
            // 整表或每个网格就是一个器件，不需要分隔参数
            LayoutKind::WholeGrid | LayoutKind::PerGrid => {}
        }
        let name = &perf.device_name;
        if name.strip_prefix.is_some() && name.strip_chars.is_some() {
            return Err("performance.device_name：strip_prefix 与 strip_chars 只能指定其中一个".into());
        }

        let same_file = matches!(self.spectra.container, Container::SameFileGrids { .. });
        // 每个网格一个器件：必须把全部网格都拿来解析，反之亦然
        let per_grid = perf.layout.kind == LayoutKind::PerGrid;
        if per_grid != (perf.grid == GridSelect::All) {
            return Err("performance.grid：layout = per_grid（每个网格一个器件）必须配 grid.select = all，反之亦然".into());
        }
        if per_grid && matches!(self.spectra.container, Container::SameFileGrids { .. }) {
            return Err("spectra.container：layout = per_grid 时每个网格都是器件，光谱不能再取自这些网格；请改用 same_grid_region（各器件网格里各带一块）或 external_file".into());
        }
        if name.source == NameSource::Constant && (name.strip_prefix.is_some() || name.strip_chars.is_some()) {
            return Err("performance.device_name：source = constant 不取数据，用不到 strip_prefix / strip_chars".into());
        }
        if name.up.is_some() && name.source != NameSource::DirName {
            return Err("performance.device_name.up：只有 source = dir_name 用得到 up（取哪一级目录的名字）".into());
        }
        if name.source == NameSource::PairedGridName && !same_file {
            return Err("performance.device_name.source：paired_grid_name 需要 spectra.container 为 same_file_grids（名字取自同文件里与器件配对的光谱网格）".into());
        }
        let placeholders = self.name_placeholders();
        let known: Vec<&str> = placeholders.iter().map(String::as_str).collect();
        if name.source == NameSource::PairedGridName {
            // 没有配对光谱网格的器件是正常情况（光谱缺失），必须给得出名字
            let fallback = name.fallback.as_deref().ok_or("performance.device_name.fallback：source 为 paired_grid_name 时必须给出 fallback，例如 \"{tag}@{chip}\"")?;
            check_template("performance.device_name.fallback", fallback, &known)?;
        } else if name.fallback.is_some() {
            return Err("performance.device_name.fallback：只有 source = paired_grid_name 用得到 fallback；其他来源拿不到文本说明表格不合该格式".into());
        }
        check_template("performance.device_name.template", &name.template, &known)?;
        // 字段的写法要与定位方式一致
        let by_header = matches!(perf.fields.u, FieldLoc::Header(_));
        let consistent = [&perf.fields.u, &perf.fields.j, &perf.fields.luminance, &perf.fields.eqe]
            .iter()
            .all(|field| matches!(field, FieldLoc::Header(_)) == by_header);
        let expected = match perf.fields.locator {
            Locator::ByIndex => "by_index 时四个字段都要写列号",
            Locator::HeaderText => "by_header_text 时四个字段都要写表头文字",
        };
        if !consistent || by_header != (perf.fields.locator == Locator::HeaderText) {
            return Err(format!("performance.fields：{expected}"));
        }
        if perf.fields.locator == Locator::HeaderText && perf.header.size == 0 {
            return Err("performance.header：by_header_text 需要至少一行表头（header.size 不能为 0）".into());
        }
        // 按列号取字段的配置自己证明不了"这个文件是这种格式"：必须有一样廉价特征
        // （取不到数值的单元格一律按 0 读，没有特征的话几乎任何表都能"读出来"）
        if perf.fields.locator == Locator::ByIndex && self.matcher.grid_width.is_empty() && self.matcher.header_text.is_empty() {
            return Err("match：按列号取字段（by_index）的配置必须写 grid_width 或 header_text，用来把别的格式的文件挡在格式识别这一步".into());
        }
        if !self.matcher.header_text.is_empty() && perf.header.size == 0 {
            return Err("performance.header：match.header_text 需要至少一行表头（header.size 不能为 0）".into());
        }
        let mut matchers = vec![("match.header_text".to_string(), &self.matcher)];
        matchers.extend(self.variants.iter().enumerate().map(|(index, variant)| (format!("variants[{index}].when.header_text"), &variant.when_)));
        for (path, matcher) in matchers {
            if matcher.header_text.iter().any(|text| text.trim().is_empty()) {
                return Err(format!("{path}：表头文字不能为空"));
            }
        }
        // 单位换算的系数：有限的正数
        for (field, factor) in [("u", perf.unit_scale.u), ("j", perf.unit_scale.j), ("luminance", perf.unit_scale.luminance), ("eqe", perf.unit_scale.eqe)] {
            if !(factor.is_finite() && factor > 0.0) {
                return Err(format!("performance.unit_scale.{field}：换算系数必须是有限的正数（写的是 {factor}）"));
            }
        }
        if self.device_slots.mapping == Mapping::SiteMinus1 && matches!(perf.site_number, SiteNumber::Order | SiteNumber::Unspecified) {
            return Err("device_slots.mapping：site_minus_1 需要 performance.site_number 给出编号（如 rest_char、rest_number、file_rule、dir_rule）".into());
        }

        let spectra = &self.spectra;
        match &spectra.container {
            Container::None => {}
            Container::SameFileGrids { .. } => {}
            Container::SameGridRegion { .. } => {
                // 每个网格一个器件时，各器件的光谱在各自网格的区域里
                let per_grid_layout = self.performance.layout.kind == LayoutKind::PerGrid;
                if (spectra.split_kind() == DeviceSplitKind::PerGrid) != per_grid_layout {
                    return Err("spectra.device_split：same_grid_region 容器——layout = per_grid（每个网格一个器件）时用 per_grid；否则整张区域装着全部器件，用 per_row_group、per_column_group 或 single".into());
                }
            }
            Container::ExternalFile { reader } => {
                if !matches!(reader, FileReader::Text(_)) {
                    return Err("spectra.container.reader：external_file 容器放的是文本文件（kind = text）".into());
                }
                reader.check("spectra.container.reader")?;
                let Some(locate) = &spectra.locate else {
                    return Err("spectra.locate：external_file 容器必须指定光谱文件的定位方式".into());
                };
                match locate.strategy {
                    Strategy::NamePattern => locate.check("spectra.locate")?,
                    Strategy::SameStem => {
                        if locate.extensions.is_empty() {
                            return Err("spectra.locate.extensions：same_stem 定位必须给出光谱文件的扩展名（否则和数据文件分不开）".into());
                        }
                    }
                }
                // 独立文件一节一个器件时，读取器得先把文件分节
                if spectra.split_kind() == DeviceSplitKind::PerGrid && matches!(reader, FileReader::Text(TextOptions { sections: Sections::None, .. })) {
                    return Err("spectra.container.reader.sections：光谱按 per_grid 切分（一节一个器件）时，读取器要能把文件分节，例如 { \"split\": \"blank_line\" }".into());
                }
            }
            Container::ExternalPerPoint { reader } => {
                if !matches!(reader, FileReader::Text(_)) {
                    return Err("spectra.container.reader：external_per_point 里放的是文本文件（kind = text）".into());
                }
                reader.check("spectra.container.reader")?;
                let Some(locate) = &spectra.locate else {
                    return Err("spectra.locate：external_per_point 容器必须指定光谱文件的定位方式".into());
                };
                if locate.strategy != Strategy::NamePattern {
                    return Err("spectra.locate.strategy：逐点光谱用 name_pattern 按文件名找，通配里用 <u>（或正则里用 (?<u>…)）标出电压".into());
                }
                locate.check("spectra.locate")?;
                // 通配写法：电压在 `<u>` 处
                if let Some(glob) = locate.stem_glob.as_deref() {
                    if !glob.contains("<u>") {
                        return Err("spectra.locate.stem_glob：逐点光谱要在通配里用 <u> 标出电压所在的数字，例如 \"P*<u>V\"".into());
                    }
                    if glob.matches("<u>").count() > 1 {
                        return Err("spectra.locate.stem_glob：<u> 只能出现一次".into());
                    }
                    if let Some(other) = other_placeholder(glob) {
                        return Err(format!("spectra.locate.stem_glob：不认识的占位符 {other}（目前只有 <u>，标出电压所在的数字）"));
                    }
                }
                // 正则写法：电压在 `u` 组里（命名组在正则里只能出现一次，不必再查）
                if let Some(rule) = locate.stem_regex.as_deref() {
                    if !names::group_names(rule).is_ok_and(|groups| groups.iter().any(|name| name == "u")) {
                        return Err("spectra.locate.stem_regex：逐点光谱要在正则里用 (?<u>…) 标出电压所在的数字，例如 \"P.*(?<u>[0-9.]+)V\"".into());
                    }
                }
                if self.performance.layout.kind != LayoutKind::WholeGrid {
                    return Err("spectra.container：external_per_point 目前只支持整张表一个器件（layout = whole_grid）的格式".into());
                }
                if spectra.device_split.is_some() {
                    return Err("spectra.device_split：逐点光谱的每个文件只是一个器件的一个电压点，用不到切分".into());
                }
                if spectra.check.as_ref().is_some_and(|check| check.rows_equal.is_some()) {
                    return Err("spectra.check.rows_equal：逐点光谱的每个文件只有一个电压点，用不到它".into());
                }
            }
        }
        // 对齐方式：只有逐点光谱按电压值对齐
        let per_point = matches!(spectra.container, Container::ExternalPerPoint { .. });
        if let Some(align) = &spectra.align {
            if align.device == Some(AlignBy::ByUValue) {
                return Err("spectra.align.device：器件只按顺序与光谱配对（order）".into());
            }
            match (per_point, align.voltage) {
                (true, Some(AlignBy::Order)) => return Err("spectra.align.voltage：逐点光谱按电压值对齐，写 by_u_value 或者不写".into()),
                (false, Some(AlignBy::ByUValue)) => return Err("spectra.align.voltage：by_u_value 只用于 external_per_point；其他容器按顺序对齐（order）".into()),
                _ => {}
            }
            if !per_point && align.tolerance.is_some() {
                return Err("spectra.align.tolerance：只有 external_per_point 用得到容差".into());
            }
            if align.tolerance.is_some_and(|tolerance| !(tolerance.is_finite() && tolerance > 0.0)) {
                return Err("spectra.align.tolerance：容差必须是有限的正数（单位是 V）".into());
            }
        }
        // 没有光谱的配置，下面的都不必写
        if !matches!(spectra.container, Container::None) {
            let kind = spectra.split_kind();
            // 轴向决定波长轴在哪一行或哪一列，也决定行代表什么
            match spectra.axis {
                Axis::RowsVoltage => {
                    if spectra.coordinate.axis_row.is_none() {
                        return Err("spectra.coordinate.axis_row：rows_voltage 轴向必须指定波长所在的行".into());
                    }
                    if kind == DeviceSplitKind::PerColumnGroup {
                        return Err("spectra.device_split：per_column_group 的行是波长点、列是电压点，需要 axis = rows_wavelength".into());
                    }
                }
                Axis::RowsWavelength => {
                    if spectra.coordinate.axis_column.is_none() {
                        return Err("spectra.coordinate.axis_column：rows_wavelength 轴向必须指定波长所在的列".into());
                    }
                    if kind == DeviceSplitKind::PerRowGroup {
                        return Err("spectra.device_split：per_row_group 的行是电压点，需要 axis = rows_voltage".into());
                    }
                }
            }
            let grouped = matches!(kind, DeviceSplitKind::PerRowGroup | DeviceSplitKind::PerColumnGroup);
            if grouped && spectra.device_split.as_ref().and_then(|split| split.group_size).is_none() {
                return Err("spectra.device_split.group_size：per_row_group / per_column_group 必须给出每个器件的点数（voltage_points 或数字）".into());
            }
        }
        if let Some(window) = spectra.window {
            if window.end < window.start {
                return Err("spectra.window：窗口终点不能小于起点".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Cell;

    /// 没写 `match` 的补一个列宽特征（按列号取字段的配置必须写 match，这条规则另有测试）
    fn parse(text: &str) -> Result<FormatConfig, ConfigError> {
        let matcher = if text.contains("\"match\"") { "" } else { ", \"match\": { \"grid_width\": 4 }" };
        FormatConfig::parse(&format!(
            "{{ \"name\": \"t\", \"files\": {{ \"include\": [\"*.csv\"] }}, \"reader\": {{ \"kind\": \"spreadsheet\" }}{matcher}, {} }}",
            text
        ))
    }

    fn grid(width: usize) -> Grid {
        Grid { name: None, rows: vec![vec![Cell::Empty; width]; 3] }
    }

    #[test]
    fn unknown_field_is_rejected_by_name() {
        let err = parse("\"perf\": {}").unwrap_err();
        assert!(err.contains("unknown field `perf`"), "{err}");
        assert!(err.contains("expected"), "{err}");
    }

    const FIELDS: &str = "\"fields\": { \"u\": 0, \"j\": 1, \"luminance\": 2, \"eqe\": 3 }";
    const NAME: &str = "\"device_name\": { \"source\": \"block_first_cell\", \"template\": \"{text}\" }";
    const ROW_BANDS: &str = "\"layout\": { \"type\": \"row_bands\" }";
    const ROW_BANDS_OK: &str = "\"layout\": { \"type\": \"row_bands\", \"separator\": { \"type\": \"blank_line\" } }";

    fn performance(parts: &[&str]) -> String {
        format!("\"performance\": {{ {} }}", parts.join(", "))
    }

    #[test]
    fn minimal_config_is_valid() {
        let text = performance(&[ROW_BANDS_OK, FIELDS, NAME]);
        assert!(parse(&text).is_ok(), "{text}");
        // 不写表头时默认 1 行表头
        let config = parse(&text).unwrap();
        assert_eq!((config.performance.header.offset, config.performance.header.size), (0, 1));
    }

    #[test]
    fn layout_requirements() {
        // 列块布局缺列块宽度
        let err = parse("\"performance\": { \"layout\": { \"type\": \"column_bands\" }, \"fields\": { \"u\": 0, \"j\": 1, \"luminance\": 2, \"eqe\": 3 }, \"device_name\": { \"source\": \"block_first_cell\", \"template\": \"{text}\" } }").unwrap_err();
        assert!(err.starts_with("performance.layout.band_width"), "{err}");
        // 行块布局缺分隔方式
        let err = parse(&performance(&[ROW_BANDS, FIELDS, NAME])).unwrap_err();
        assert!(err.starts_with("performance.layout.separator"), "{err}");
    }

    #[test]
    fn strip_options_are_exclusive() {
        let name = "\"device_name\": { \"source\": \"block_first_cell\", \"strip_prefix\": \"D\", \"strip_chars\": 1, \"template\": \"{text}\" }";
        let err = parse(&performance(&[ROW_BANDS_OK, FIELDS, name])).unwrap_err();
        assert!(err.starts_with("performance.device_name"), "{err}");
    }

    /// `up` 只给 dir_name 用：取数据文件上第几级目录的名字
    #[test]
    fn device_name_up_is_only_for_dir_name() {
        let name = "\"device_name\": { \"source\": \"dir_name\", \"up\": 1, \"template\": \"{text}@{chip}\" }";
        assert_eq!(parse(&performance(&[ROW_BANDS_OK, FIELDS, name])).unwrap().performance.device_name.up, Some(1));
        let stray = "\"device_name\": { \"source\": \"file_stem\", \"up\": 1, \"template\": \"{text}@{chip}\" }";
        let err = parse(&performance(&[ROW_BANDS_OK, FIELDS, stray])).unwrap_err();
        assert!(err.starts_with("performance.device_name.up"), "{err}");
    }

    #[test]
    fn site_mapping_needs_site_numbers() {
        let slots = "\"device_slots\": { \"count\": 4, \"mapping\": \"site_minus_1\", \"tags\": \"letters\" }";
        let err = parse(&format!("{}, {slots}", performance(&[ROW_BANDS_OK, FIELDS, NAME]))).unwrap_err();
        assert!(err.starts_with("device_slots.mapping"), "{err}");
    }

    #[test]
    fn paired_grid_name_needs_same_file_and_fallback() {
        let paired = "\"device_name\": { \"source\": \"paired_grid_name\", \"strip_chars\": 4, \"template\": \"{text}@{chip}\" }";
        // 容器不是 same_file_grids：没有可配对的光谱网格
        let err = parse(&performance(&[ROW_BANDS_OK, FIELDS, paired])).unwrap_err();
        assert!(err.starts_with("performance.device_name.source"), "{err}");
        // 容器对了但没给 fallback
        let same_file = "\"spectra\": { \"container\": { \"kind\": \"same_file_grids\", \"from_index\": 1 }, \"axis\": \"rows_wavelength\", \"coordinate\": { \"axis_column\": 0 } }";
        let err = parse(&format!("{}, {same_file}", performance(&[ROW_BANDS_OK, FIELDS, paired]))).unwrap_err();
        assert!(err.starts_with("performance.device_name.fallback"), "{err}");
        // 都给齐：合法
        let with_fallback = "\"device_name\": { \"source\": \"paired_grid_name\", \"strip_chars\": 4, \"template\": \"{text}@{chip}\", \"fallback\": \"{tag}@{chip}\" }";
        assert!(parse(&format!("{}, {same_file}", performance(&[ROW_BANDS_OK, FIELDS, with_fallback]))).is_ok());
        // block_first_cell 用不到 fallback
        let stray = "\"device_name\": { \"source\": \"block_first_cell\", \"template\": \"{text}\", \"fallback\": \"{tag}\" }";
        let err = parse(&performance(&[ROW_BANDS_OK, FIELDS, stray])).unwrap_err();
        assert!(err.starts_with("performance.device_name.fallback"), "{err}");
    }

    #[test]
    fn name_template_placeholders_are_checked() {
        // 不认识的占位符拦下
        let name = "\"device_name\": { \"source\": \"block_first_cell\", \"template\": \"D{text}@{slot}\" }";
        let err = parse(&performance(&[ROW_BANDS_OK, FIELDS, name])).unwrap_err();
        assert!(err.starts_with("performance.device_name.template") && err.contains("{slot}"), "{err}");
        // {site} 是固定占位符
        let with_site = "\"device_name\": { \"source\": \"block_first_cell\", \"template\": \"D{text}-{site}\" }";
        assert!(parse(&performance(&[ROW_BANDS_OK, FIELDS, with_site])).is_ok());
        // 名字规则里的命名组可以用；规则里没有的不行
        let with_rule = |rule: &str, template: &str| {
            let name = format!("\"device_name\": {{ \"source\": \"constant\", \"template\": \"{template}\" }}");
            FormatConfig::parse(&format!(
                "{{ \"name\": \"t\", \"files\": {{ \"include\": [\"*.csv\"], \"name\": \"{rule}\" }}, \"reader\": {{ \"kind\": \"spreadsheet\" }}, \"match\": {{ \"grid_width\": 4 }}, \"performance\": {{ {ROW_BANDS_OK}, {FIELDS}, {name} }} }}"
            ))
        };
        assert!(with_rule("(?<chip>.+)-(?<date>[0-9]+)", "{chip} {date}").is_ok());
        let err = with_rule("(?<chip>.+)", "{date}").unwrap_err();
        assert!(err.starts_with("performance.device_name.template") && err.contains("{date}"), "{err}");
    }

    #[test]
    fn name_rules_must_compile() {
        for (field, bad) in [("name", "(?<chip>.+"), ("dir_name", "A(")] {
            let text = format!("{{ \"name\": \"t\", \"files\": {{ \"include\": [\"*.csv\"], \"{field}\": \"{bad}\" }}, \"reader\": {{ \"kind\": \"spreadsheet\" }}, \"match\": {{ \"grid_width\": 4 }}, {} }}", performance(&[ROW_BANDS_OK, FIELDS, NAME]));
            let err = FormatConfig::parse(&text).unwrap_err();
            assert!(err.starts_with(&format!("files.{field}：正则表达式无法解析：regex parse error")), "{err}");
            assert!(!err.contains('\n'), "{err}");
            // 整段匹配的写法（带 ^ $）也合法
            let good = text.replace(bad, "^(?<chip>.+)$");
            assert!(FormatConfig::parse(&good).is_ok());
        }
    }

    #[test]
    fn count_is_number_or_derive_blocks() {
        let slots = "\"device_slots\": { \"count\": \"derive_blocks\", \"mapping\": \"order\", \"tags\": \"letters\" }";
        let config = parse(&format!("{}, {slots}", performance(&[ROW_BANDS_OK, FIELDS, NAME]))).unwrap();
        assert_eq!(config.device_slots.count, Count::DeriveBlocks);
        assert_eq!((config.device_slots.tags.render(0), config.device_slots.tags.render(7)), ("A".to_string(), "H".to_string()));
        // 器件清单不再取自光谱网格
        let paired = "\"device_slots\": { \"count\": \"paired_grids\", \"mapping\": \"order\", \"tags\": \"letters\" }";
        let err = parse(&format!("{}, {paired}", performance(&[ROW_BANDS_OK, FIELDS, NAME]))).unwrap_err();
        assert!(err.contains("paired_grids"), "{err}");
    }

    #[test]
    fn external_spectra_requirements() {
        let base = performance(&[ROW_BANDS_OK, FIELDS, NAME]);
        let external = "\"spectra\": { \"container\": { \"kind\": \"external_file\", \"reader\": { \"kind\": \"text\", \"delimiter\": \",\" } } }";
        let err = parse(&format!("{base}, {external}")).unwrap_err();
        assert!(err.starts_with("spectra.locate"), "{err}");
        // 外部光谱文件：给定了定位方式；`split` 是器件切分，`reader` 是文本读取器的其余参数
        let spectra = |split: &str, reader: &str| {
            format!("\"spectra\": {{ \"container\": {{ \"kind\": \"external_file\", \"reader\": {{ \"kind\": \"text\", {reader} }} }}, \"locate\": {{ \"strategy\": \"name_pattern\", \"stem_glob\": \"{{stem}}_spc\" }}, \"device_split\": {{ \"type\": \"{split}\" }}, \"coordinate\": {{ \"axis_row\": 0 }} }}")
        };
        // 一节一个器件（per_grid）：读取器要能分节；整份一张表则不必
        let err = parse(&format!("{}, {}", base, spectra("per_grid", "\"delimiter\": \",\""))).unwrap_err();
        assert!(err.starts_with("spectra.container.reader.sections"), "{err}");
        assert!(err.contains("per_grid"), "{err}");
        let sectioned = spectra("per_grid", "\"delimiter\": \",\", \"sections\": { \"split\": \"blank_line\" }");
        assert!(parse(&format!("{base}, {sectioned}")).is_ok());
        let single = spectra("single", "\"delimiter\": \",\"");
        assert!(parse(&format!("{base}, {single}")).is_ok());
        // 文本读取器参数：分列方式不能为空；小数逗号与千分位逗号冲突
        let empty = spectra("single", "\"delimiter\": \"\"");
        let err = parse(&format!("{base}, {empty}")).unwrap_err();
        assert!(err.starts_with("spectra.container.reader.delimiter"), "{err}");
        let numbers = "\"reader\": { \"kind\": \"text\", \"delimiter\": \";\", \"numbers\": { \"decimal_comma\": true, \"thousands_separator\": \",\" } }";
        let whole = format!("{{ \"name\": \"t\", \"files\": {{ \"include\": [\"*.csv\"] }}, {numbers}, {base} }}");
        let err = FormatConfig::parse(&whole).unwrap_err();
        assert!(err.starts_with("reader.numbers"), "{err}");
    }

    #[test]
    fn spectra_axis_and_split_must_agree() {
        let base = performance(&[ROW_BANDS_OK, FIELDS, NAME]);
        let same_file = "\"spectra\": { \"container\": { \"kind\": \"same_file_grids\", \"from_index\": 1 }, ";
        let full = |tail: &str| format!("{base}, {same_file}{tail}");
        // 行 = 电压点：必须指明波长所在的行
        let err = parse(&full("\"axis\": \"rows_voltage\", \"device_split\": { \"type\": \"per_grid\" }, \"coordinate\": {} }")).unwrap_err();
        assert!(err.starts_with("spectra.coordinate.axis_row"), "{err}");
        // 行 = 波长点：必须指明波长所在的列
        let err = parse(&full("\"axis\": \"rows_wavelength\", \"device_split\": { \"type\": \"per_grid\" }, \"coordinate\": {} }")).unwrap_err();
        assert!(err.starts_with("spectra.coordinate.axis_column"), "{err}");
        // 按列分组的前提是行 = 波长点
        let err = parse(&full("\"axis\": \"rows_voltage\", \"device_split\": { \"type\": \"per_column_group\", \"group_size\": 3 }, \"coordinate\": { \"axis_row\": 0 } }")).unwrap_err();
        assert!(err.starts_with("spectra.device_split"), "{err}");
        // 分组必须给出每个器件的点数
        let err = parse(&full("\"axis\": \"rows_voltage\", \"device_split\": { \"type\": \"per_row_group\" }, \"coordinate\": { \"axis_row\": 0 } }")).unwrap_err();
        assert!(err.starts_with("spectra.device_split.group_size"), "{err}");
        // 两种轴向都可用
        assert!(parse(&full("\"axis\": \"rows_voltage\", \"device_split\": { \"type\": \"single\" }, \"coordinate\": { \"axis_row\": 0 } }")).is_ok());
        assert!(parse(&full("\"axis\": \"rows_wavelength\", \"device_split\": { \"type\": \"single\" }, \"coordinate\": { \"axis_column\": 0 } }")).is_ok());
    }

    #[test]
    fn per_grid_and_whole_grid_rules() {
        let per_grid = "\"performance\": { \"grid\": { \"select\": \"all\" }, \"layout\": { \"type\": \"per_grid\" }, \"fields\": { \"u\": 0, \"j\": 1, \"luminance\": 2, \"eqe\": 3 }, \"device_name\": { \"source\": \"own_grid_name\", \"template\": \"{text}\" } }";
        assert!(parse(per_grid).is_ok());
        // 每个网格一个器件，就必须解析全部网格
        let by_index = per_grid.replace("\"select\": \"all\"", "\"select\": \"by_index\", \"index\": 0");
        let err = parse(&by_index).unwrap_err();
        assert!(err.starts_with("performance.grid"), "{err}");
        // 光谱不能再取自这些网格
        let spectra = ", \"spectra\": { \"container\": { \"kind\": \"same_file_grids\", \"from_index\": 1 }, \"axis\": \"rows_wavelength\", \"device_split\": { \"type\": \"per_grid\" }, \"coordinate\": { \"axis_column\": 0 } }";
        let err = parse(&format!("{per_grid}{spectra}")).unwrap_err();
        assert!(err.starts_with("spectra.container"), "{err}");
        // constant 不取数据，用不到 strip
        let constant = "\"performance\": { \"layout\": { \"type\": \"whole_grid\" }, \"fields\": { \"u\": 0, \"j\": 1, \"luminance\": 2, \"eqe\": 3 }, \"device_name\": { \"source\": \"constant\", \"strip_chars\": 1, \"template\": \"{tag}\" } }";
        let err = parse(constant).unwrap_err();
        assert!(err.starts_with("performance.device_name"), "{err}");
        assert!(parse(&constant.replace(", \"strip_chars\": 1", "")).is_ok());
    }

    /// 逐点光谱文件（`external_per_point`）：按文件名找、通配里有且只有一个 `<u>`、一个文件一个器件；
    /// 在它这里没有意义的字段写了报错；对齐方式与容差的规则
    #[test]
    fn per_point_spectra_requirements() {
        let whole = "\"performance\": { \"layout\": { \"type\": \"whole_grid\" }, \"fields\": { \"u\": 0, \"j\": 1, \"luminance\": 2, \"eqe\": 3 }, \"device_name\": { \"source\": \"constant\", \"template\": \"{tag}\" } }";
        let container = "\"container\": { \"kind\": \"external_per_point\", \"reader\": { \"kind\": \"text\", \"delimiter\": \",\" } }";
        let spectra = |tail: &str| format!("{whole}, \"spectra\": {{ {container}{tail} }}");
        let located = ", \"locate\": { \"strategy\": \"name_pattern\", \"stem_glob\": \"P*<u>V\" }";
        let valid = format!("{located}, \"axis\": \"rows_wavelength\", \"coordinate\": {{ \"axis_column\": 0 }}");
        let config = parse(&spectra(&valid)).unwrap();
        assert!(config.spectra.align.is_none() && config.spectra.device_split.is_none());

        // 必须给 locate；定位方式只能是按文件名
        let err = parse(&spectra("")).unwrap_err();
        assert!(err.starts_with("spectra.locate"), "{err}");
        let same_stem = ", \"locate\": { \"strategy\": \"same_stem\", \"extensions\": [\"txt\"] }";
        let err = parse(&spectra(same_stem)).unwrap_err();
        assert!(err.starts_with("spectra.locate.strategy"), "{err}");
        // 通配里要有 <u>、只能有一个，别的 <…> 不认识
        for (glob, why) in [("\"{stem}_spc\"", "用 <u> 标出电压"), ("\"P<u>V<u>\"", "只能出现一次"), ("\"P*<device><u>V\"", "不认识的占位符 <device>")] {
            let err = parse(&spectra(&valid.replace("\"P*<u>V\"", glob))).unwrap_err();
            assert!(err.starts_with("spectra.locate.stem_glob") && err.contains(why), "{glob} -> {err}");
        }
        // 正则写法：电压在 u 组里，规则要编译得出来
        let by_regex = valid.replace(located, ", \"locate\": { \"strategy\": \"name_pattern\", \"stem_regex\": \"P ?(?<u>[0-9.]+)V\" }");
        assert_eq!(parse(&spectra(&by_regex)).unwrap().spectra.locate.unwrap().stem_regex.as_deref(), Some("P ?(?<u>[0-9.]+)V"));
        for (rule, why) in [("\"P.*[0-9.]+V\"", "逐点光谱要在正则里用 (?<u>…)"), ("\"P(?<u>\"", "正则表达式无法解析")] {
            let err = parse(&spectra(&by_regex.replace("\"P ?(?<u>[0-9.]+)V\"", rule))).unwrap_err();
            assert!(err.starts_with("spectra.locate.stem_regex") && err.contains(why), "{rule} -> {err}");
        }
        // 通配与正则只能写一个、至少写一个
        for locate in [
            ", \"locate\": { \"strategy\": \"name_pattern\", \"stem_glob\": \"P*<u>V\", \"stem_regex\": \"P ?(?<u>[0-9.]+)V\" }",
            ", \"locate\": { \"strategy\": \"name_pattern\" }",
        ] {
            let err = parse(&spectra(&valid.replace(located, locate))).unwrap_err();
            assert!(err.starts_with("spectra.locate：") && err.contains("只能写一个"), "{locate} -> {err}");
        }
        // 只能是文本读取器
        let err = parse(&spectra(&valid).replace("\"kind\": \"text\", \"delimiter\": \",\"", "\"kind\": \"spreadsheet\"")).unwrap_err();
        assert!(err.starts_with("spectra.container.reader"), "{err}");
        // 只支持一个文件一个器件的性能布局
        let err = parse(&spectra(&valid).replace("\"layout\": { \"type\": \"whole_grid\" }", ROW_BANDS_OK)).unwrap_err();
        assert!(err.starts_with("spectra.container"), "{err}");
        // 轴向与坐标的要求与 external_file 相同
        let err = parse(&spectra(located)).unwrap_err();
        assert!(err.starts_with("spectra.coordinate.axis_row"), "{err}");
        // 在它这里没有意义的字段：切分、行数核对、按顺序对齐
        for (extra, path) in [
            (", \"device_split\": { \"type\": \"single\" }", "spectra.device_split"),
            (", \"check\": { \"rows_equal\": \"devices_times_points\" }", "spectra.check.rows_equal"),
            (", \"align\": { \"voltage\": \"order\" }", "spectra.align.voltage"),
        ] {
            let err = parse(&spectra(&format!("{valid}{extra}"))).unwrap_err();
            assert!(err.starts_with(path), "{extra} -> {err}");
        }
        // 按电压值对齐可以显式写出来；容差不写时取相邻电压点最小间距的一半
        let config = parse(&spectra(&format!("{valid}, \"align\": {{ \"voltage\": \"by_u_value\" }}"))).unwrap();
        assert_eq!(config.spectra.point_tolerance(&[0.0, 1.0, 3.0]), 0.5);
        // 不足 2 个点、或相邻电压点没有间距：等于要求相等
        assert_eq!(config.spectra.point_tolerance(&[1.0]), 1e-6);
        assert_eq!(config.spectra.point_tolerance(&[1.0, 1.0]), 1e-6);
        let config = parse(&spectra(&format!("{valid}, \"align\": {{ \"tolerance\": 0.05 }}"))).unwrap();
        assert_eq!(config.spectra.point_tolerance(&[]), 0.05);
        for tolerance in ["0", "-1"] {
            let err = parse(&spectra(&format!("{valid}, \"align\": {{ \"tolerance\": {tolerance} }}"))).unwrap_err();
            assert!(err.starts_with("spectra.align.tolerance"), "{tolerance} -> {err}");
        }
        // 器件只按顺序与光谱配对
        let err = parse(&spectra(&format!("{valid}, \"align\": {{ \"device\": \"by_u_value\" }}"))).unwrap_err();
        assert!(err.starts_with("spectra.align.device"), "{err}");

        // 别的容器：不能按电压值对齐，也用不到容差
        let external = "\"spectra\": { \"container\": { \"kind\": \"external_file\", \"reader\": { \"kind\": \"text\", \"delimiter\": \",\" } }, \"locate\": { \"strategy\": \"name_pattern\", \"stem_glob\": \"{stem}_spc\" }, \"device_split\": { \"type\": \"single\" }, \"coordinate\": { \"axis_row\": 0 }, \"align\": { ALIGN } }";
        let err = parse(&format!("{whole}, {}", external.replace("ALIGN", "\"voltage\": \"by_u_value\""))).unwrap_err();
        assert!(err.starts_with("spectra.align.voltage"), "{err}");
        let err = parse(&format!("{whole}, {}", external.replace("ALIGN", "\"tolerance\": 0.1"))).unwrap_err();
        assert!(err.starts_with("spectra.align.tolerance"), "{err}");
        assert!(parse(&format!("{whole}, {}", external.replace("ALIGN", "\"device\": \"order\", \"voltage\": \"order\""))).is_ok());
    }

    #[test]
    fn fields_must_match_the_locator() {
        // by_header_text 下混写了列号
        let mixed = "\"fields\": { \"locator\": \"by_header_text\", \"u\": \"V\", \"j\": 1, \"luminance\": 2, \"eqe\": 3 }";
        let err = parse(&performance(&[ROW_BANDS_OK, mixed, NAME])).unwrap_err();
        assert!(err.starts_with("performance.fields"), "{err}");
        // 全写表头文字，但没有表头行可找
        let by_header = "\"fields\": { \"locator\": \"by_header_text\", \"u\": \"V\", \"j\": \"J\", \"luminance\": \"L\", \"eqe\": \"E\" }";
        let no_header = "\"performance\": { \"layout\": { \"type\": \"row_bands\", \"separator\": { \"type\": \"blank_line\" } }, \"header\": { \"size\": 0 }";
        let err = parse(&format!("{no_header}, {by_header}, {NAME} }}")).unwrap_err();
        assert!(err.starts_with("performance.header"), "{err}");
        assert!(parse(&performance(&[ROW_BANDS_OK, by_header, NAME])).is_ok());
        // same_stem 必须给出扩展名
        let same_stem = "\"spectra\": { \"container\": { \"kind\": \"external_file\", \"reader\": { \"kind\": \"text\", \"delimiter\": \",\" } }, \"locate\": { \"strategy\": \"same_stem\" }, \"axis\": \"rows_voltage\", \"device_split\": { \"type\": \"single\" }, \"coordinate\": { \"axis_row\": 0 } }";
        let err = parse(&format!("{}, {same_stem}", performance(&[ROW_BANDS_OK, FIELDS, NAME]))).unwrap_err();
        assert!(err.starts_with("spectra.locate.extensions"), "{err}");
        assert!(parse(&format!("{}, {same_stem}", performance(&[ROW_BANDS_OK, FIELDS, NAME])).replace("\"strategy\": \"same_stem\"", "\"strategy\": \"same_stem\", \"extensions\": [\"csv\"]")).is_ok());
    }

    /// 按列号取字段的配置必须写 match（`grid_width` 或 `header_text`）；按表头文字取字段的不必。
    /// `header_text` 可以是一个字符串或数组，文字不能为空，配置要有表头行；变体的 `when` 同样可以核对表头文字
    #[test]
    fn by_index_fields_need_a_match_feature() {
        let by_header = "\"fields\": { \"locator\": \"by_header_text\", \"u\": \"V\", \"j\": \"J\", \"luminance\": \"L\", \"eqe\": \"E\" }";
        let config = |matcher: &str, parts: &[&str]| {
            format!("{{ \"name\": \"t\", \"files\": {{ \"include\": [\"*.csv\"] }}, \"reader\": {{ \"kind\": \"spreadsheet\" }}{matcher}, {} }}", performance(parts))
        };
        // 不写 match，或只写行数：行数多少都证明不了是这种格式
        for matcher in ["", ", \"match\": { \"min_rows\": 2 }"] {
            let err = FormatConfig::parse(&config(matcher, &[ROW_BANDS_OK, FIELDS, NAME])).unwrap_err();
            assert!(err.starts_with("match："), "{matcher} -> {err}");
        }
        assert!(FormatConfig::parse(&config(", \"match\": { \"grid_width\": 4 }", &[ROW_BANDS_OK, FIELDS, NAME])).is_ok());
        assert!(FormatConfig::parse(&config("", &[ROW_BANDS_OK, by_header, NAME])).is_ok());

        let header_match = ", \"match\": { \"header_text\": \"Voltage\" }";
        assert!(FormatConfig::parse(&config(header_match, &[ROW_BANDS_OK, FIELDS, NAME])).is_ok());
        let many = FormatConfig::parse(&config(", \"match\": { \"header_text\": [\"Voltage\", \"EQE\"] }", &[ROW_BANDS_OK, FIELDS, NAME])).unwrap();
        assert_eq!(many.matcher.header_text, ["Voltage", "EQE"]);
        let err = FormatConfig::parse(&config(", \"match\": { \"header_text\": [\"Voltage\", \" \"] }", &[ROW_BANDS_OK, FIELDS, NAME])).unwrap_err();
        assert!(err.starts_with("match.header_text：表头文字不能为空"), "{err}");
        let err = FormatConfig::parse(&config(header_match, &[ROW_BANDS_OK, FIELDS, NAME, "\"header\": { \"size\": 0 }"])).unwrap_err();
        assert!(err.starts_with("performance.header：match.header_text"), "{err}");
        let variant = ", \"variants\": [ { \"when\": { \"header_text\": \" \" }, \"device_kind\": \"infrared\" } ]";
        let err = FormatConfig::parse(&format!("{}{variant}}}", config("", &[ROW_BANDS_OK, by_header, NAME]).trim_end_matches('}'))).unwrap_err();
        assert!(err.starts_with("variants[0].when.header_text"), "{err}");

        // 表头预筛：最后一个表头行里这些文字都要出现（不分大小写、忽略首尾空白）
        let row = |texts: &[&str]| texts.iter().map(|text| Cell::Text((*text).to_string())).collect::<Vec<_>>();
        let matcher = Match { min_rows: None, grid_width: Vec::new(), header_text: vec![" volt ".into(), "eqe".into()] };
        assert!(matcher.check(&grid(4), Some(&row(&["Site", "VOLT(V)", "EQE(%)", "x"]))).is_ok());
        let err = matcher.check(&grid(4), Some(&row(&["Site", "VOLT(V)", "J", "x"]))).unwrap_err();
        assert_eq!(err, "match.header_text：最后一个表头行里找不到 \"eqe\"");
        // 表头行不在表格里时核对不了：不在这一步报，留给"数据区"那一步
        assert!(matcher.check(&grid(4), None).is_ok());
        // 与 grid_width 并用：都满足才通过，列宽在前
        let both = Match { grid_width: vec![8], ..matcher };
        let err = both.check(&grid(4), Some(&row(&["Site", "VOLT(V)", "EQE(%)", "x"]))).unwrap_err();
        assert!(err.starts_with("match.grid_width"), "{err}");
        assert!(both.check(&grid(8), Some(&row(&["Site", "VOLT(V)", "EQE(%)", "x"]))).is_ok());

        // 变体的 when 核对表头文字：命中才覆盖
        let text = format!("{}{variant}}}", config(", \"match\": { \"grid_width\": 4 }", &[ROW_BANDS_OK, FIELDS, NAME]).trim_end_matches('}'))
            .replace("\" \"", "\"Luminance\"");
        let config = FormatConfig::parse(&text).unwrap();
        let luminance = config.resolve(&grid(4), Some(&row(&["Site", "VOLT(V)", "Luminance(cd/m2)", "x"]))).unwrap();
        assert_eq!(luminance.device_kind, DeviceKind::Infrared);
        let plain = config.resolve(&grid(4), Some(&row(&["Site", "VOLT(V)", "EQE(%)", "x"]))).unwrap();
        assert_eq!(plain.device_kind, DeviceKind::Visible);
    }

    /// 以字面的 `.扩展名` 结尾的写法都产生扩展名（打开对话框的文件类型由此生成）；其余不产生
    #[test]
    fn extensions_come_from_literal_suffixes() {
        let of = |include: &[&str]| {
            let files = Files { include: include.iter().map(|pattern| pattern.to_string()).collect(), exclude: Vec::new(), depth: 0, name: None, dir_name: None };
            files.extensions().map(str::to_string).collect::<Vec<_>>()
        };
        assert_eq!(of(&["*.xlsx", "PEQE.txt", "export-*.dat", "*Data,*.xlsx", "RESULT.XLSX", "a?b.csv"]), ["xlsx", "txt", "dat", "xlsx", "XLSX", "csv"]);
        assert_eq!(of(&["*", "data*", "*.t?t", "*.", ".txt"]), Vec::<String>::new());
        // 多个点：最后一个点之后
        assert_eq!(of(&["*.tar.gz"]), ["gz"]);
        assert!(of(&[]).is_empty());
    }

    /// 配置名的首尾空白不算数
    #[test]
    fn config_name_is_trimmed() {
        let full = format!(
            "{{ \"name\": \" x \", \"files\": {{ \"include\": [\"*.csv\"] }}, \"reader\": {{ \"kind\": \"spreadsheet\" }}, \"match\": {{ \"grid_width\": 4 }}, {} }}",
            performance(&[ROW_BANDS_OK, FIELDS, NAME])
        );
        assert_eq!(FormatConfig::parse(&full).unwrap().name, "x");
    }

    /// 单位换算的系数必须是有限的正数；不写的字段是 1
    #[test]
    fn unit_scale_must_be_finite_and_positive() {
        let with = |scale: &str| performance(&[ROW_BANDS_OK, FIELDS, NAME, &format!("\"unit_scale\": {scale}")]);
        let config = parse(&with(r#"{ "j": 1000 }"#)).unwrap();
        assert_eq!((config.performance.unit_scale.j, config.performance.unit_scale.eqe), (1000.0, 1.0));
        // 什么都不写：都是 1
        assert_eq!(parse(&performance(&[ROW_BANDS_OK, FIELDS, NAME])).unwrap().performance.unit_scale, UnitScale { u: 1.0, j: 1.0, luminance: 1.0, eqe: 1.0 });
        for bad in ["{ \"j\": 0 }", "{ \"eqe\": -100 }"] {
            let err = parse(&with(bad)).unwrap_err();
            assert!(err.starts_with("performance.unit_scale."), "{bad} -> {err}");
        }
        let err = parse(&with(r#"{ "power": 2 }"#)).unwrap_err();
        assert!(err.contains("unknown field `power`"), "{err}");
    }

    #[test]
    fn builtin_configs_are_valid_and_resolve_variants() {
        // 内置配置是随安装包走的数据文件：仓库里在 src-tauri/resources/builtin-configs/
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../src-tauri/resources/builtin-configs"));
        let set = crate::catalog::load_from(Some(dir), None);
        assert!(set.problems.is_empty(), "{:?}", set.problems);
        assert_eq!(set.configs.len(), 3);
        let configs = set.configs;
        assert!(configs.iter().all(|config| config.validate().is_ok()));
        let columnbands = configs.iter().find(|c| c.name == "xpqy-columnbands").unwrap();
        let infrared = columnbands.resolve(&grid(88), None).unwrap();
        assert_eq!(infrared.device_kind, DeviceKind::Infrared);
        assert_eq!(infrared.performance.layout.band_width, Some(11));
        assert_eq!((infrared.performance.fields.j.clone(), infrared.performance.fields.eqe.clone()), (FieldLoc::Index(7), FieldLoc::Index(5)));
        let visible = columnbands.resolve(&grid(320), None).unwrap();
        assert_eq!(visible.device_kind, DeviceKind::Visible);
        assert_eq!(visible.performance.layout.band_width, Some(40));
        assert!(columnbands.matcher.check(&grid(40), None).is_err());
    }
}
