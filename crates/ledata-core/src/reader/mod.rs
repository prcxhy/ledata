//! 读取层：按配置把文件读成统一网格。读取层之上的步骤只认 Grid，不认文件格式。
//!
//! 各读取器在"文件 → 网格"这一步各自保留原生语义：电子表格单元格沿用 calamine 的判定，
//! 文本字段在读取时按配置认数字，认不出的保持原文。之后不再重新解析数字。

mod spreadsheet;
mod text;

use std::path::Path;

use crate::format::FileReader;
use crate::grid::Grid;

/// 文件读不成网格的原因。引擎只关心"读不出"，具体原因留给宿主与配置调试
#[derive(Debug, thiserror::Error)]
pub enum ReaderError {
    #[error("文件读不出来：{0}")]
    Io(#[from] std::io::Error),
    #[error("电子表格打不开：{0}")]
    Workbook(#[source] calamine::Error),
    #[error("文本不是合法的 {0} 编码")]
    Encoding(&'static str),
}

/// 按配置的读取器把一个文件读成网格列表
pub fn read_grids(reader: &FileReader, path: &Path) -> Result<Vec<Grid>, ReaderError> {
    match reader {
        FileReader::Spreadsheet => spreadsheet::read(path),
        FileReader::Text(options) => text::read(path, options),
    }
}
