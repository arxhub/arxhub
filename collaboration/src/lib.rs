mod block_ops;
#[cfg(not(target_arch = "wasm32"))]
mod checkout;
mod format;
mod notes;
mod registry;
mod sheets;
mod table;
mod text;
mod undo;
pub use automerge::ChangeHash;
pub use table::{CellArea, CellEdit, NoteTableLayout};

use automerge::transaction::{CommitOptions, Transactable};
use automerge::{
    AutoCommit, Change, LoadOptions, ObjId, ObjType, ROOT, ReadDoc, TextEncoding, Value as AmValue,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use uuid::Uuid;

pub use block_ops::{
    BlockCommand, BlockDestination, BlockResult, BlockSelection, BlockTextRange, ConflictChoice,
    StructuralAction, TableEdit,
};
#[cfg(not(target_arch = "wasm32"))]
pub use checkout::{Checkout, Conflict};
pub use format::Worksheet;
pub use notes::{NoteBlock, NoteContents};
pub use registry::{
    FormatContribution, FormatRead, FormatRegistry, FormatWrite, ObjectFormat, arx_format_plugin,
    arxs_format_plugin, extension as file_extension, format_plugin, format_registry_plugin,
    text_file_extensions, text_format_plugins,
};
pub use text::{TextBuffer, TextFile, TextSource, changed_range, indent_lines};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Automerge(#[from] automerge::AutomergeError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl Error {
    fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Arx,
    Arxs,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Object {
    pub id: String,
    pub path: String,
    pub kind: Kind,
    pub format: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub cells: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    pub id: ChangeHash,
    pub message: String,
}

pub struct Replica {
    doc: AutoCommit,
    displayed_source: Option<text::SourceRevision>,
    formats: FormatRegistry,
    undo: std::collections::VecDeque<undo::Edit>,
    redo: std::collections::VecDeque<undo::Edit>,
}

impl Default for Replica {
    fn default() -> Self {
        Self::new()
    }
}

impl Replica {
    pub fn new() -> Self {
        Self::with_formats(FormatRegistry::builtins())
    }

    pub fn with_formats(formats: FormatRegistry) -> Self {
        Self {
            doc: AutoCommit::new_with_encoding(TextEncoding::UnicodeCodePoint),
            formats,
            displayed_source: None,
            undo: Default::default(),
            redo: Default::default(),
        }
    }

    pub fn load(bytes: &[u8]) -> Result<Self> {
        Self::load_with_formats(bytes, FormatRegistry::builtins())
    }

    pub fn load_with_formats(bytes: &[u8], formats: FormatRegistry) -> Result<Self> {
        let options = LoadOptions::new().text_encoding(TextEncoding::UnicodeCodePoint);
        Ok(Self {
            doc: AutoCommit::load_with_options(bytes, options)?,
            formats,
            displayed_source: None,
            undo: Default::default(),
            redo: Default::default(),
        })
    }

    pub fn formats(&self) -> &FormatRegistry {
        &self.formats
    }

    pub fn save(&mut self) -> Vec<u8> {
        self.doc.save()
    }

    pub fn fork(&mut self) -> Self {
        Self {
            doc: self.doc.fork(),
            formats: self.formats.clone(),
            displayed_source: None,
            undo: Default::default(),
            redo: Default::default(),
        }
    }

    pub fn fork_at(&mut self, heads: &[ChangeHash]) -> Result<Self> {
        Ok(Self {
            doc: self.doc.fork_at(heads)?,
            formats: self.formats.clone(),
            displayed_source: None,
            undo: Default::default(),
            redo: Default::default(),
        })
    }

    pub fn merge(&mut self, other: &mut Self) -> Result<()> {
        self.doc.merge(&mut other.doc)?;
        Ok(())
    }

    /// Bring a committed local branch back into the editor, including its undo entries.
    pub fn merge_local_edit(&mut self, branch: &mut Self) -> Result<()> {
        self.merge(branch)?;
        for edit in branch.undo.drain(..) {
            self.remember(edit);
        }
        Ok(())
    }

    pub fn heads(&mut self) -> Vec<ChangeHash> {
        self.doc.get_heads()
    }

    /// Collect the managed files touched by an edit, including cross-document moves.
    pub fn track_object_edits<T>(
        &mut self,
        changed: &mut std::collections::BTreeSet<String>,
        edit: impl FnOnce(&mut Self) -> T,
    ) -> T {
        use automerge::{PatchAction, Prop};
        self.doc.update_diff_cursor();
        let result = edit(self);
        for patch in self.doc.diff_incremental() {
            if let Some((_, Prop::Map(id))) = patch.path.into_iter().next() {
                changed.insert(id);
            } else if let PatchAction::PutMap { key, .. } | PatchAction::DeleteMap { key } =
                patch.action
            {
                changed.insert(key);
            }
        }
        self.doc.reset_diff_cursor();
        result
    }

    pub fn changes_since(&mut self, heads: &[ChangeHash]) -> Vec<Vec<u8>> {
        self.doc
            .get_changes(heads)
            .into_iter()
            .map(|change| change.raw_bytes().to_vec())
            .collect()
    }

    pub fn apply_changes(&mut self, changes: impl IntoIterator<Item = Vec<u8>>) -> Result<()> {
        let changes = changes
            .into_iter()
            .map(Change::from_bytes)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|error| Error::invalid(format!("invalid change: {error}")))?;
        self.doc.apply_changes(changes)?;
        Ok(())
    }

    pub fn absorb(&mut self, bytes: &[u8]) -> Result<()> {
        self.doc.load_incremental(bytes)?;
        Ok(())
    }

    pub fn history(&mut self) -> Vec<Revision> {
        self.doc
            .get_changes(&[])
            .into_iter()
            .map(|change| Revision {
                id: change.hash(),
                message: change.message().unwrap_or_default().into(),
            })
            .collect()
    }

    pub fn file_at(&mut self, id: &str, heads: &[ChangeHash]) -> Result<Vec<u8>> {
        self.fork_at(heads)?.file(id)
    }

    pub fn restore_paragraph(
        &mut self,
        id: &str,
        index: usize,
        revision: ChangeHash,
    ) -> Result<()> {
        let past = self.fork_at(&[revision])?;
        let block = past.top_block_id(id, index)?;
        let text = past.doc.text(past.paragraph_id(id, &block)?)?;
        let paragraph = self.paragraph_id(id, &block)?;
        self.doc.update_text(&paragraph, &text)?;
        self.commit("restore paragraph");
        Ok(())
    }

    pub fn restore_cell(
        &mut self,
        id: &str,
        row: &str,
        column: &str,
        revision: ChangeHash,
    ) -> Result<()> {
        let value = self
            .fork_at(&[revision])?
            .cell(id, row, column)?
            .unwrap_or_default();
        self.write_cell(id, row, column, &value)?;
        self.commit("restore cell");
        Ok(())
    }

    pub fn create(&mut self, path: &str, bytes: &[u8]) -> Result<String> {
        self.restore_object(&Uuid::new_v4().to_string(), path, bytes)
    }

    /// Imports a previously saved object with its public address intact.
    pub fn restore_object(&mut self, id: &str, path: &str, bytes: &[u8]) -> Result<String> {
        if Uuid::parse_str(id).is_err() || self.doc.get(ROOT, id)?.is_some() {
            return Err(Error::invalid("invalid or duplicate restored object ID"));
        }
        validate_path(path)?;
        let handler = self.handler(path)?;
        if self.objects()?.iter().any(|object| object.path == path) {
            return Err(Error::invalid(format!(
                "managed path already exists: {path}"
            )));
        }
        let entry = self.doc.put_object(ROOT, id, ObjType::Map)?;
        self.doc.put(&entry, "path", path)?;
        self.doc.put_object(&entry, "links", ObjType::Map)?;
        let result = handler.import(
            FormatWrite {
                replica: self,
                id,
                object: entry,
            },
            bytes,
        );
        if let Err(error) = result {
            self.doc.rollback();
            return Err(error);
        }
        self.commit("add object");
        Ok(id.to_owned())
    }

    pub fn objects(&self) -> Result<Vec<Object>> {
        self.doc.keys(ROOT).map(|id| self.object(&id)).collect()
    }

    pub fn object(&self, id: &str) -> Result<Object> {
        let entry = self.entry(id)?;
        let path = self.string(&entry, "path")?;
        let format = validate_path(&path)?.into();
        let kind = self
            .formats
            .handler(&path)
            .map_or(Kind::Other, |handler| handler.kind());
        Ok(Object {
            id: id.into(),
            path,
            kind,
            format,
        })
    }

    pub fn rename(&mut self, id: &str, path: &str) -> Result<()> {
        if validate_path(path)? != self.object(id)?.format {
            return Err(Error::invalid("a rename must preserve the format"));
        }
        if self
            .objects()?
            .iter()
            .any(|object| object.id != id && object.path == path)
        {
            return Err(Error::invalid(format!(
                "managed path already exists: {path}"
            )));
        }
        self.doc.put(self.entry(id)?, "path", path)?;
        self.commit("rename object");
        Ok(())
    }

    pub fn path_candidates(&self, id: &str) -> Result<Vec<String>> {
        self.strings(&self.entry(id)?, "path")
    }

    pub fn links(&self, id: &str) -> Result<Vec<String>> {
        let entry = self.entry(id)?;
        let links = self.named_object(&entry, "links", ObjType::Map)?;
        let mut targets = self.fragment_book_ids(id, &entry)?;
        targets.extend(self.doc.keys(links));
        Ok(targets.into_iter().collect())
    }

    pub fn link(&mut self, from: &str, to: &str) -> Result<()> {
        let target = self.object(to)?;
        let links = self.named_object(&self.entry(from)?, "links", ObjType::Map)?;
        if self.doc.get(&links, to)?.is_none() {
            self.doc.put(links, to, target.path)?;
            self.commit("link objects");
        }
        Ok(())
    }

    pub fn resolve_path(&self, path: &str) -> Result<Option<Object>> {
        let mut objects = self
            .objects()?
            .into_iter()
            .filter(|object| object.path == path);
        let matching = objects.next();
        if objects.next().is_some() {
            return Err(Error::invalid(format!(
                "concurrent objects share path: {path}"
            )));
        }
        Ok(matching)
    }

    pub fn paragraphs(&self, id: &str) -> Result<Vec<(usize, String)>> {
        self.require_note(id)?;
        let source = self.template(id)?;
        let mut paragraphs = Vec::new();
        for block in notes::blocks(id, &source)? {
            if let [index] = block.path[..]
                && let Some(plain) = block.plain()
            {
                let text = self
                    .paragraph_storage(id, &block)?
                    .map(|text| self.doc.text(text))
                    .transpose()?
                    .unwrap_or(plain);
                paragraphs.push((index, text));
            }
        }
        Ok(paragraphs)
    }

    pub fn text(&self, id: &str) -> Result<String> {
        self.paragraphs(id)?
            .into_iter()
            .next()
            .map(|(_, text)| text)
            .ok_or_else(|| Error::invalid("note has no editable paragraph"))
    }

    pub fn splice_text(
        &mut self,
        id: &str,
        index: usize,
        delete: usize,
        insert: &str,
    ) -> Result<()> {
        let first = self
            .paragraphs(id)?
            .first()
            .map(|(index, _)| *index)
            .ok_or_else(|| Error::invalid("note has no editable paragraph"))?;
        let block = self.top_block_id(id, first)?;
        self.splice_paragraph(id, &block, index, delete, insert)
    }

    pub fn edit_paragraph(&mut self, id: &str, index: usize, text: &str) -> Result<()> {
        let block = self.top_block_id(id, index)?;
        self.edit_paragraph_by_id(id, &block, text)
    }

    pub fn rows(&self, id: &str) -> Result<Vec<Row>> {
        let mut rows = self.list_rows(id)?;
        self.tail_rows(id, &mut rows)?;
        Ok(rows)
    }

    fn list_rows(&self, id: &str) -> Result<Vec<Row>> {
        let list = self.row_list(id)?;
        (0..self.doc.length(&list))
            .map(|index| {
                let (AmValue::Object(ObjType::Map), row) = self
                    .doc
                    .get(&list, index)?
                    .ok_or_else(|| Error::invalid("missing worksheet row"))?
                else {
                    return Err(Error::invalid("invalid worksheet row"));
                };
                let cells = self.named_object(&row, "cells", ObjType::Map)?;
                Ok(Row {
                    id: self.string(&row, "id")?,
                    cells: self
                        .doc
                        .keys(&cells)
                        .map(|column| {
                            let text = self.string(&cells, &column)?;
                            Ok((column, text))
                        })
                        .collect::<Result<_>>()?,
                })
            })
            .collect()
    }

    pub fn insert_row(&mut self, id: &str, index: usize) -> Result<String> {
        let list = self.row_list(id)?;
        let length = self.doc.length(&list);
        if self.rows(id)?.len() >= 10_000 || index > length {
            return Err(Error::invalid("worksheet cannot insert row at this index"));
        }
        let source = serde_json::from_slice(&self.file(id)?)?;
        // shortcut: row insertion for plain cells, update formula and formatting coordinates before extending it.
        if format::has_coordinate_metadata(&source)? {
            return Err(Error::invalid(
                "inserting rows with formulas or cell formatting is unsupported",
            ));
        }
        let row = self.add_row(&list, index, &BTreeMap::new())?;
        self.commit("insert row");
        self.remember(undo::Edit::Row {
            book: id.into(),
            row: row.clone(),
        });
        Ok(row)
    }

    pub fn cell(&self, id: &str, row: &str, column: &str) -> Result<Option<String>> {
        let register = self.cell_register(id, row, column)?;
        Ok(self
            .doc
            .get(register.fields, &register.key)?
            .and_then(|(value, _)| value.as_str().map(str::to_owned))
            .or(register.original)
            .filter(|value| !value.is_empty()))
    }

    pub fn cell_values(&self, id: &str, row: &str, column: &str) -> Result<Vec<String>> {
        let register = self.cell_register(id, row, column)?;
        let mut values = self.strings(&register.fields, &register.key)?;
        if values.is_empty() {
            values.extend(register.original);
        }
        if matches!(&values[..], [value] if value.is_empty()) {
            values.clear();
        }
        Ok(values)
    }

    pub fn set_cell(&mut self, id: &str, row: &str, column: &str, value: &str) -> Result<()> {
        self.edit_cell_with_undo(id, id, row, column, value)
    }

    /// Edits an embedded book cell with local undo attached to the note that initiated the edit.
    pub fn set_cell_from_note(
        &mut self,
        note: &str,
        book: &str,
        row: &str,
        column: &str,
        value: &str,
    ) -> Result<()> {
        self.require_linked_book(note, book)?;
        self.edit_cell_with_undo(note, book, row, column, value)
    }

    pub fn file(&self, id: &str) -> Result<Vec<u8>> {
        let path = self.object(id)?.path;
        self.handler(&path)?.project(self.format_read(id)?)
    }

    fn handler(&self, path: &str) -> Result<std::rc::Rc<dyn ObjectFormat>> {
        self.formats
            .handler(path)
            .ok_or_else(|| Error::invalid(format!("object format unavailable: {path}")))
    }

    fn format_read<'a>(&'a self, id: &'a str) -> Result<FormatRead<'a>> {
        Ok(FormatRead {
            replica: self,
            id,
            object: self.entry(id)?,
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn referenced_paths(&self, id: &str) -> Result<Vec<String>> {
        let path = self.object(id)?.path;
        self.handler(&path)?.referenced_paths(self.format_read(id)?)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn equivalent(&self, path: &str, left: &[u8], right: &[u8]) -> bool {
        self.formats
            .handler(path)
            .is_some_and(|handler| handler.equivalent(left, right))
    }

    pub fn apply_external(&mut self, id: &str, bytes: &[u8]) -> Result<()> {
        let handler = self.handler(&self.object(id)?.path)?;
        let object = self.entry(id)?;
        let result = handler.apply_external(
            FormatWrite {
                replica: self,
                id,
                object,
            },
            bytes,
        );
        if let Err(error) = result {
            self.doc.rollback();
            return Err(error);
        }
        self.commit("reconcile external file");
        Ok(())
    }

    fn commit(&mut self, message: impl Into<String>) -> Option<ChangeHash> {
        if self.doc.pending_ops() == 0 {
            return None;
        }
        self.doc
            .commit_with(CommitOptions::default().with_message(message))
    }

    fn entry(&self, id: &str) -> Result<ObjId> {
        self.named_object(&ROOT, id, ObjType::Map)
    }

    fn row_list(&self, id: &str) -> Result<ObjId> {
        self.named_object(&self.entry(id)?, "rows", ObjType::List)
    }

    fn add_row(
        &mut self,
        list: &ObjId,
        index: usize,
        values: &BTreeMap<String, String>,
    ) -> Result<String> {
        let row = self.doc.insert_object(list, index, ObjType::Map)?;
        let id = Uuid::new_v4().to_string();
        self.doc.put(&row, "id", &id)?;
        let cells = self.doc.put_object(&row, "cells", ObjType::Map)?;
        for (column, value) in values {
            self.doc.put(&cells, column, value)?;
        }
        Ok(id)
    }

    fn cell_map(&self, id: &str, row: &str) -> Result<ObjId> {
        let list = self.row_list(id)?;
        for index in 0..self.doc.length(&list) {
            if let Some((AmValue::Object(ObjType::Map), entry)) = self.doc.get(&list, index)?
                && self.string(&entry, "id")? == row
            {
                return self.named_object(&entry, "cells", ObjType::Map);
            }
        }
        Err(Error::invalid("worksheet row was not found"))
    }

    fn write_cell(&mut self, id: &str, row: &str, column: &str, text: &str) -> Result<()> {
        let register = self.cell_register(id, row, column)?;
        if text.encode_utf16().count() > 4096 {
            return Err(Error::invalid("invalid cell value"));
        }
        let value = (text != register.original.as_deref().unwrap_or_default()).then_some(text);
        self.write_register(&register, value)
    }

    fn template(&self, id: &str) -> Result<Value> {
        let object = self.object(id)?;
        let templates = self.strings(&self.entry(id)?, "template")?;
        let Some(template) = templates.first() else {
            return Err(Error::invalid(format!(
                "missing metadata for {}",
                object.path
            )));
        };
        if templates.iter().any(|entry| entry != template) {
            return Err(Error::invalid(format!(
                "conflicting metadata for {}",
                object.path
            )));
        }
        Ok(serde_json::from_str(template)?)
    }

    fn named_object(&self, map: &ObjId, key: &str, kind: ObjType) -> Result<ObjId> {
        match self.doc.get(map, key)? {
            Some((AmValue::Object(found), id)) if found == kind => Ok(id),
            _ => Err(Error::invalid(format!("missing or invalid {key}"))),
        }
    }

    fn string(&self, map: &ObjId, key: &str) -> Result<String> {
        self.doc
            .get(map, key)?
            .and_then(|(value, _)| value.as_str().map(str::to_owned))
            .ok_or_else(|| Error::invalid(format!("missing or invalid {key}")))
    }

    fn strings(&self, map: &ObjId, key: &str) -> Result<Vec<String>> {
        self.doc
            .get_all(map, key)?
            .into_iter()
            .map(|(value, _)| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| Error::invalid(format!("invalid {key}")))
            })
            .collect()
    }
}

fn validate_path(path: &str) -> Result<&str> {
    if path
        .split('/')
        .any(|part| part.is_empty() || matches!(part, "." | ".." | ".arxhub"))
        || path.contains(['\\', '\0', ':'])
    {
        return Err(Error::invalid("invalid working-folder path"));
    }
    registry::extension(path)
        .ok_or_else(|| Error::invalid("working-folder path has no valid format extension"))
}
