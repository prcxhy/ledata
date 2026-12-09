//! 内置格式配置。P0 阶段随二进制编译，P2 起再支持从配置目录加载用户配置。

use std::sync::OnceLock;

use crate::format::FormatConfig;

static CONFIGS: OnceLock<[FormatConfig; 3]> = OnceLock::new();

/// 尝试顺序即数组顺序（旧格式在前，与旧实现的回退链一致；文本格式只在电子表格都试过之后）
pub fn configs() -> &'static [FormatConfig] {
    CONFIGS.get_or_init(|| {
        [
            load(include_str!("../formats/xpqy-columnbands.json")),
            load(include_str!("../formats/xpqy-rowblocks.json")),
            load(include_str!("../formats/text-tsv.json")),
        ]
    })
}

/// 内置配置能打开的文件扩展名，按配置顺序去重。宿主用它生成打开对话框里的文件类型
pub fn supported_extensions() -> Vec<String> {
    let mut extensions: Vec<String> = Vec::new();
    for extension in configs().iter().flat_map(|config| config.files.extensions()) {
        if !extensions.iter().any(|known| known.eq_ignore_ascii_case(extension)) {
            extensions.push(extension.to_string());
        }
    }
    extensions
}

fn load(text: &str) -> FormatConfig {
    // 内置配置由单元测试把关，走到这里说明测试没有跑
    FormatConfig::parse(text).unwrap_or_else(|e| panic!("内置格式配置不合法：{e}"))
}
