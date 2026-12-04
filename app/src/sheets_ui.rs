use super::shared::{BlockStyle, SharedBlock, SharedBlockHandlers};
use super::{FieldRow, field, model};
use arx_collaboration::{Kind, Object, Replica, Worksheet};
use arx_core::runtime::ServicePlugin;
use arx_editor::{EditorExtension, SHEET_BLOCK, SheetsExtension, sheet_range};
use serde_json::Value;

const PREVIEW_ROWS: usize = 20;
const PREVIEW_LAST_COLUMN: u8 = b'H';

pub fn plugin() -> ServicePlugin {
    ServicePlugin::new("sheets", |ctx| {
        ctx.publish(SheetsExtension)?;
        ctx.contribute("arxs", crate::FileView::Workbook)?;
        ctx.contribute(SHEET_BLOCK, SharedBlockHandlers { draw, edit })
    })
    .requires::<EditorExtension>()
    .contributes::<crate::FileView>()
    .contributes::<SharedBlockHandlers>()
    .provides::<SheetsExtension>()
}

fn linked_book(replica: &Replica, block: &SharedBlock<'_>) -> super::Result<Object> {
    let path = block.item.raw["attrs"]["path"]
        .as_str()
        .ok_or(arx_i18n::tr!("No spreadsheet file specified"))?;
    if block.plugins["arxhub.sheets.embed"] != 1 {
        return Err(arx_i18n::tr!("{path} · unsupported block version"; path).into());
    }
    let mut matched = None;
    for id in replica.links(block.note)? {
        let book = replica.object(&id)?;
        if book.kind == Kind::Arxs && book.path == path && matched.replace(book).is_some() {
            return Err(arx_i18n::tr!("{path} · multiple spreadsheets use this path"; path).into());
        }
    }
    matched.ok_or_else(|| arx_i18n::tr!("{path} · linked spreadsheet unavailable"; path).into())
}

struct RangeCell {
    key: String,
    label: String,
    value: String,
    column: String,
    row: usize,
    row_id: Option<String>,
}

struct RangeView {
    sheet_id: Option<String>,
    rows: Vec<Vec<RangeCell>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CellKeys {
    Coordinate,
    Materialized,
}

impl RangeView {
    fn fields(self) -> Vec<FieldRow> {
        self.rows
            .into_iter()
            .map(|row| FieldRow {
                fields: model(
                    row.into_iter()
                        .map(|cell| field(&cell.key, &cell.label, &cell.value))
                        .collect(),
                ),
            })
            .collect()
    }

    fn cell(&self, key: &str) -> super::Result<&RangeCell> {
        self.rows
            .iter()
            .flatten()
            .find(|cell| cell.key == key)
            .ok_or_else(|| arx_i18n::tr!("Cell unavailable for editing").into())
    }
}

pub struct WorkbookPreview {
    pub name: String,
    pub range: String,
    pub height: u64,
    pub width: u64,
    pub columns: Vec<String>,
    pub rows: Vec<FieldRow>,
}

pub fn edit_workbook(replica: &mut Replica, id: &str, key: &str, value: &str) -> super::Result<()> {
    let (column, row) = key
        .split_at_checked(1)
        .ok_or(arx_i18n::tr!("Invalid cell address"))?;
    let position = row
        .parse::<usize>()
        .ok()
        .filter(|position| {
            (1..=PREVIEW_ROWS).contains(position)
                && !row.starts_with('0')
                && row.bytes().all(|byte| byte.is_ascii_digit())
        })
        .filter(|_| matches!(column.as_bytes(), [b'A'..=PREVIEW_LAST_COLUMN]))
        .ok_or(arx_i18n::tr!("Cell outside visible range"))?;
    replica.set_cell_position(id, None, position, column, value)?;
    Ok(())
}

/// Projects the active sheet's bounded editable preview and its actual dimensions.
pub fn workbook(replica: &Replica, book: &str) -> super::Result<WorkbookPreview> {
    if replica.object(book)?.kind != Kind::Arxs {
        return Err(arx_i18n::tr!("Object is not a spreadsheet").into());
    }
    let file: Value = serde_json::from_slice(&replica.file(book)?)?;
    let (id, name, grid) = if file["version"] == 2 {
        let id = file["active"]
            .as_str()
            .ok_or(arx_i18n::tr!("Active sheet not found"))?;
        let sheet = file["sheets"]
            .as_array()
            .and_then(|sheets| sheets.iter().find(|sheet| sheet["id"] == id))
            .ok_or(arx_i18n::tr!("Active sheet not found"))?;
        (
            Some(id.to_owned()),
            sheet["name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .unwrap_or(id),
            &sheet["sheet"],
        )
    } else {
        (None, arx_i18n::tr!("Sheet"), &file)
    };
    let (height, width) = dimensions(grid)?;
    let columns = width.min(u64::from(PREVIEW_LAST_COLUMN - b'A' + 1));
    let last_column = b'A' + (columns - 1) as u8;
    let range = format!(
        "A1:{}{}",
        char::from(last_column),
        height.min(PREVIEW_ROWS as u64)
    );
    let worksheet = Worksheet {
        id,
        name: name.into(),
        rows: replica.rows(book)?,
    };
    let view = grid_view(
        &worksheet,
        sheet_range(&range)
            .ok_or(arx_i18n::tr!("Invalid range"))?
            .into_iter(),
        grid,
        CellKeys::Coordinate,
    )?;
    Ok(WorkbookPreview {
        name: name.into(),
        range,
        height,
        width,
        columns: (b'A'..=last_column)
            .map(|column| char::from(column).to_string())
            .collect(),
        rows: view.fields(),
    })
}

fn draw(replica: &Replica, block: SharedBlock<'_>) -> super::Result<(String, Vec<FieldRow>)> {
    let book = linked_book(replica, &block)?;
    let attrs = &block.item.raw["attrs"];
    let view = range_view(replica, &book.id, attrs, block.style)
        .map_err(|error| format!("{} · {error}", book.path))?;
    let label = if block.style == BlockStyle::Local {
        format!(
            "{} · {}",
            attrs["sheet"].as_str().expect("checked range metadata"),
            attrs["range"].as_str().expect("checked range metadata")
        )
    } else {
        book.path
    };
    Ok((label, view.fields()))
}

fn edit(
    replica: &mut Replica,
    block: SharedBlock<'_>,
    key: &str,
    value: &str,
) -> super::Result<()> {
    let book = linked_book(replica, &block)?;
    let view = range_view(replica, &book.id, &block.item.raw["attrs"], block.style)?;
    let cell = view.cell(key)?;
    if block.style == BlockStyle::Local && value.encode_utf16().count() > 4096 {
        return Err(arx_i18n::tr!("Cell unavailable for editing").into());
    }
    if cell.value == value {
        return Ok(());
    }
    if let Some(row_id) = &cell.row_id {
        replica.set_cell_from_note(block.note, &book.id, row_id, &cell.column, value)?;
    } else {
        replica.set_cell_position_from_note(
            block.note,
            &book.id,
            view.sheet_id.as_deref(),
            cell.row,
            &cell.column,
            value,
        )?;
    }
    Ok(())
}

fn range_view(
    replica: &Replica,
    book: &str,
    attrs: &Value,
    style: BlockStyle,
) -> super::Result<RangeView> {
    let range = attrs["range"]
        .as_str()
        .and_then(sheet_range)
        .ok_or(arx_i18n::tr!("Invalid range"))?;
    let name = attrs["sheet"]
        .as_str()
        .ok_or(arx_i18n::tr!("Sheet unspecified"))?;
    let workbook: Value = serde_json::from_slice(&replica.file(book)?)?;
    let active_id = workbook["active"].as_str();
    let worksheet = replica
        .worksheets(book)?
        .into_iter()
        .find(|sheet| {
            if style == BlockStyle::Shared {
                sheet.id.is_none() || (sheet.id.as_deref() == active_id && sheet.name == name)
            } else {
                name.is_empty() || sheet.name == name
            }
        })
        .ok_or(match style {
            BlockStyle::Local => arx_i18n::tr!("Sheet not found"),
            BlockStyle::Shared => arx_i18n::tr!("Only the active sheet is supported here"),
        })?;
    let grid = match &worksheet.id {
        Some(id) => &workbook["sheets"]
            .as_array()
            .and_then(|sheets| sheets.iter().find(|sheet| sheet["id"] == *id))
            .ok_or(arx_i18n::tr!("Sheet not found"))?["sheet"],
        None => &workbook,
    };
    let keys = match style {
        BlockStyle::Local => CellKeys::Coordinate,
        BlockStyle::Shared => CellKeys::Materialized,
    };
    grid_view(&worksheet, range.into_iter(), grid, keys)
}

fn dimensions(grid: &Value) -> super::Result<(u64, u64)> {
    let height = grid["rows"]
        .as_u64()
        .filter(|value| *value > 0)
        .ok_or(arx_i18n::tr!("Invalid row count"))?;
    let width = grid["columns"]
        .as_u64()
        .filter(|value| *value > 0)
        .ok_or(arx_i18n::tr!("Invalid column count"))?;
    Ok((height, width))
}

fn grid_view(
    worksheet: &Worksheet,
    range: impl Iterator<Item = (usize, Vec<String>)>,
    grid: &Value,
    keys: CellKeys,
) -> super::Result<RangeView> {
    let (height, width) = dimensions(grid)?;
    let mut rows = Vec::new();
    for (index, columns) in range {
        if index as u64 > height
            || columns.iter().any(|column| {
                column
                    .bytes()
                    .fold(0, |number, byte| number * 26 + u64::from(byte - b'A' + 1))
                    > width
            })
        {
            return Err(arx_i18n::tr!("Range exceeds sheet bounds").into());
        }
        let row = worksheet.rows.get(index - 1);
        if keys == CellKeys::Materialized && row.is_none() {
            return Err(arx_i18n::tr!("Range contains a row that has not been created yet").into());
        }
        rows.push(
            columns
                .into_iter()
                .map(|column| {
                    let label = format!("{column}{index}");
                    let row_id = row.map(|row| row.id.clone());
                    let key = match &row_id {
                        Some(row_id) if keys != CellKeys::Coordinate => {
                            format!("{row_id}:{column}")
                        }
                        _ => label.clone(),
                    };
                    let value = row
                        .and_then(|row| row.cells.get(&column))
                        .cloned()
                        .unwrap_or_default();
                    RangeCell {
                        key,
                        label,
                        value,
                        column,
                        row: index,
                        row_id,
                    }
                })
                .collect(),
        );
    }
    Ok(RangeView {
        sheet_id: worksheet.id.clone(),
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use slint::Model;

    #[test]
    fn standalone_workbook_and_embed_edit_the_same_replica_with_separate_undo()
    -> super::super::Result<()> {
        let mut replica = Replica::new();
        let note = replica.create(
            "Заметка.arx",
            include_bytes!("../../editor/fixtures/Заметка.arx"),
        )?;
        let mut source: Value =
            serde_json::from_slice(include_bytes!("../../editor/fixtures/План.arxs"))?;
        source["sheets"][0]["sheet"]["formats"] = json!({"A1": {"kind": "text"}});
        source["sheets"][0]["sheet"]["cells"]["Z1"] = json!("=SUM(B2:B4)");
        source["sheets"].as_array_mut().unwrap().push(json!({
            "id": "future", "name": "Будущее", "sheet": {
                "version": 1, "rows": 2, "columns": 2, "cells": {}, "opaque": [1, null]
            }
        }));
        let book = replica.create("План.arxs", &serde_json::to_vec(&source)?)?;
        replica.link(&note, &book)?;
        let preview = workbook(&replica, &book)?;
        assert_eq!(preview.name, "План");
        assert_eq!(preview.range, "A1:H20");
        assert_eq!((preview.height, preview.width), (1000, 26));
        assert_eq!(preview.columns, ["A", "B", "C", "D", "E", "F", "G", "H"]);
        assert_eq!(preview.rows.len(), PREVIEW_ROWS);
        let last = preview.rows.last().unwrap().fields.row_data(7).unwrap();
        assert_eq!(last.key, "H20");
        assert_eq!(last.value, "");

        let note_file: Value = serde_json::from_slice(&replica.file(&note)?)?;
        let contents = replica.note_blocks(&note)?;
        let embedded = SharedBlock {
            note: &note,
            plugins: &note_file["plugins"],
            item: &contents[1],
            style: BlockStyle::Local,
        };
        edit(&mut replica, embedded, "B2", "7")?;
        assert_eq!(
            workbook(&replica, &book)?.rows[1]
                .fields
                .row_data(1)
                .unwrap()
                .value,
            "7"
        );
        edit_workbook(&mut replica, &book, &last.key, "н")?;
        edit_workbook(&mut replica, &book, &last.key, "новое")?;
        for rejected in ["I1", "A21", "A0", "A01", "A+1", "AA1", "я1", "A1:B2"] {
            assert!(edit_workbook(&mut replica, &book, rejected, "потеря").is_err());
        }
        assert!(replica.undo_local_for(&note)?);
        assert!(replica.undo_local_for(&book)?);
        source["sheets"][0]["sheet"]["cells"]["H20"] = json!("н");
        assert_eq!(
            serde_json::from_slice::<Value>(&replica.file(&book)?)?,
            source
        );
        assert!(replica.undo_local_for(&book)?);
        source["sheets"][0]["sheet"]["cells"]
            .as_object_mut()
            .unwrap()
            .remove("H20");
        assert_eq!(
            serde_json::from_slice::<Value>(&replica.file(&book)?)?,
            source
        );
        Ok(())
    }

    #[test]
    fn standalone_sheet_v1_uses_actual_dimensions_and_retains_unknown_fields()
    -> super::super::Result<()> {
        let mut replica = Replica::new();
        let mut source = json!({
            "version": 1, "rows": 2, "columns": 2, "cells": {"A1": "исходное"},
            "active": "unknown extension", "custom": {"untouched": [1,2]}
        });
        let book = replica.create("old.arxs", &serde_json::to_vec(&source)?)?;
        let preview = workbook(&replica, &book)?;
        assert_eq!(preview.name, "Sheet");
        assert_eq!(preview.range, "A1:B2");
        assert_eq!((preview.height, preview.width), (2, 2));
        assert_eq!(preview.columns, ["A", "B"]);
        assert_eq!(preview.rows.len(), 2);
        assert_eq!(preview.rows[1].fields.row_count(), 2);
        assert!(edit_workbook(&mut replica, &book, "B3", "outside").is_err());
        assert!(edit_workbook(&mut replica, &book, "C1", "outside").is_err());
        edit_workbook(&mut replica, &book, "B2", "сохранилось")?;
        source["cells"]["B2"] = json!("сохранилось");
        assert_eq!(
            serde_json::from_slice::<Value>(&replica.file(&book)?)?,
            source
        );
        Ok(())
    }

    #[test]
    fn standalone_edit_leaves_unknown_inactive_sheet_untouched() -> super::super::Result<()> {
        let mut replica = Replica::new();
        let mut source: Value =
            serde_json::from_slice(include_bytes!("../../editor/fixtures/План.arxs"))?;
        source["sheets"].as_array_mut().unwrap().push(json!({
            "id": "future", "name": "Будущее", "sheet": {"version": 90, "opaque": [1, null]}
        }));
        let book = replica.create("План.arxs", &serde_json::to_vec(&source)?)?;
        assert_eq!(workbook(&replica, &book)?.rows.len(), PREVIEW_ROWS);
        edit_workbook(&mut replica, &book, "A5", "новое")?;
        source["sheets"][0]["sheet"]["cells"]["A5"] = json!("новое");
        assert_eq!(
            serde_json::from_slice::<Value>(&replica.file(&book)?)?,
            source
        );
        Ok(())
    }
}
