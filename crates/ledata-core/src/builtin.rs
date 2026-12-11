//! 内置格式配置，随二进制编译。用户配置从配置目录加载，见 `catalog.rs`。

use std::sync::OnceLock;

use crate::format::FormatConfig;

static CONFIGS: OnceLock<[FormatConfig; 3]> = OnceLock::new();

/// 尝试顺序即数组顺序（旧格式在前，与旧实现的回退链一致；文本格式只在电子表格都试过之后）；
/// 用户配置排在它们之后，`priority` 更大的配置除外
pub fn configs() -> &'static [FormatConfig] {
    CONFIGS.get_or_init(|| {
        [
            load(include_str!("../formats/xpqy-columnbands.json")),
            load(include_str!("../formats/xpqy-rowblocks.json")),
            load(include_str!("../formats/text-tsv.json")),
        ]
    })
}

fn load(text: &str) -> FormatConfig {
    // 内置配置由单元测试把关，走到这里说明测试没有跑
    FormatConfig::parse(text).unwrap_or_else(|e| panic!("内置格式配置不合法：{e}"))
}
