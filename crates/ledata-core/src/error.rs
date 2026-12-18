use thiserror::Error;

use crate::engine::{Attempt, ParseError};

/// 错误文案与原 GUI（tauri command 返回的 String）逐字一致；`attempts` 是给诊断用的结构化信息
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("{file} 表格的格式不受支持")]
    UnsupportedFormat { file: String, attempts: Vec<Attempt> },
    /// 配置对得上，但数据本身有问题（例如器件编号重复）。文案与上一条同出一式，括号里是说给用户的原因
    #[error("{message}")]
    InvalidData { message: String },
    #[error("该目录为空")]
    EmptyDir,
    #[error("该目录下没有找到符合支持格式的数据表格")]
    NoSupportedData,
}

impl CoreError {
    /// 引擎的解析失败 → 入口层的错误。`stem` 是文件名主干，文案由引擎给出
    pub fn from_parse(stem: &str, error: ParseError) -> Self {
        match error {
            ParseError::NotApplicable(attempts) => CoreError::UnsupportedFormat { file: stem.to_string(), attempts },
            ParseError::Data(_) => CoreError::InvalidData { message: error.message(stem) },
        }
    }
}
