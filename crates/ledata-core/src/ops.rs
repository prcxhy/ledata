//! 原子操作：网格之上的纯函数，每一步只做一件事。

use calamine::Data;

use crate::grid::{Cell, Grid};

/// 通配符匹配：`*` 任意长度、`?` 单个字符
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let (pattern, text): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut p, mut t) = (0, 0);
    // 最近一个 `*` 的位置，以及它匹配到 text 的哪里，用于回溯
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, t));
            p += 1;
        } else if let Some((sp, st)) = star {
            p = sp + 1;
            t = st + 1;
            star = Some((sp, t));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// 文件名主干（不含目录与扩展名）
pub fn file_stem(file_name: &str) -> String {
    std::path::Path::new(file_name).file_stem().and_then(|s| s.to_str()).map(str::to_string).unwrap_or_else(|| file_name.to_string())
}

/// 通配里的捕获 `<name>` 在 `text` 里对应到的数字：通配在 `<name>` 处切成前后两段，各按通配匹配，
/// 夹在中间的那段必须是个（有限的）数字。对不上、或中间不是数字时为 None
pub fn captured_number(pattern: &str, text: &str, name: &str) -> Option<f64> {
    let mark = format!("<{name}>");
    let at = pattern.find(&mark)?;
    let (before, after) = (&pattern[..at], &pattern[at + mark.len()..]);
    let bounds: Vec<usize> = text.char_indices().map(|(at, _)| at).chain(std::iter::once(text.len())).collect();
    for &start in &bounds {
        if !wildcard_match(before, &text[..start]) {
            continue;
        }
        for &end in bounds.iter().filter(|&&end| end >= start) {
            if wildcard_match(after, &text[end..]) {
                // 只要有限的数：NaN、inf 这类也解析得出来，但不是电压
                if let Ok(number) = text[start..end].parse::<f64>() {
                    if number.is_finite() {
                        return Some(number);
                    }
                }
            }
        }
    }
    None
}

/// 行块切分：首格为空的行是分隔行；`trim` 为真时，只含空白的文本格也算
pub fn blank_first_cell(grid: &Grid, row: usize, trim: bool) -> bool {
    match grid.cell(row, 0) {
        Cell::Empty => true,
        Cell::Text(s) => trim && s.trim().is_empty(),
        Cell::Sheet(Data::Empty) => true,
        Cell::Sheet(Data::String(s)) => trim && s.trim().is_empty(),
        _ => false,
    }
}

/// 行块切分：`is_separator` 为真的行是分隔行，其余连续行构成一个块。返回 [起, 止) 行区间，只看 [start, end)。
pub fn row_bands(grid: &Grid, start: usize, end: usize, is_separator: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let end = end.min(grid.height());
    let mut bands = Vec::new();
    let mut open: Option<usize> = None;
    for row in start..end {
        if is_separator(row) {
            if let Some(from) = open.take() {
                bands.push((from, row));
            }
        } else if open.is_none() {
            open = Some(row);
        }
    }
    if let Some(from) = open {
        bands.push((from, end));
    }
    bands
}

/// 去掉器件名开头的字面前缀，或指定个数的字符。文本不够长时返回 None。
pub fn strip_name<'a>(text: &'a str, prefix: Option<&str>, chars: Option<usize>) -> Option<&'a str> {
    match (prefix, chars) {
        (Some(prefix), _) => text.strip_prefix(prefix),
        (None, Some(n)) => {
            let mut rest = text.char_indices();
            for _ in 0..n {
                rest.next()?;
            }
            Some(rest.next().map_or("", |(i, _)| &text[i..]))
        }
        (None, None) => Some(text),
    }
}

/// 取文本第 `index` 个字符作为数字编号
pub fn digit_at(text: &str, index: usize) -> Option<usize> {
    text.chars().nth(index)?.to_digit(10).map(|d| d as usize)
}

/// 整个文本是编号：全是十进制数字、至少一位、不溢出（`"12"` → 12，`"01"` → 1）
pub fn parse_site_number(text: &str) -> Option<usize> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<usize>().ok()
}

/// 按名称模板生成名字。占位符 `{name}` 用 `value(name)` 的结果替换；取不到值的占位符原样保留
/// （配置校验会拦下不认识的占位符）。单趟替换，替换进去的内容不会再被当成占位符
pub fn render_template(template: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('}').map(|offset| start + offset) else {
            // 没有闭合的花括号：剩余部分原样输出
            out.push_str(&rest[start..]);
            return out;
        };
        match value(&rest[start + 1..end]) {
            Some(replacement) => out.push_str(&replacement),
            None => out.push_str(&rest[start..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// 模板里第一个不在 `known` 里的占位符（连花括号一起返回）；都认识时返回 None
pub fn unknown_placeholder<'a>(template: &'a str, known: &[&str]) -> Option<&'a str> {
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let end = rest[start..].find('}').map(|offset| start + offset)?;
        if !known.contains(&&rest[start + 1..end]) {
            return Some(&rest[start..=end]);
        }
        rest = &rest[end + 1..];
    }
    None
}

/// 槽位序号（从 0 起）转字母标签：0 → A，25 → Z，26 → AA
pub fn slot_letters(index: usize) -> String {
    let mut out = Vec::new();
    let mut n = index;
    loop {
        out.push(b'A' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    out.reverse();
    String::from_utf8(out).expect("字母标签只含 ASCII")
}

/// 窗口 [起, 止)：数据不足时取到末尾
pub fn window<T>(values: &[T], start: usize, end: usize) -> &[T] {
    let start = start.min(values.len());
    let end = end.max(start).min(values.len());
    &values[start..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard() {
        assert!(wildcard_match("*.xlsx", "a,b,c.xlsx"));
        assert!(wildcard_match("*VASpectrum,c1", "20260703 100731,VASpectrum,c1"));
        assert!(!wildcard_match("*VASpectrum,c1", "20260703 100731,VASpectrum,c12"));
        // 与旧实现一致：区分大小写
        assert!(!wildcard_match("*.xlsx", "A.XLSX"));
        assert!(wildcard_match("a?c", "abc"));
        assert!(!wildcard_match("a?c", "ac"));
        assert!(wildcard_match("a*b*c", "aXXbYYbZZc"));
        assert!(!wildcard_match("a*b*c", "aXXbYYbZZ"));
        assert!(wildcard_match("", ""));
    }

    /// 通配里的捕获：`<u>` 夹在前后两段通配之间，中间那段必须是数字
    #[test]
    fn captured_number_in_a_glob() {
        assert_eq!(captured_number("P <u>V", "P 3.00V", "u"), Some(3.0));
        // 带 `*` 的通配：10 V 起设备起的文件名里没有那个空格
        assert_eq!(captured_number("P*<u>V", "P10.00V", "u"), Some(10.0));
        assert_eq!(captured_number("*spec_<u>", "D1_spec_-1.5", "u"), Some(-1.5));
        // 文件名里别的数字不算：前缀是字面文字
        assert_eq!(captured_number("D1_P<u>V", "D1_P3.00V", "u"), Some(3.0));
        // 中间不是数字、或前后对不上
        assert_eq!(captured_number("P <u>V", "P xV", "u"), None);
        // 解析得出来但不是有限的数：不算电压
        assert_eq!(captured_number("P <u>V", "P NaNV", "u"), None);
        assert_eq!(captured_number("P <u>V", "P infV", "u"), None);
        assert_eq!(captured_number("P <u>V", "Q 3.00V", "u"), None);
        assert_eq!(captured_number("P 3.00V", "P 3.00V", "u"), None);
        assert_eq!(captured_number("P <u>V", "P 3.00", "u"), None);
        // 没有这个占位符
        assert_eq!(captured_number("P *V", "P 3.00V", "u"), None);
    }

    #[test]
    fn bands_split_on_blank_first_cell() {
        let row = |first: Option<&str>| {
            let mut cells = vec![Cell::Empty, Cell::Num(1.0)];
            cells[0] = first.map_or(Cell::Empty, |s| Cell::Text(s.to_string()));
            cells
        };
        let grid = Grid {
            name: None,
            rows: vec![row(Some("Site")), row(Some("Site1")), row(Some("Site1")), row(None), row(Some("Site2")), row(Some("Site2")), row(None)],
        };
        // 只按"首格为空"分隔
        let blank = |grid: &Grid, start: usize, trim: bool| row_bands(grid, start, grid.height(), |row| blank_first_cell(grid, row, trim));
        assert_eq!(blank(&grid, 1, false), vec![(1, 3), (4, 6)]);
        // 表头之上（start = 0）时表头自成一个块
        assert_eq!(blank(&grid, 0, false), vec![(0, 3), (4, 6)]);
        // 不修剪空白时，只含空格的文本格不算分隔行
        let spaced = Grid { name: None, rows: vec![row(Some("Site")), row(Some(" ")), row(Some("Site1"))] };
        assert_eq!(blank(&spaced, 1, false), vec![(1, 3)]);
        assert_eq!(blank(&spaced, 1, true), vec![(2, 3)]);
        // 只看 [start, end) 范围：范围之后的行不参与
        assert_eq!(row_bands(&grid, 1, 4, |row| blank_first_cell(&grid, row, false)), vec![(1, 3)]);
        // 可以追加别的分隔行（例如与表头相同的行）
        assert_eq!(row_bands(&grid, 1, grid.height(), |row| blank_first_cell(&grid, row, false) || row == 2), vec![(1, 2), (4, 6)]);
    }

    #[test]
    fn strip_and_digit() {
        assert_eq!(strip_name("Site12", None, Some(4)), Some("12"));
        assert_eq!(strip_name("Site", None, Some(4)), Some(""));
        assert_eq!(strip_name("Ab", None, Some(4)), None);
        assert_eq!(strip_name("Site1", Some("Site"), None), Some("1"));
        assert_eq!(strip_name("Unit1", Some("Site"), None), None);
        assert_eq!(strip_name("Unit1", None, None), Some("Unit1"));
        assert_eq!(digit_at("12", 0), Some(1));
        assert_eq!(digit_at("A1", 0), None);
        assert_eq!(digit_at("1", 3), None);
        assert_eq!(render_template("S{text}", |_| Some("7".to_string())), "S7");
    }

    #[test]
    fn site_number_is_the_whole_text() {
        assert_eq!(parse_site_number("12"), Some(12));
        assert_eq!(parse_site_number("01"), Some(1));
        assert_eq!(parse_site_number("0"), Some(0));
        assert_eq!(parse_site_number(" 1"), None);
        assert_eq!(parse_site_number("1.0"), None);
        assert_eq!(parse_site_number("Site1"), None);
        assert_eq!(parse_site_number(""), None);
        assert_eq!(parse_site_number("１"), None);
        assert_eq!(parse_site_number("99999999999999999999999"), None);
    }

    #[test]
    fn name_template_and_slot_letters() {
        // 占位符 `{name}` 用 `value(name)` 的结果替换；取不到值的占位符原样保留（配置校验会拦下不认识的占位符）
        let value = |name: &str| [("tag", "B"), ("chip", "c1"), ("text", "7")].iter().find(|(known, _)| *known == name).map(|(_, text)| text.to_string());
        assert_eq!(render_template("S{text}@{chip}", value), "S7@c1");
        assert_eq!(render_template("{tag}@{chip}", value), "B@c1");
        // 替换进去的内容不会再被当成占位符；没有结尾花括号的不算占位符
        assert_eq!(render_template("{text}", |_| Some("{chip}".to_string())), "{chip}");
        assert_eq!(render_template("{nope}", value), "{nope}");
        assert_eq!(render_template("a{b", value), "a{b");
        assert_eq!(unknown_placeholder("{text}@{chip}", &["text", "tag", "chip"]), None);
        assert_eq!(unknown_placeholder("{tag}-{site}", &["text", "tag", "chip"]), Some("{site}"));
        // 名字规则里的命名组也能当占位符；取不到值的原样保留
        let known = ["text", "tag", "chip", "site", "date"];
        assert_eq!(unknown_placeholder("R{site}@{chip} {date}", &known), None);
        assert_eq!(render_template("R{site}@{chip} {date}", |name| match name {
            "site" => Some("3".to_string()),
            "chip" => Some("A1".to_string()),
            "date" => Some(String::new()),
            _ => None,
        }), "R3@A1 ");
        assert_eq!(render_template("R{site}", |_| None), "R{site}");
        // 与电子表格列名相同
        assert_eq!(slot_letters(0), "A");
        assert_eq!(slot_letters(25), "Z");
        assert_eq!(slot_letters(26), "AA");
        assert_eq!(slot_letters(27), "AB");
        assert_eq!(slot_letters(52), "BA");
        assert_eq!(slot_letters(702), "AAA");
    }

    #[test]
    fn window_is_lenient() {
        let values: Vec<usize> = (0..800).collect();
        assert_eq!(window(&values, 115, 770).len(), 655);
        assert_eq!(window(&values, 115, 770)[0], 115);
        // 与旧实现的 skip(115).take(655) 一致：不足时取到末尾，没有就不取
        let short: Vec<usize> = (0..300).collect();
        assert_eq!(window(&short, 115, 770).len(), 185);
        assert_eq!(window(&short[..50], 115, 770).len(), 0);
    }
}
