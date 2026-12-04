//! Coordinates of cells in a native note table, including imported row and column spans.
use crate::{Error, Result};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellArea {
    pub row: usize,
    pub column: usize,
    pub rows: usize,
    pub columns: usize,
}
pub struct NoteTableLayout {
    pub width: usize,
    pub anchors: Vec<Vec<CellArea>>,
}

impl NoteTableLayout {
    pub fn from_rows(rows: &[Value]) -> Result<Self> {
        let invalid = || Error::invalid(arx_i18n::tr!("Invalid table grid"));
        let mut occupied: Vec<usize> = Vec::new();
        let mut anchors = Vec::new();
        let mut width = None;
        for (r, row) in rows.iter().enumerate() {
            if row["type"] != "table_row" {
                return Err(invalid());
            }
            let cells = row["content"].as_array();
            if cells.is_none() && !row["content"].is_null() {
                return Err(invalid());
            }
            let mut column = 0;
            let mut anchor_row = Vec::new();
            for cell in cells.into_iter().flatten() {
                if !matches!(cell["type"].as_str(), Some("table_cell" | "table_header")) {
                    return Err(invalid());
                }
                let span = |key: &str| -> Result<usize> {
                    let n = &cell["attrs"][key];
                    if n.is_null() {
                        return Ok(1);
                    }
                    n.as_u64()
                        .and_then(|v| usize::try_from(v).ok())
                        .filter(|&v| v > 0)
                        .ok_or_else(invalid)
                };
                let height = span("rowspan")?;
                let count = span("colspan")?;
                while occupied.get(column).is_some_and(|&end| end > r) {
                    column += 1;
                }
                let end = column
                    .checked_add(count)
                    .filter(|v| *v <= 65536 && v.saturating_mul(rows.len()) <= 1_048_576)
                    .ok_or_else(invalid)?;
                let bottom = r
                    .checked_add(height)
                    .filter(|v| *v <= rows.len())
                    .ok_or_else(invalid)?;
                if occupied.len() < end {
                    occupied.resize(end, 0);
                }
                if occupied[column..end].iter().any(|&v| v > r) {
                    return Err(invalid());
                }
                occupied[column..end].fill(bottom);
                anchor_row.push(CellArea {
                    row: r,
                    column,
                    rows: height,
                    columns: count,
                });
                column = end;
            }
            if occupied.is_empty()
                || occupied.iter().any(|v| *v <= r)
                || width.is_some_and(|w| w != occupied.len())
            {
                return Err(invalid());
            }
            width = Some(occupied.len());
            anchors.push(anchor_row);
        }
        Ok(Self {
            width: width.ok_or_else(invalid)?,
            anchors,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellEdit {
    RowBefore,
    RowAfter,
    ColumnBefore,
    ColumnAfter,
    DeleteRow,
    DeleteColumn,
    RowUp,
    RowDown,
    ColumnLeft,
    ColumnRight,
    Merge,
    Split,
}
