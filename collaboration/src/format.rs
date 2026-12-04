use crate::{Error, FormatRead, FormatWrite, Kind, ObjectFormat, Result, Row, notes};
use automerge::{ObjType, ReadDoc, transaction::Transactable};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Cells = BTreeMap<String, String>;

fn note_source(bytes: &[u8]) -> Result<Value> {
    let source: Value = serde_json::from_slice(bytes)?;
    if source["version"] != 1
        || source["doc"]["type"] != "doc"
        || !source["doc"]["content"].is_array()
    {
        return Err(Error::invalid("invalid .arx envelope"));
    }
    Ok(source)
}

pub(crate) struct Note;
pub(crate) struct Workbook;

pub struct Worksheet {
    pub id: Option<String>,
    pub name: String,
    pub rows: Vec<Row>,
}

impl crate::Replica {
    /// Reads all worksheets with stable IDs for the rows that contain cells.
    pub fn worksheets(&self, book: &str) -> Result<Vec<Worksheet>> {
        let source = serde_json::from_slice(&self.file(book)?)?;
        let Some(active) = sheet_index(&source)? else {
            return Ok(vec![Worksheet {
                id: None,
                name: String::new(),
                rows: self.rows(book)?,
            }]);
        };
        let sheets = source["sheets"].as_array().expect("checked by sheet_index");
        let mut ids = BTreeSet::new();
        sheets
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let id = sheet_id(item, &mut ids)?;
                let rows = if index == active {
                    self.rows(book)?
                } else {
                    workbook_rows(&item["sheet"])?
                        .into_iter()
                        .enumerate()
                        .map(|(offset, cells)| Row {
                            id: format!("sheet:{}:{id}", offset + 1),
                            cells,
                        })
                        .collect()
                };
                Ok(Worksheet {
                    id: Some(id.into()),
                    name: item["name"].as_str().unwrap_or(id).into(),
                    rows,
                })
            })
            .collect()
    }
}

impl ObjectFormat for Note {
    fn extension(&self) -> &'static str {
        "arx"
    }
    fn kind(&self) -> Kind {
        Kind::Arx
    }

    fn import(&self, object: FormatWrite<'_>, bytes: &[u8]) -> Result<()> {
        let source = note_source(bytes)?;
        let replica = object.replica;
        replica
            .doc
            .put(&object.object, "template", source.to_string())?;
        for block in notes::blocks(object.id, &source)? {
            if let Some((text, marks)) = notes::rich_text(block.raw) {
                replica.seed_text(&object.object, &block.id, &text, marks)?;
            }
        }
        Ok(())
    }

    fn project(&self, object: FormatRead<'_>) -> Result<Vec<u8>> {
        let replica = object.replica;
        let mut source = replica.block_template(object.id)?;
        let mut edits = Vec::new();
        for block in notes::blocks(object.id, &source)? {
            if let Some((original, original_marks)) = notes::rich_text(block.raw)
                && let Some(id) = replica.paragraph_storage(object.id, &block)?
            {
                let text = replica.doc.text(&id)?;
                let marks = replica.doc.marks(&id)?;
                if text != original
                    || !notes::same_marks(&marks, &original_marks, text.chars().count())
                {
                    edits.push((block.path, text, marks));
                }
            }
        }
        for (path, text, marks) in edits {
            notes::with_marks(notes::at_mut(&mut source, &path), &text, &marks)?;
        }
        let links = replica.named_object(&object.object, "links", ObjType::Map)?;
        let aliases = replica
            .doc
            .keys(&links)
            .map(|target| {
                Ok((
                    replica.string(&links, &target)?,
                    replica.object(&target)?.path,
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        if !aliases.is_empty() {
            let refs = notes::blocks(object.id, &source)?
                .into_iter()
                .filter_map(|block| {
                    book_path(block.raw)
                        .and_then(|path| aliases.get(path))
                        .map(|target| (block.path, target))
                })
                .collect::<Vec<_>>();
            for (path, target) in refs {
                notes::at_mut(&mut source, &path)["attrs"]["path"] = Value::String(target.clone());
            }
        }
        Ok(serde_json::to_vec_pretty(&source)?)
    }

    fn apply_external(&self, object: FormatWrite<'_>, bytes: &[u8]) -> Result<()> {
        let replica = object.replica;
        let id = object.id;
        let mut current = note_source(&replica.file(id)?)?;
        let mut external = note_source(bytes)?;
        let old = notes::blocks(id, &current)?;
        let new = notes::blocks(id, &external)?;
        let structural = old.len() != new.len()
            || old.iter().zip(&new).any(|(before, after)| {
                before.path != after.path
                    || before.raw["type"] != after.raw["type"]
                    || notes::explicit_id(after.raw).is_some_and(|id| {
                        id != before.id && Some(id) != notes::explicit_id(before.raw)
                    })
            });
        if replica.has_block_edits(id)?
            || old.iter().zip(&new).any(|(before, after)| {
                before.raw != after.raw
                    && (before.plain().is_none() || after.plain().is_none())
                    && (notes::rich_text(before.raw).is_some()
                        || notes::rich_text(after.raw).is_some())
            })
        {
            if structural {
                check_structural(&new)?;
            } else {
                check_legacy_move(id, &old, &new)?;
                let ids = old
                    .iter()
                    .zip(&new)
                    .filter(|(_, after)| notes::explicit_id(after.raw).is_none())
                    .map(|(before, after)| (after.path.clone(), before.id.clone()))
                    .collect::<Vec<_>>();
                for (path, id) in ids {
                    let block = notes::at_mut(&mut external, &path);
                    if block["attrs"].is_object() || block["attrs"].is_null() {
                        notes::set_id(block, &id)?;
                    }
                }
            }
            return replica.apply_block_external(id, &current, &external);
        }
        if structural {
            check_structural(&new)?;
            replica.bind_legacy_paragraphs(id, &old)?;
        } else {
            check_legacy_move(id, &old, &new)?;
        }

        let old_by_id: BTreeMap<_, _> =
            old.iter().map(|block| (block.id.as_str(), block)).collect();
        let mut applied = Vec::new();
        let mut old_paragraphs = Vec::new();
        for (index, after) in new.iter().enumerate() {
            let before = if structural {
                old_by_id.get(after.id.as_str()).copied()
            } else {
                Some(&old[index])
            };
            let text = after.plain();
            let authored_id = before.and_then(|block| notes::explicit_id(block.raw));
            let mut managed_text = false;
            if let Some(before) = before {
                let old_text = before.plain();
                if before.raw["type"] != after.raw["type"] || old_text.is_some() != text.is_some() {
                    return Err(Error::invalid("existing block changes its format"));
                }
                if let Some(text) = &text {
                    if let Some(paragraph) = replica.paragraph_storage(id, before)? {
                        replica.doc.update_text(&paragraph, text)?;
                        managed_text = true;
                    } else if old_text.as_ref() != Some(text) {
                        replica.new_paragraph(&object.object, &before.id, text)?;
                        managed_text = true;
                    }
                    if managed_text {
                        old_paragraphs.push(before.path.clone());
                    }
                }
            } else if let Some(text) = &text {
                replica.new_paragraph(&object.object, &after.id, text)?;
                managed_text = true;
            }
            applied.push((
                after.path.clone(),
                managed_text,
                authored_id.map(str::to_owned),
            ));
        }
        for path in old_paragraphs {
            notes::replace_paragraph(notes::at_mut(&mut current, &path), "");
        }
        for (path, plain, authored_id) in applied {
            let block = notes::at_mut(&mut external, &path);
            if let Some(previous_id) = authored_id
                && notes::explicit_id(block).is_none()
            {
                notes::set_id(block, &previous_id)?;
            }
            if plain {
                notes::replace_paragraph(block, "");
            }
        }
        if current != external {
            replica
                .doc
                .put(object.object, "template", external.to_string())?;
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn referenced_paths(&self, object: FormatRead<'_>) -> Result<Vec<String>> {
        let id = object.id;
        let source = note_source(&self.project(object)?)?;
        Ok(notes::blocks(id, &source)?
            .into_iter()
            .filter_map(|block| book_path(block.raw))
            .map(str::to_owned)
            .collect())
    }

    fn equivalent(&self, left: &[u8], right: &[u8]) -> bool {
        same_json(left, right)
    }
}

impl ObjectFormat for Workbook {
    fn extension(&self) -> &'static str {
        "arxs"
    }
    fn kind(&self) -> Kind {
        Kind::Arxs
    }

    fn import(&self, object: FormatWrite<'_>, bytes: &[u8]) -> Result<()> {
        let source: Value = serde_json::from_slice(bytes)?;
        let rows = workbook_rows(&source)?;
        let replica = object.replica;
        replica
            .doc
            .put(&object.object, "template", source.to_string())?;
        let list = replica
            .doc
            .put_object(&object.object, "rows", ObjType::List)?;
        for (index, cells) in rows.iter().enumerate() {
            replica.add_row(&list, index, cells)?;
        }
        Ok(())
    }

    fn project(&self, object: FormatRead<'_>) -> Result<Vec<u8>> {
        let mut source = object.replica.template(object.id)?;
        replace_workbook_rows(&mut source, &object.replica.rows(object.id)?)?;
        if let Some(active) = sheet_index(&source)? {
            let sheets = source["sheets"]
                .as_array_mut()
                .expect("checked by sheet_index");
            for (index, item) in sheets.iter_mut().enumerate() {
                if index != active
                    && let Some(id) = item["id"].as_str().map(str::to_owned)
                    && let Some(sheet) = item.get_mut("sheet")
                {
                    object.replica.project_named_sheet(object.id, &id, sheet)?;
                }
            }
        }

        Ok(serde_json::to_vec_pretty(&source)?)
    }

    fn apply_external(&self, object: FormatWrite<'_>, bytes: &[u8]) -> Result<()> {
        let replica = object.replica;
        let id = object.id;
        let mut current = serde_json::from_slice(&replica.file(id)?)?;
        let mut external = serde_json::from_slice(bytes)?;
        let old = replica.rows(id)?;
        let new = workbook_rows(&external)?;
        if new.len() > old.len() {
            return Err(Error::invalid("external row identity cannot be inferred"));
        }
        let mut edits = Vec::new();
        check_sheet_edits(old, new, &mut edits)?;
        replace_workbook_rows(&mut current, &[])?;
        replace_workbook_rows(&mut external, &[])?;
        check_named_sheet_edits(&mut current, &mut external, &mut edits)?;
        if current != external {
            return Err(Error::invalid("external workbook metadata changed"));
        }
        for (row, column, value) in edits {
            replica.write_cell(id, &row, &column, &value)?;
        }
        Ok(())
    }

    fn equivalent(&self, left: &[u8], right: &[u8]) -> bool {
        same_json(left, right)
    }
}

type CellEdits = Vec<(String, String, String)>;

fn check_named_sheet_edits(
    current: &mut Value,
    external: &mut Value,
    edits: &mut CellEdits,
) -> Result<()> {
    let Some(active) = sheet_index(current)? else {
        return Ok(());
    };
    if sheet_index(external)? != Some(active) {
        return Err(Error::invalid("external workbook active sheet changed"));
    }
    let old = current["sheets"].as_array_mut().expect("checked workbook");
    let new = external["sheets"].as_array_mut().expect("checked workbook");
    if old.len() != new.len() {
        return Err(Error::invalid("external workbook sheet count changed"));
    }

    // Unknown or unsupported sheets are left untouched when nothing in them changed.
    for index in 0..old.len() {
        if index == active || old[index]["sheet"]["cells"] == new[index]["sheet"]["cells"] {
            continue;
        }
        let id = old[index]["id"]
            .as_str()
            .filter(|id| !id.is_empty() && new[index]["id"].as_str() == Some(id))
            .ok_or_else(|| Error::invalid("external worksheet identity cannot be inferred"))?;
        let old_sheet = &old[index]["sheet"];
        let new_sheet = &new[index]["sheet"];
        let mut rows = workbook_rows(old_sheet)?;
        let changed = workbook_rows(new_sheet)?;
        rows.resize_with(rows.len().max(changed.len()), Cells::new);
        let rows = rows
            .into_iter()
            .enumerate()
            .map(|(index, cells)| Row {
                id: format!("sheet:{}:{id}", index + 1),
                cells,
            })
            .collect();

        check_sheet_edits(rows, changed, edits)?;
        old[index]["sheet"]["cells"] = json!({});
        new[index]["sheet"]["cells"] = json!({});
    }
    Ok(())
}

fn check_sheet_edits(old: Vec<Row>, mut new: Vec<Cells>, edits: &mut CellEdits) -> Result<()> {
    new.resize_with(old.len(), Cells::new);
    let positions: BTreeMap<_, _> = old
        .iter()
        .enumerate()
        .filter(|(_, row)| row.cells.values().any(|text| !text.is_empty()))
        .map(|(index, row)| (&row.cells, index))
        .collect();
    for (index, row) in new.iter().enumerate() {
        if old[index].cells != *row
            && positions
                .get(row)
                .is_some_and(|position| *position != index && new[*position] != *row)
        {
            return Err(Error::invalid("external row move is ambiguous"));
        }
        let before = &old[index];
        for column in before
            .cells
            .keys()
            .chain(row.keys())
            .collect::<BTreeSet<_>>()
        {
            if before.cells.get(column) != row.get(column) {
                edits.push((
                    before.id.clone(),
                    column.clone(),
                    row.get(column).cloned().unwrap_or_default(),
                ));
            }
        }
    }
    Ok(())
}

fn book_path(block: &Value) -> Option<&str> {
    if block["type"] != "spreadsheet_embed" {
        return None;
    }
    block["attrs"]["path"]
        .as_str()
        .filter(|path| path.ends_with(".arxs"))
}

fn same_json(left: &[u8], right: &[u8]) -> bool {
    left == right
        || matches!(
            (serde_json::from_slice::<Value>(left), serde_json::from_slice::<Value>(right)),
            (Ok(left), Ok(right)) if left == right
        )
}

fn check_structural(blocks: &[notes::Block<'_>]) -> Result<()> {
    let ids = blocks
        .iter()
        .map(|block| notes::explicit_id(block.raw))
        .collect::<Option<BTreeSet<_>>>();
    if ids.is_none_or(|ids| ids.len() != blocks.len()) {
        return Err(Error::invalid(
            "structural document edits require unique arxId on each block",
        ));
    }
    Ok(())
}

fn check_legacy_move(note: &str, old: &[notes::Block<'_>], new: &[notes::Block<'_>]) -> Result<()> {
    // When the raw file carries no IDs, a visible move must not be reinterpreted as text edits.
    let moved = new.iter().enumerate().any(|(index, block)| {
        notes::explicit_id(block.raw).is_none()
            && block.raw != old[index].raw
            && old
                .iter()
                .zip(new)
                .enumerate()
                .any(|(old_index, (prior, next))| {
                    old_index != index && prior.raw == block.raw && prior.raw != next.raw
                })
    });
    if moved {
        return Err(Error::invalid(format!(
            "legacy block movement is ambiguous in note {note}"
        )));
    }
    Ok(())
}

fn sheet_index(source: &Value) -> Result<Option<usize>> {
    match source["version"].as_u64() {
        Some(1) => Ok(None),
        Some(2) => source["sheets"]
            .as_array()
            .and_then(|sheets| {
                sheets
                    .iter()
                    .position(|sheet| sheet["id"] == source["active"])
            })
            .map(Some)
            .ok_or_else(|| Error::invalid("workbook active sheet is missing")),
        _ => Err(Error::invalid("invalid .arxs envelope")),
    }
}

fn sheet_id<'a>(item: &'a Value, seen: &mut BTreeSet<&'a str>) -> Result<&'a str> {
    item["id"]
        .as_str()
        .filter(|id| !id.is_empty() && seen.insert(id))
        .ok_or_else(|| Error::invalid("missing or duplicate worksheet id"))
}

pub(crate) fn select_sheet<'a>(source: &'a Value, id: Option<&str>) -> Result<(&'a Value, bool)> {
    let Some(active) = sheet_index(source)? else {
        return if id.is_none() {
            Ok((source, true))
        } else {
            Err(Error::invalid("worksheet was not found"))
        };
    };
    let items = source["sheets"].as_array().expect("checked by sheet_index");
    if let Some(id) = id {
        let mut ids = BTreeSet::new();
        let mut found = None;
        for (index, item) in items.iter().enumerate() {
            if sheet_id(item, &mut ids)? == id {
                found = Some((&item["sheet"], index == active));
            }
        }
        found.ok_or_else(|| Error::invalid("worksheet was not found"))
    } else {
        Ok((&items[active]["sheet"], true))
    }
}

fn sheet(source: &Value) -> Result<&Value> {
    Ok(match sheet_index(source)? {
        None => source,
        Some(index) => &source["sheets"][index]["sheet"],
    })
}

fn sheet_mut(source: &mut Value) -> Result<&mut Value> {
    Ok(match sheet_index(source)? {
        None => source,
        Some(index) => &mut source["sheets"][index]["sheet"],
    })
}

pub(crate) fn column_number(value: &str) -> Option<usize> {
    if value.is_empty() || value.len() > 3 || !value.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let number = value
        .bytes()
        .fold(0, |n, b| n * 26 + usize::from(b - b'A' + 1));
    (number <= 256).then_some(number)
}

pub(crate) fn sheet_columns(sheet: &Value) -> Result<usize> {
    sheet["columns"]
        .as_u64()
        .filter(|value| (1..=256).contains(value))
        .map(|value| value as usize)
        .ok_or_else(|| Error::invalid("invalid workbook columns"))
}

pub(crate) fn address(address: &str) -> Option<(&str, usize)> {
    let split = address
        .bytes()
        .position(|byte| !byte.is_ascii_uppercase())?;
    let (column, row) = address.split_at(split);
    column_number(column)?;
    if row.starts_with('0') || !row.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let row = row.parse::<usize>().ok()?;
    (1..=10_000).contains(&row).then_some((column, row))
}

pub(crate) fn dimensions(sheet: &Value) -> Result<usize> {
    sheet["rows"]
        .as_u64()
        .filter(|value| (1..=10_000).contains(value))
        .map(|value| value as usize)
        .ok_or_else(|| Error::invalid("invalid workbook rows"))
}

pub(crate) fn workbook_rows(source: &Value) -> Result<Vec<Cells>> {
    let sheet = sheet(source)?;
    if sheet["version"] != 1 {
        return Err(Error::invalid("invalid worksheet version"));
    }
    let dimensions = dimensions(sheet)?;
    let columns = sheet_columns(sheet)?;
    let cells = sheet["cells"]
        .as_object()
        .ok_or_else(|| Error::invalid("invalid workbook cells"))?;
    let mut rows = vec![Cells::new()];
    for (key, value) in cells {
        let (column, row) = address(key).ok_or_else(|| Error::invalid("invalid cell address"))?;
        let text = value
            .as_str()
            .ok_or_else(|| Error::invalid("invalid cell value"))?;
        if row > dimensions || column_number(column).is_none_or(|number| number > columns) {
            return Err(Error::invalid("cell address is outside the worksheet"));
        }
        if rows.len() < row {
            rows.resize_with(row, Cells::new);
        }
        rows[row - 1].insert(column.to_owned(), text.to_owned());
    }
    Ok(rows)
}

pub(crate) fn replace_workbook_rows(source: &mut Value, rows: &[Row]) -> Result<()> {
    let sheet = sheet_mut(source)?;
    let mut cells = serde_json::Map::new();
    for (i, row) in rows.iter().enumerate() {
        for (column, value) in &row.cells {
            cells.insert(format!("{column}{}", i + 1), value.clone().into());
        }
    }
    sheet["cells"] = cells.into();
    if sheet["rows"].as_u64().unwrap_or_default() < rows.len() as u64 {
        sheet["rows"] = json!(rows.len());
    }
    Ok(())
}

pub(crate) fn has_coordinate_metadata(source: &Value) -> Result<bool> {
    let sheet = sheet(source)?;
    Ok(sheet["formats"]
        .as_object()
        .is_some_and(|formats| !formats.is_empty())
        || sheet["cells"].as_object().is_some_and(|cells| {
            cells
                .values()
                .any(|cell| cell.as_str().is_some_and(|text| text.starts_with('=')))
        }))
}
