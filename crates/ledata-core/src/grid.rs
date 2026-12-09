//! 统一单元格网格。读取层把任何文件读成 Grid，之后的原子操作只认 Grid、不认文件格式。

use calamine::{Data, DataType, Range};

/// 单元格。电子表格单元格保留 calamine 的原值，"是不是数值""是不是文本"沿用 calamine 自己的判定；
/// 文本单元格在读取时已经判定过，非数字即记为 Text。
#[derive(Debug, Clone, Default)]
pub enum Cell {
    #[default]
    Empty,
    Num(f64),
    Text(String),
    Sheet(Data),
}

impl Cell {
    pub fn is_empty(&self) -> bool {
        matches!(self, Cell::Empty | Cell::Sheet(Data::Empty))
    }

    /// 无法判定为数值时返回 None（调用方按 0 处理）
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Cell::Empty => None,
            Cell::Num(v) => Some(*v),
            Cell::Text(s) => s.parse::<f64>().ok(),
            Cell::Sheet(d) => d.as_f64(),
        }
    }

    /// 只有数值和文本能转成字符串；空单元格、布尔、日期都是 None
    pub fn as_text(&self) -> Option<String> {
        match self {
            Cell::Empty => None,
            Cell::Num(v) => Some(v.to_string()),
            Cell::Text(s) => Some(s.clone()),
            Cell::Sheet(d) => d.as_string(),
        }
    }
}

/// 一个网格：电子表格的一个 sheet，或文本文件的一节
#[derive(Debug, Clone, Default)]
pub struct Grid {
    /// sheet 名；文本网格为 None
    pub name: Option<String>,
    /// 每行等宽，越界的位置视为空单元格
    pub rows: Vec<Vec<Cell>>,
}

impl Grid {
    pub fn height(&self) -> usize {
        self.rows.len()
    }

    pub fn width(&self) -> usize {
        self.rows.first().map_or(0, |row| row.len())
    }

    pub fn cell(&self, row: usize, col: usize) -> &Cell {
        static EMPTY: Cell = Cell::Empty;
        self.rows.get(row).and_then(|r| r.get(col)).unwrap_or(&EMPTY)
    }
}

impl From<Range<Data>> for Grid {
    fn from(range: Range<Data>) -> Self {
        // 坐标从已用区域的左上角起算（相对坐标）
        Grid { name: None, rows: range.rows().map(|row| row.iter().cloned().map(Cell::Sheet).collect()).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_cell_keeps_calamine_coercion() {
        assert_eq!(Cell::Sheet(Data::Float(1.5)).as_f64(), Some(1.5));
        assert_eq!(Cell::Sheet(Data::Bool(true)).as_f64(), Some(1.0));
        // 文本型数字会被解析成数值
        assert_eq!(Cell::Sheet(Data::String("2.5".into())).as_f64(), Some(2.5));
        assert_eq!(Cell::Sheet(Data::String("abc".into())).as_f64(), None);
        // 转文本只对数值和字符串有效
        assert_eq!(Cell::Sheet(Data::Int(7)).as_text().as_deref(), Some("7"));
        assert_eq!(Cell::Sheet(Data::Bool(true)).as_text(), None);
        assert!(Cell::Sheet(Data::Empty).is_empty());
    }

    #[test]
    fn text_cell_uses_standard_parse() {
        assert_eq!(Cell::Text("1e-7".into()).as_f64(), Some(1e-7));
        assert_eq!(Cell::Text(" 1.5".into()).as_f64(), None);
        assert_eq!(Cell::Text(String::new()).as_f64(), None);
    }

    #[test]
    fn out_of_range_is_empty() {
        let grid = Grid { name: None, rows: vec![vec![Cell::Num(1.0)]] };
        assert_eq!((grid.height(), grid.width()), (1, 1));
        assert!(grid.cell(0, 5).is_empty());
        assert!(grid.cell(9, 0).is_empty());
    }
}
