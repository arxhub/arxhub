use crate::{Error, Replica, Result, Row, format};
use automerge::{ObjId, ObjType, ReadDoc, Value as AmValue, transaction::Transactable};
use serde_json::Value;

// Virtual rows follow the list of materialized rows. Their offsets stay stable when that list changes.
const TAIL_ROWS: &str = "tail-cell:";

pub(crate) struct CellRegister {
    pub fields: ObjId,
    pub key: String,
    pub original: Option<String>,
}

impl Replica {
    /// Edits a 1-based position with local undo attached to the workbook.
    pub fn set_cell_position(
        &mut self,
        book: &str,
        sheet_id: Option<&str>,
        row: usize,
        column: &str,
        value: &str,
    ) -> Result<()> {
        let row_id = self.workbook_row_at(book, sheet_id, row)?;
        self.edit_cell_with_undo(book, book, &row_id, column, value)
    }

    /// Edits a 1-based position in the active sheet or a named worksheet of a linked workbook.
    pub fn set_cell_position_from_note(
        &mut self,
        note: &str,
        book: &str,
        sheet_id: Option<&str>,
        row: usize,
        column: &str,
        value: &str,
    ) -> Result<()> {
        self.require_linked_book(note, book)?;
        let row_id = self.workbook_row_at(book, sheet_id, row)?;
        self.edit_cell_with_undo(note, book, &row_id, column, value)
    }

    fn workbook_row_at(&self, book: &str, sheet_id: Option<&str>, row: usize) -> Result<String> {
        let source = self.template(book)?;
        let (sheet, active) = format::select_sheet(&source, sheet_id)?;
        if row == 0 || (row > format::dimensions(sheet)? && !active) {
            return Err(Error::invalid("cell address is outside the worksheet"));
        }
        let row_id = if active {
            let list = self.row_list(book)?;
            match self.doc.get(&list, row - 1)? {
                Some((AmValue::Object(ObjType::Map), entry)) => self.string(&entry, "id")?,
                None if row <= format::dimensions(sheet)? || row <= self.rows(book)?.len() => {
                    format!("tail:{}", row - self.doc.length(&list))
                }
                None => return Err(Error::invalid("cell address is outside the worksheet")),
                Some(_) => return Err(Error::invalid("invalid worksheet row")),
            }
        } else {
            format!("sheet:{row}:{}", sheet_id.expect("named worksheet"))
        };
        Ok(row_id)
    }

    pub(crate) fn require_linked_book(&self, note: &str, book: &str) -> Result<()> {
        self.require_note(note)?;
        if !self.links(note)?.iter().any(|target| target == book) {
            return Err(Error::invalid("workbook is not linked from this note"));
        }
        Ok(())
    }

    pub(crate) fn cell_register(
        &self,
        book: &str,
        row: &str,
        column: &str,
    ) -> Result<CellRegister> {
        let source = self.template(book)?;
        let (fields, key, original, sheet) = if let Some(offset) = row.strip_prefix("tail:") {
            let offset = row_number(offset)?;
            let row = self.doc.length(self.row_list(book)?) + offset;
            let (sheet, _) = format::select_sheet(&source, None)?;
            if row > 10_000 || (row > format::dimensions(sheet)? && row > self.rows(book)?.len()) {
                return Err(Error::invalid("cell address is outside the worksheet"));
            }
            (
                self.entry(book)?,
                format!("{TAIL_ROWS}{column}{offset}"),
                None,
                sheet,
            )
        } else if let Some(named) = row.strip_prefix("sheet:") {
            let (position, sheet_id) = named.split_once(':').ok_or_else(invalid_row)?;
            let position = row_number(position)?;
            let (sheet, active) = format::select_sheet(&source, Some(sheet_id))?;
            if active || position > format::dimensions(sheet)? {
                return Err(invalid_row());
            }
            let address = format!("{column}{position}");
            let cells = sheet["cells"]
                .as_object()
                .filter(|_| sheet["version"] == 1)
                .ok_or_else(|| Error::invalid("invalid worksheet cells"))?;
            let original = cells
                .get(&address)
                .map(|cell| {
                    cell.as_str()
                        .ok_or_else(|| Error::invalid("invalid cell value"))
                })
                .transpose()?
                .filter(|text| !text.is_empty())
                .map(str::to_owned);
            (
                self.entry(book)?,
                format!("{}{address}", sheet_prefix(sheet_id)),
                original,
                sheet,
            )
        } else {
            let (sheet, _) = format::select_sheet(&source, None)?;
            (self.cell_map(book, row)?, column.into(), None, sheet)
        };
        let columns = format::sheet_columns(sheet)?;
        if format::column_number(column).is_none_or(|number| number > columns) {
            return Err(Error::invalid("invalid cell address"));
        }
        Ok(CellRegister {
            fields,
            key,
            original,
        })
    }

    pub(crate) fn tail_rows(&self, book: &str, rows: &mut Vec<Row>) -> Result<()> {
        let base = rows.len();
        for (column, offset, value) in self.sparse_cells(book, TAIL_ROWS)? {
            if value.is_empty() {
                continue;
            }
            let position = base + offset;
            if position > 10_000 {
                return Err(Error::invalid(
                    "merged workbook exceeds the worksheet row limit",
                ));
            }
            while rows.len() < position {
                rows.push(Row {
                    id: format!("tail:{}", rows.len() - base + 1),
                    cells: Default::default(),
                });
            }
            rows[position - 1].cells.insert(column, value);
        }
        Ok(())
    }

    pub(crate) fn project_named_sheet(
        &self,
        book: &str,
        id: &str,
        sheet: &mut Value,
    ) -> Result<()> {
        let edits = self.sparse_cells(book, &sheet_prefix(id))?;
        if edits.is_empty() {
            return Ok(());
        }
        let cells = sheet["cells"]
            .as_object_mut()
            .ok_or_else(|| Error::invalid("invalid workbook cells"))?;
        for (column, row, value) in edits {
            let address = format!("{column}{row}");
            if value.is_empty() {
                cells.remove(&address);
            } else {
                cells.insert(address, Value::String(value));
            }
        }
        Ok(())
    }

    fn sparse_cells(&self, book: &str, prefix: &str) -> Result<Vec<(String, usize, String)>> {
        let entry = self.entry(book)?;
        self.doc
            .keys(&entry)
            .filter_map(|key| {
                let address = key.strip_prefix(prefix)?;
                Some((|| {
                    let (column, row) = format::address(address)
                        .ok_or_else(|| Error::invalid("invalid stored worksheet address"))?;
                    Ok((column.into(), row, self.string(&entry, &key)?))
                })())
            })
            .collect()
    }

    pub(crate) fn write_register(
        &mut self,
        register: &CellRegister,
        value: Option<&str>,
    ) -> Result<()> {
        let current = self.doc.get_all(&register.fields, &register.key)?;
        if (value.is_none() && current.is_empty())
            || matches!(&current[..], [(previous, _)] if previous.as_str() == value)
        {
            return Ok(());
        }
        if let Some(value) = value {
            self.doc.put(&register.fields, &register.key, value)?;
        } else {
            self.doc.delete(&register.fields, &register.key)?;
        }
        Ok(())
    }
}

fn sheet_prefix(id: &str) -> String {
    format!("sheet-cell:{}:{id}:", id.len())
}

fn row_number(row: &str) -> Result<usize> {
    row.parse::<usize>()
        .ok()
        .filter(|position| {
            (1..=10_000).contains(position)
                && !row.starts_with('0')
                && row.bytes().all(|byte| byte.is_ascii_digit())
        })
        .ok_or_else(invalid_row)
}

fn invalid_row() -> Error {
    Error::invalid("worksheet row was not found")
}
