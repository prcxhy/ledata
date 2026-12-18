//! 文本读取器（读取层 L2–L6）：解码 → 行预处理 → 分列 → 分节 → 认数字，产出网格。
//!
//! 行用 Option 表示：None 是空行。空行对下游有用——行块布局靠它分隔器件块，分节也靠它。

use std::borrow::Cow;
use std::fs;
use std::path::Path;

use encoding_rs::{GBK, UTF_16BE, UTF_16LE, UTF_8};

use super::ReaderError;
use crate::format::{Encoding, Numbers, Sections, TextOptions};
use crate::grid::{Cell, Grid};

/// 读一个文本文件。读不出、或按配置的编码解不出时返回 Err；没有数据行时返回空表
pub fn read(path: &Path, options: &TextOptions) -> Result<Vec<Grid>, ReaderError> {
    let bytes = fs::read(path).map_err(ReaderError::Io)?;
    let text = decode(&bytes, options.encoding)?;
    Ok(parse(&text, options))
}

/// 字节按配置的编码解码，去掉开头的 BOM。带 BOM 的文件按 BOM 认，BOM 优先于配置
fn decode(bytes: &[u8], encoding: Encoding) -> Result<String, ReaderError> {
    if let Some(body) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(body, UTF_16LE);
    }
    if let Some(body) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(body, UTF_16BE);
    }
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match encoding {
        Encoding::Utf8 => strict(UTF_8, body, "UTF-8"),
        Encoding::Gbk => strict(GBK, body, "GBK"),
        // 没带 BOM 的 UTF-16 按 Windows 惯例认作小端
        Encoding::Utf16 => utf16(body, UTF_16LE),
        Encoding::Auto => match guess_utf16(body) {
            Some(encoding) => utf16(body, encoding),
            // 先严格按 UTF-8，不行再按 GBK；都不行才算解不出
            None => strict(UTF_8, body, "UTF-8").or_else(|_| strict(GBK, body, "GBK")),
        },
    }
}

/// 没带 BOM 的 UTF-16：文本里夹着 NUL 字节（ASCII 字符的另一半）。
/// NUL 多落在双数位是大端，其余情况按 Windows 惯例算小端；没有 NUL 就不是 UTF-16，返回 None
fn guess_utf16(bytes: &[u8]) -> Option<&'static encoding_rs::Encoding> {
    let mut be = 0usize;
    let mut le = 0usize;
    for pair in bytes.chunks(2).take(4096) {
        be += usize::from(pair[0] == 0);
        le += usize::from(pair.get(1) == Some(&0));
    }
    if be == 0 && le == 0 {
        None
    } else if be > le {
        Some(UTF_16BE)
    } else {
        Some(UTF_16LE)
    }
}

/// 严格解码：遇到非法字节序列返回 Err，不用替换符凑合
fn strict(encoding: &'static encoding_rs::Encoding, bytes: &[u8], name: &'static str) -> Result<String, ReaderError> {
    encoding.decode_without_bom_handling_and_without_replacement(bytes).map(|text| text.into_owned()).ok_or(ReaderError::Encoding(name))
}

fn utf16(bytes: &[u8], encoding: &'static encoding_rs::Encoding) -> Result<String, ReaderError> {
    strict(encoding, bytes, "UTF-16")
}

/// 文本 → 网格列表。没有数据行时返回空表
fn parse(text: &str, options: &TextOptions) -> Vec<Grid> {
    // \r\n 与 \n 都按 \n 分行；只有 \r 的老式文件按 \r 分行
    let term = if text.contains('\n') { '\n' } else { '\r' };
    let comment = options.comment_prefix.as_deref();
    // 只有空白的行视为空行（None）
    let lines: Vec<Option<&str>> = text
        .split(term)
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        // 文件头：跳过开头的若干行
        .skip(options.skip_lines)
        .filter(|line| !comment.is_some_and(|prefix| line.trim_start().starts_with(prefix)))
        .map(|line| (!line.trim().is_empty()).then_some(line))
        .collect();
    let mut grids = Vec::new();
    for (name, lines) in sections(&lines, &options.sections) {
        let rows = trim_blank(split_rows(&lines, options));
        if rows.iter().any(Option::is_some) {
            grids.push(to_grid(name, rows, &options.numbers));
        }
    }
    grids
}

/// 行分到各节，返回 (节名, 节里的行)。没有数据行的节不返回
fn sections<'a>(lines: &[Option<&'a str>], split: &Sections) -> Vec<(Option<String>, Vec<Option<&'a str>>)> {
    let mut out: Vec<(Option<String>, Vec<Option<&str>>)> = vec![(None, Vec::new())];
    match split {
        Sections::None => out[0].1.extend_from_slice(lines),
        Sections::BlankLine => {
            for &line in lines {
                match line {
                    Some(_) => out.last_mut().unwrap().1.push(line),
                    // 连续空行只算一个分隔：上一节有内容才另起一节
                    None if out.last().is_some_and(|(_, rows)| rows.iter().any(Option::is_some)) => out.push((None, Vec::new())),
                    None => {}
                }
            }
        }
        Sections::Heading { prefix } => {
            // 第一个标题之前的内容忽略
            let mut started = false;
            for &line in lines {
                match line.filter(|text| text.trim_start().starts_with(prefix.as_str())) {
                    // 标题行起一节，自己不算数据
                    Some(title) => {
                        let name = Some(title.trim().to_string());
                        if started {
                            out.push((name, Vec::new()));
                        } else {
                            out.last_mut().unwrap().0 = name;
                            started = true;
                        }
                    }
                    None => {
                        if started {
                            out.last_mut().unwrap().1.push(line);
                        }
                    }
                }
            }
            if !started {
                return Vec::new();
            }
        }
    }
    out.into_iter().filter(|(_, rows)| rows.iter().any(Option::is_some)).collect()
}

enum Delimiter<'a> {
    Whitespace,
    Char(u8),
    Text(&'a str),
}

fn delimiter(delimiter: &str) -> Delimiter<'_> {
    match delimiter.as_bytes() {
        b"whitespace" => Delimiter::Whitespace,
        [byte] => Delimiter::Char(*byte),
        _ => Delimiter::Text(delimiter),
    }
}

/// 一节里的行 → 记录。短记录不补齐，建网格时统一补到最宽
fn split_rows(lines: &[Option<&str>], options: &TextOptions) -> Vec<Option<Vec<String>>> {
    match delimiter(&options.delimiter) {
        Delimiter::Whitespace => lines.iter().map(|line| line.map(|text| text.split_whitespace().map(str::to_string).collect())).collect(),
        Delimiter::Text(delimiter) => lines.iter().map(|line| line.map(|text| text.split(delimiter).map(str::to_string).collect())).collect(),
        Delimiter::Char(byte) => {
            let mut rows = Vec::new();
            let mut run: Vec<&str> = Vec::new();
            for &line in lines {
                match line {
                    Some(text) => run.push(text),
                    None => {
                        csv_rows(&run, byte, options.quotes, &mut rows);
                        rows.push(None);
                        run.clear();
                    }
                }
            }
            csv_rows(&run, byte, options.quotes, &mut rows);
            rows
        }
    }
}

/// 连续的非空行按单字符分隔符解析成记录。交给 csv：引号、字段内换行、行长不齐都按它的规则来。
/// 所以空行要先摘出去（csv 不返回空行），每段非空行单独解析
fn csv_rows(run: &[&str], delimiter: u8, quotes: bool, rows: &mut Vec<Option<Vec<String>>>) {
    if run.is_empty() {
        return;
    }
    let text = run.join("\n");
    let mut reader = csv::ReaderBuilder::new().delimiter(delimiter).has_headers(false).flexible(true).quoting(quotes).from_reader(text.as_bytes());
    for record in reader.byte_records().flatten() {
        rows.push(Some(record.iter().map(|field| String::from_utf8_lossy(field).into_owned()).collect()));
    }
}

/// 去掉开头与结尾的空行：它们不对应任何数据，留着会把整表布局的器件撑长
fn trim_blank(mut rows: Vec<Option<Vec<String>>>) -> Vec<Option<Vec<String>>> {
    while rows.first().is_some_and(Option::is_none) {
        rows.remove(0);
    }
    while rows.last().is_some_and(Option::is_none) {
        rows.pop();
    }
    rows
}

fn to_grid(name: Option<String>, rows: Vec<Option<Vec<String>>>, numbers: &Numbers) -> Grid {
    let width = rows.iter().flatten().map(Vec::len).max().unwrap_or(0);
    let cells = |fields: Option<Vec<String>>| {
        let mut row: Vec<Cell> = fields.unwrap_or_default().iter().map(|field| cell(field, numbers)).collect();
        row.resize(width, Cell::Empty);
        row
    };
    Grid { name, rows: rows.into_iter().map(cells).collect() }
}

enum Parsed {
    /// 空字段，或配置声明的空值记号
    Empty,
    Number(f64),
    Text,
}

/// 一个字段 → 单元格：认得出数字的是 Num，空字段与空值记号是 Empty，其余保持原文
fn cell(field: &str, numbers: &Numbers) -> Cell {
    match numbers.parse(field) {
        Parsed::Empty => Cell::Empty,
        Parsed::Number(value) => Cell::Num(value),
        Parsed::Text => Cell::Text(field.to_string()),
    }
}

impl Numbers {
    fn parse(&self, field: &str) -> Parsed {
        let text = if self.trim { field.trim() } else { field };
        if text.is_empty() || self.null_markers.iter().any(|marker| marker == text) {
            return Parsed::Empty;
        }
        match self.candidate(text).parse::<f64>() {
            Ok(value) => Parsed::Number(value),
            Err(_) => Parsed::Text,
        }
    }

    /// 按配置改写成标准写法，供标准解析使用。不改原字段，认不出数字时单元格保持原文
    fn candidate<'a>(&self, text: &'a str) -> Cow<'a, str> {
        let thousands = self.thousands_separator.as_deref().filter(|separator| !separator.is_empty());
        if thousands.is_none() && !self.decimal_comma && !self.d_exponent {
            return Cow::Borrowed(text);
        }
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        while at < bytes.len() {
            if let Some(separator) = thousands {
                if bytes[at..].starts_with(separator.as_bytes()) {
                    at += separator.len();
                    continue;
                }
            }
            match bytes[at] {
                b',' if self.decimal_comma => {
                    out.push('.');
                    at += 1;
                }
                // D 指数：前面是数字，后面是符号或数字，才是指数记号
                b'D' | b'd' if self.d_exponent && at > 0 && bytes[at - 1].is_ascii_digit() && bytes[at + 1..].first().is_some_and(|next| next.is_ascii_digit() || matches!(next, b'+' | b'-')) => {
                    out.push('E');
                    at += 1;
                }
                _ => {
                    let ch = text[at..].chars().next().unwrap();
                    out.push(ch);
                    at += ch.len_utf8();
                }
            }
        }
        Cow::Owned(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 只写非默认项，按 JSON 字段给：`options("\"encoding\": \"gbk\"")`。分列方式默认逗号
    fn options(fields: &str) -> TextOptions {
        let delimiter = if fields.contains("\"delimiter\"") { String::new() } else { "\"delimiter\": \",\"".to_string() };
        let body = if fields.is_empty() { delimiter } else if delimiter.is_empty() { fields.to_string() } else { format!("{delimiter}, {fields}") };
        serde_json::from_str(&format!("{{{body}}}")).unwrap()
    }

    /// 网格的内容速记：数值照写，文本加引号，· 是空单元格；行之间用 / 分开
    fn show(grid: &Grid) -> String {
        grid.rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| match cell {
                        Cell::Empty => "·".to_string(),
                        Cell::Num(value) => value.to_string(),
                        Cell::Text(text) => format!("\"{text}\""),
                        Cell::Sheet(_) => unreachable!(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join(" / ")
    }

    fn shows(text: &str, options: &TextOptions) -> Vec<String> {
        parse(text, options).iter().map(show).collect()
    }

    fn one(text: &str, options: &TextOptions) -> Grid {
        let grids = parse(text, options);
        assert_eq!(grids.len(), 1, "应只有一个网格：{grids:?}");
        grids.into_iter().next().unwrap()
    }

    #[test]
    fn default_numbers_are_standard_parse() {
        // 默认就是 Rust 标准解析：带空白的不是数字，千分位、D 指数都不认
        assert_eq!(show(&one("a,1.5, 2.5,1e-3,1,5,1.5D+03", &options(""))), "\"a\" 1.5 \" 2.5\" 0.001 1 5 \"1.5D+03\"");
        // 行尾多余的分隔符多出一个空字段，短行补到最宽，中间的空行保留为空行
        let grid = one("a,b,c,\n1,2\n\n3,4,5,6,7\n", &options(""));
        assert_eq!(show(&grid), "\"a\" \"b\" \"c\" · · / 1 2 · · · / · · · · · / 3 4 5 6 7");
        assert_eq!((grid.height(), grid.width()), (4, 5));
        // 首尾的空行去掉
        assert_eq!(show(&one("\n\na,b\n1,2\n\n", &options(""))), "\"a\" \"b\" / 1 2");
    }

    #[test]
    fn number_options() {
        // 小数点是逗号时，分列方式不能再是逗号
        let all = "\"delimiter\": \";\", \"numbers\": { \"trim\": true, \"decimal_comma\": true, \"thousands_separator\": \".\", \"d_exponent\": true, \"null_markers\": [\"-\", \"N/A\"] }";
        assert_eq!(show(&one("1.234,5; 2;5D+03 ;- ;N/A;D1;1d-2;Device", &options(all))), "1234.5 2 5000 · · \"D1\" 0.01 \"Device\"");
        // 只有千分位：分隔符换成分号，字段里的逗号是千分位
        assert_eq!(show(&one("1,234;5,678;7", &options("\"delimiter\": \";\", \"numbers\": { \"thousands_separator\": \",\" }"))), "1234 5678 7");
        // 千分位是空格，字段带首尾空白：先修剪再去千分位
        assert_eq!(show(&one("1 234 ; 12", &options("\"delimiter\": \";\", \"numbers\": { \"thousands_separator\": \" \", \"trim\": true }"))), "1234 12");
        // 只开修剪（制表符也算空白）
        assert_eq!(show(&one(" 1.5 ,\t2", &options("\"numbers\": { \"trim\": true }"))), "1.5 2");
    }

    #[test]
    fn quoted_fields_follow_csv_rules() {
        // 引号里的分隔符、换行不算数；双写的引号是一个引号
        let text = "a,\"b,c\",d\n1,\"x\ny\",\"say \"\"hi\"\"\"\n";
        assert_eq!(show(&one(text, &options(""))), "\"a\" \"b,c\" \"d\" / 1 \"x\ny\" \"say \"hi\"\"");
        // 引号不是界定符的文件：关掉。短行补到最宽
        assert_eq!(show(&one("a,\"b,c\n15,\" wafer\n", &options("\"quotes\": false"))), "\"a\" \"\"b\" \"c\" / 15 \"\" wafer\" ·");
    }

    #[test]
    fn whitespace_and_multi_character_delimiters() {
        // 连续空白算一个
        assert_eq!(show(&one("V  J   L\r\n0  1\t2\n", &options("\"delimiter\": \"whitespace\""))), "\"V\" \"J\" \"L\" / 0 1 2");
        // 多字符分隔符：连续的分隔符之间是空字段，不合并
        assert_eq!(show(&one("a::b::c\n1::::4", &options("\"delimiter\": \"::\""))), "\"a\" \"b\" \"c\" / 1 · 4");
        // 制表符是单字符，走 csv
        assert_eq!(show(&one("a\tb\n1\t\"c\td\"", &options("\"delimiter\": \"\\t\""))), "\"a\" \"b\" / 1 \"c\td\"");
    }

    #[test]
    fn header_comments_and_blank_lines() {
        // 跳过开头 2 行；注释行忽略；首尾空行去掉，中间空行保留
        let spec = options("\"skip_lines\": 2, \"comment_prefix\": \"#\"");
        let grid = one("\nDevice X, 2026-12-09\n\n# operator\n\na,b\n\n# note\n1,2\n\n\n", &spec);
        assert_eq!(show(&grid), "\"a\" \"b\" / · · / 1 2");
        // 只有 \r 分行的老式文件
        assert_eq!(show(&one("a,b\r1,2\r", &options(""))), "\"a\" \"b\" / 1 2");
        // 没有数据行
        assert!(parse("", &options("")).is_empty());
        assert!(parse("\n \n# x\n", &spec).is_empty());
    }

    #[test]
    fn sections_split_the_file_into_grids() {
        let text = "a,b\n1,2\n\n\na,b\n3,4\n\n";
        // 默认整个文件是一个网格
        assert_eq!(parse(text, &options("")).len(), 1);
        // 空行分节
        let blank = options("\"sections\": { \"split\": \"blank_line\" }");
        assert_eq!(shows(text, &blank), ["\"a\" \"b\" / 1 2", "\"a\" \"b\" / 3 4"]);
        // 按标题分节：标题行是网格名，不算数据；第一个标题之前的内容忽略
        let heading = options("\"sections\": { \"split\": \"heading\", \"prefix\": \"Device\" }");
        let grids = parse("file header\nDevice 1\n0,0\n\nDevice 2\n1,1", &heading);
        assert_eq!(grids.iter().map(|grid| grid.name.clone().unwrap()).collect::<Vec<_>>(), ["Device 1", "Device 2"]);
        assert_eq!(grids.iter().map(show).collect::<Vec<_>>(), ["0 0", "1 1"]);
        // 一个标题都没有：没有网格
        assert!(parse("no headings here\n1,2", &heading).is_empty());
    }

    #[test]
    fn decoding_strips_bom_and_falls_back_to_gbk() {
        let utf8 = "电压,电流\n1.5,2";
        // UTF-8：带不带 BOM 一样；auto 认得出
        let mut bytes = "\u{feff}".as_bytes().to_vec();
        bytes.extend_from_slice(utf8.as_bytes());
        assert_eq!(decode(&bytes, Encoding::Utf8).unwrap(), utf8);
        assert_eq!(decode(utf8.as_bytes(), Encoding::Auto).unwrap(), utf8);
        // GBK（"你好"）：配置写 gbk，或 auto 回退
        let gbk: &[u8] = b"\xc4\xe3\xba\xc3,1";
        assert_eq!(decode(gbk, Encoding::Gbk).unwrap(), "你好,1");
        assert_eq!(decode(gbk, Encoding::Auto).unwrap(), "你好,1");
        // 不是合法 UTF-8，按 utf8 解不出
        assert!(matches!(decode(gbk, Encoding::Utf8), Err(ReaderError::Encoding("UTF-8"))));
        // UTF-16：带 BOM 的两端都认（配置写什么不重要）
        let le = [0xFF, 0xFE, 0x31, 0x00, 0x2C, 0x00];
        let be = [0xFE, 0xFF, 0x00, 0x31, 0x00, 0x2C];
        assert_eq!(decode(&le, Encoding::Utf8).unwrap(), "1,");
        assert_eq!(decode(&be, Encoding::Auto).unwrap(), "1,");
        // 不带 BOM：auto 靠 NUL 字节认出大小端；配置写 utf16 的按小端
        assert_eq!(decode(&le[2..], Encoding::Auto).unwrap(), "1,");
        assert_eq!(decode(&be[2..], Encoding::Auto).unwrap(), "1,");
        assert_eq!(decode(&le[2..], Encoding::Utf16).unwrap(), "1,");
        // 字节数为奇数解不出；谁都解不出的字节
        assert!(decode(&[0x31, 0x00, 0x2C], Encoding::Utf16).is_err());
        assert!(decode(&[0xFF, 0x81], Encoding::Auto).is_err());
    }

    #[test]
    fn file_round_trip() {
        let dir = std::env::temp_dir().join(format!("ledata_reader_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.csv");
        std::fs::write(&path, b"a,b\r\n1,2\r\n").unwrap();
        let grids = read(&path, &options("")).unwrap();
        assert_eq!(grids.len(), 1);
        assert_eq!(show(&grids[0]), "\"a\" \"b\" / 1 2");
        // 读不出：不存在、是目录
        assert!(matches!(read(&dir.join("missing.csv"), &options("")), Err(ReaderError::Io(_))));
        assert!(matches!(read(&dir, &options("")), Err(ReaderError::Io(_))));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
