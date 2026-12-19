//! 内置格式配置：安装目录下 `builtin-configs\` 里的数据文件，随安装包分发、运行时读取。
//! 这个目录只读（程序不往里写，升级时整体更新）；用户配置从配置目录加载，见 `catalog.rs`。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// 宿主登记的内置配置目录。可执行文件不在安装目录根下的宿主用得着它：
/// CLI 在安装目录的 `cli\` 下，Python 扩展在 `py-interface\` 下
static HOST_DIR: OnceLock<PathBuf> = OnceLock::new();

/// 登记内置配置目录（目录不存在时不采用）。宿主在启动时调用一次
pub fn set_builtin_dir(dir: PathBuf) {
    let _ = HOST_DIR.set(dir);
}

/// 内置配置目录：安装目录下的 `builtin-configs\`。按顺序找（都要目录确实存在）：环境变量 `LEDATA_BUILTIN_DIR`
/// （测试和特殊部署用）→ 宿主登记的目录 → 可执行文件旁的 `builtin-configs`。
/// 都没有时为 None，即没有内置配置
pub fn builtin_dir() -> Option<PathBuf> {
    let existing = |dir: &Path| dir.is_dir().then(|| dir.to_path_buf());
    if let Some(dir) = std::env::var_os("LEDATA_BUILTIN_DIR").filter(|dir| !dir.is_empty()) {
        if let Some(dir) = existing(Path::new(&dir)) {
            return Some(dir);
        }
    }
    if let Some(dir) = HOST_DIR.get().and_then(|dir| existing(dir)) {
        return Some(dir);
    }
    let exe_dir = std::env::current_exe().ok()?.parent().map(Path::to_path_buf)?;
    existing(&exe_dir.join("builtin-configs"))
}
