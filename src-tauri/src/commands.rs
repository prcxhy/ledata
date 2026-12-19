use tauri::{AppHandle, Emitter, EventTarget};

/// 打开对话框里的文件类型：内置配置与配置目录里的配置能打开哪些扩展名，对话框就列出哪些
#[tauri::command]
pub fn supported_extensions() -> Vec<String> {
    ledata_core::supported_extensions()
}

/// 配置目录与可用配置的情况：前端据此提示"有错的配置已忽略"，并给出格式适配提示词里要写的配置目录、配置备份目录。
/// 文案与 CLI `--list-formats` 同出 `catalog`
#[tauri::command]
pub fn format_report() -> serde_json::Value {
    let set = ledata_core::load();
    let formats: Vec<serde_json::Value> = set
        .info()
        .into_iter()
        .map(|info| {
            serde_json::json!({
                "name": info.name,
                "priority": info.priority,
                "extensions": info.extensions,
                "source": if info.builtin { "内置".to_string() } else { info.file.display().to_string() },
            })
        })
        .collect();
    serde_json::json!({
        "dir": ledata_core::config_dir().map(|dir| dir.display().to_string()),
        // 安装目录里的内置配置目录；找不到时为 null（内置的格式都读不了，前端要提示）
        "builtin_dir": ledata_core::builtin_dir().map(|dir| dir.display().to_string()),
        "backup_dir": ledata_core::config_backup_dir().map(|dir| dir.display().to_string()),
        "formats": formats,
        "problems": set.problems.iter().map(|notice| notice.text("")).collect::<Vec<_>>(),
    })
}

/// GUI 打开单文件：返回 (JSON, warning)，前端 invoke 契约与重构前完全一致
#[tauri::command]
pub fn open_one_file(path: String) -> Result<(String, Option<String>), String> {
    match ledata_core::parse_file(std::path::Path::new(&path)) {
        Ok((chip_data, warning)) => Ok((serde_json::to_string(&chip_data).unwrap(), warning)),
        Err(e) => Err(e.to_string()),
    }
}

/// GUI 打开目录：解析在 core，事件 emit 属于 GUI 宿主层
#[tauri::command]
pub fn open_path(app: AppHandle, path: String) -> Result<String, String> {
    match ledata_core::parse_dir(std::path::Path::new(&path)) {
        Ok(outcome) => {
            if outcome.errors.len() != 0 {
                let error_text = outcome.errors.join("<br>");
                app.emit_to(EventTarget::any(), "fail-to-open", "以下文件的表格格式不受支持:<br>".to_string() + &error_text)
                    .unwrap();
            }
            if outcome.warnings.len() != 0 {
                let warn_text = outcome.warnings.join("<br>");
                app.emit_to(EventTarget::any(), "no-match-spc", warn_text)
                    .unwrap();
            }

            Ok(serde_json::to_string(&outcome.chips).unwrap())
        }
        Err(e) => Err(e.to_string()),
    }
}
