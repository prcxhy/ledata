//! 名字规则：一条正则表达式，对文件名主干或目录名**整段**匹配，命名的捕获组给出含义。
//!
//! 文件名、目录名、光谱文件名共用这一套。约定三个组名：`chip`（片名）、`site`（器件编号）、
//! `u`（电压）；其他命名组可以在器件名模板里直接用。
//! 规则在配置里是普通文本，编译结果按规则文本缓存——配置每次解析都重新读，不值得把编译器放进配置结构。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use regex::Regex;

/// 一次匹配取出的内容：参与匹配的命名组与它们捕获到的文字
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Captures {
    groups: Vec<(String, String)>,
}

impl Captures {
    /// 名为 `name` 的组捕获到的文字；没有这个组，或这个组没有参与匹配时为 None
    pub fn get(&self, name: &str) -> Option<&str> {
        self.groups.iter().find(|(group, _)| group == name).map(|(_, text)| text.as_str())
    }

    /// 参与匹配的命名组
    pub fn groups(&self) -> &[(String, String)] {
        &self.groups
    }
}

/// 规则文本编译成"整段匹配"的正则：不用自己写 `^` `$`，文件类型识别才可靠
/// （`…-power` 不会认下 `…-power2`）。规则里的 `{stem}`、`{chip}` 先按字面替换，替换进去的内容会转义
pub fn compile(pattern: &str, stem: &str, chip: &str) -> Result<Regex, regex::Error> {
    let literal = pattern.replace("{stem}", &regex::escape(stem)).replace("{chip}", &regex::escape(chip));
    Regex::new(&format!(r"\A(?:{literal})\z"))
}

/// 规则里的命名组（名字按出现的先后）
pub fn group_names(pattern: &str) -> Result<Vec<String>, regex::Error> {
    Ok(compile(pattern, "", "")?.capture_names().flatten().map(str::to_string).collect())
}

/// 整段匹配并取出命名组；对不上时为 None
pub fn matches(pattern: &str, text: &str) -> Option<Captures> {
    let regex = cached(pattern)?;
    let caps = regex.captures(text)?;
    Some(Captures {
        groups: regex
            .capture_names()
            .flatten()
            .filter_map(|name| Some((name.to_string(), caps.name(name)?.as_str().to_string())))
            .collect(),
    })
}

/// 编译错误说成一行：正则库的报错是多行的，配置的报错文案要放进一行里
pub fn error_text(error: &regex::Error) -> String {
    error.to_string().lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ")
}

fn cached(pattern: &str) -> Option<Arc<Regex>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Regex>>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(regex) = cache.get(pattern) {
        return Some(regex.clone());
    }
    let regex = Arc::new(compile(pattern, "", "").ok()?);
    cache.insert(pattern.to_string(), regex.clone());
    Some(regex)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_text_must_match() {
        let rule = "(?<chip>[A-Za-z]+[0-9]+)-R(?<site>[0-9]+)";
        assert_eq!(matches(rule, "A3-R3").and_then(|c| c.get("site").map(str::to_string)), Some("3".to_string()));
        // 多出前缀或后缀都不算：类型识别靠这一点
        assert!(matches(rule, "A3-R3-261217-171034").is_none());
        assert!(matches(rule, "1A3-R3").is_none());
        // 不止一位的编号
        assert_eq!(matches("(?<site>[0-9]+)", "12").and_then(|c| c.get("site").map(str::to_string)), Some("12".to_string()));
    }

    #[test]
    fn optional_groups_are_absent_not_empty() {
        let rule = "(?<chip>[A-Z]+)(?:-(?<site>[0-9]+))?";
        let both = matches(rule, "AB-12").unwrap();
        assert_eq!(both.groups(), &[("chip".to_string(), "AB".to_string()), ("site".to_string(), "12".to_string())]);
        let one = matches(rule, "AB").unwrap();
        assert_eq!(one.groups(), &[("chip".to_string(), "AB".to_string())]);
        assert_eq!(one.get("site"), None);
    }

    #[test]
    fn placeholders_are_replaced_literally() {
        // {stem} 换成的主干里有正则有含义的字符，也要按字面匹配
        let stem = "A1-R1.261217 (x)";
        let regex = compile("{stem}-power", stem, "").unwrap();
        assert!(regex.is_match(&format!("{stem}-power")));
        assert!(!regex.is_match("A1-R1x261217 (x)-power"));
        assert!(!regex.is_match(&format!("{stem}-power2")));
        let names = group_names("(?<chip>.+)-(?<site>[0-9]+)").unwrap();
        assert_eq!(names, ["chip", "site"]);
    }

    #[test]
    fn regexes_are_case_sensitive_and_digits_are_what_you_write() {
        assert!(matches("A1", "a1").is_none());
        assert!(matches("(?i)A1", "a1").is_some());
        // `\d` 认全角数字，`[0-9]` 不认：文档建议编号用 [0-9]
        assert!(matches(r"\d", "１").is_some());
        assert!(matches("[0-9]", "１").is_none());
    }

    #[test]
    fn errors_are_one_line() {
        let error = compile("(?", "", "").unwrap_err();
        assert!(!error_text(&error).contains('\n'), "{error}");
        assert!(error_text(&error).contains("regex parse error"), "{error}");
    }
}
