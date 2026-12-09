//! 内置格式配置。P0 阶段随二进制编译，P2 起再支持从配置目录加载用户配置。

use std::sync::OnceLock;

use crate::format::FormatConfig;

static CONFIGS: OnceLock<[FormatConfig; 2]> = OnceLock::new();

/// 尝试顺序即数组顺序（旧格式在前，与旧实现的回退链一致）
pub fn configs() -> &'static [FormatConfig] {
    CONFIGS.get_or_init(|| {
        [
            load(include_str!("../formats/xpqy-columnbands.json")),
            load(include_str!("../formats/xpqy-rowblocks.json")),
        ]
    })
}

fn load(text: &str) -> FormatConfig {
    // 内置配置由单元测试把关，走到这里说明测试没有跑
    FormatConfig::parse(text).unwrap_or_else(|e| panic!("内置格式配置不合法：{e}"))
}
