//! 电子表格读取器：xlsx / xls / xlsm / xlsb / ods，按扩展名分派。
//! 一个 sheet 是一个网格；读不出来的 sheet 跳过（calamine 的行为）。

use std::path::Path;

use calamine::{Reader, open_workbook_auto};

use super::ReaderError;
use crate::grid::Grid;

pub fn read(path: &Path) -> Result<Vec<Grid>, ReaderError> {
    let mut workbook = open_workbook_auto(path).map_err(ReaderError::Workbook)?;
    Ok(workbook
        .worksheets()
        .into_iter()
        .map(|(name, range)| {
            let mut grid = Grid::from(range);
            grid.name = Some(name);
            grid
        })
        .collect())
}
