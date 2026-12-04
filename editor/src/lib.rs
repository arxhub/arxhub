pub mod markdown;
mod sheets;
pub mod syntax;
#[cfg(test)]
mod tests;

use arx_core::{Extensions, Plugin, PluginManifest, PluginResult};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;

pub use sheets::{
    Cell, SHEET_BLOCK, SHEETS_MANIFEST, SheetBlock, SheetsExtension, SheetsPlugin, sheet_range,
};

pub const EDITOR_MANIFEST: PluginManifest = PluginManifest {
    name: "editor",
    essential: true,
};
pub const DEMO_WORKBOOK_PATH: &str = "План.arxs";
const DEMO_NOTE: &str = include_str!("../fixtures/Заметка.arx");
const DEMO_WORKBOOK: &str = include_str!("../fixtures/План.arxs");

#[derive(Debug)]
pub struct EditorError(&'static str);

impl fmt::Display for EditorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(arx_i18n::translate(self.0))
    }
}

impl std::error::Error for EditorError {}

#[derive(Default)]
pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn create(&mut self, extensions: &mut Extensions) -> PluginResult {
        extensions.register(EditorExtension::default())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Block {
    Paragraph { index: usize, text: String },
    Extension { index: usize, kind: String },
    Unknown { index: usize, kind: String },
}

#[derive(Default)]
pub struct EditorExtension {
    contributors: BTreeMap<&'static str, (&'static str, u64)>,
}

impl EditorExtension {
    pub fn register_block(
        &mut self,
        kind: &'static str,
        plugin: &'static str,
        version: u64,
    ) -> Result<(), EditorError> {
        if self.contributors.contains_key(kind) || kind == "paragraph" {
            return Err(EditorError(arx_i18n::msgid!(
                "Block type already registered"
            )));
        }
        self.contributors.insert(kind, (plugin, version));
        Ok(())
    }

    pub fn open_demo(&self) -> Result<Document, EditorError> {
        self.open(DEMO_NOTE, DEMO_WORKBOOK)
    }

    pub fn open(&self, note_json: &str, workbook_json: &str) -> Result<Document, EditorError> {
        let note: Value = serde_json::from_str(note_json)
            .map_err(|_| EditorError(arx_i18n::msgid!("Could not read .arx file")))?;
        if note["version"] != 1
            || note["doc"]["type"] != "doc"
            || !note["doc"]["content"]
                .as_array()
                .is_some_and(|blocks| blocks.iter().all(|block| block["type"].as_str().is_some()))
        {
            return Err(EditorError(arx_i18n::msgid!("Unsupported .arx format")));
        }

        let companion = serde_json::from_str(workbook_json)
            .map_err(|_| EditorError(arx_i18n::msgid!("Could not read .arxs file")))?;
        Ok(Document {
            note,
            companion,
            history: VecDeque::new(),
        })
    }

    pub fn blocks(&self, document: &Document) -> Vec<Block> {
        document
            .content()
            .iter()
            .enumerate()
            .map(|(index, block)| {
                let kind = block["type"].as_str().expect("validated on open");
                if let Some(text) = paragraph_text(block) {
                    Block::Paragraph { index, text }
                } else if self.supports(document, kind) {
                    Block::Extension {
                        index,
                        kind: kind.into(),
                    }
                } else {
                    Block::Unknown {
                        index,
                        kind: kind.into(),
                    }
                }
            })
            .collect()
    }

    fn supports(&self, document: &Document, kind: &str) -> bool {
        self.contributors
            .get(kind)
            .is_some_and(|(plugin, version)| document.supports(plugin, *version))
    }

    pub fn edit_paragraph(
        &self,
        document: &mut Document,
        index: usize,
        text: &str,
    ) -> Result<bool, EditorError> {
        let block = document
            .content()
            .get(index)
            .ok_or(EditorError(arx_i18n::msgid!("Block not found")))?;
        let previous = paragraph_text(block)
            .ok_or(EditorError(arx_i18n::msgid!("Paragraph cannot be edited")))?;
        if previous == text {
            return Ok(false);
        }
        let mut next = block.clone();
        if text.is_empty() {
            next.as_object_mut().expect("paragraph").remove("content");
        } else {
            next["content"] = json!([{ "type": "text", "text": text }]);
        }
        let previous_block = std::mem::replace(&mut document.content_mut()[index], next);
        document.remember(Change::Block(index, previous_block));
        Ok(true)
    }
}

fn paragraph_text(block: &Value) -> Option<String> {
    if block["type"] != "paragraph" {
        return None;
    }
    // shortcut: edit plain paragraphs only, add rich-text operations before editing marked nodes.
    let mut text = String::new();
    if let Some(content) = block.get("content") {
        for node in content.as_array()? {
            if node["type"] != "text" || node.as_object()?.len() != 2 {
                return None;
            }
            text.push_str(node.get("text")?.as_str()?);
        }
    }
    Some(text)
}

pub struct Document {
    note: Value,
    companion: Value,
    history: VecDeque<Change>,
}

enum Change {
    Block(usize, Value),
    CompanionEntry {
        pointer: String,
        key: String,
        previous: Option<Value>,
    },
}

impl Document {
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        match self.history.pop_back() {
            Some(Change::Block(index, block)) => self.content_mut()[index] = block,
            Some(Change::CompanionEntry {
                pointer,
                key,
                previous,
            }) => {
                let entries = self
                    .companion
                    .pointer_mut(&pointer)
                    .and_then(Value::as_object_mut)
                    .expect("recorded companion object");
                if let Some(previous) = previous {
                    entries.insert(key, previous);
                } else {
                    entries.remove(&key);
                }
            }
            None => return false,
        }
        true
    }

    pub fn note_json(&self) -> String {
        serde_json::to_string_pretty(&self.note).expect("JSON value")
    }

    pub fn workbook_json(&self) -> String {
        serde_json::to_string_pretty(&self.companion).expect("JSON value")
    }

    fn set_companion_entry(
        &mut self,
        pointer: String,
        key: &str,
        value: Option<Value>,
    ) -> Result<bool, EditorError> {
        let entries = self
            .companion
            .pointer_mut(&pointer)
            .and_then(Value::as_object_mut)
            .ok_or(EditorError(arx_i18n::msgid!(
                "Object not found in linked file"
            )))?;
        if entries.get(key) == value.as_ref() {
            return Ok(false);
        }
        let previous = match value {
            Some(value) => entries.insert(key.into(), value),
            None => entries.remove(key),
        };
        self.remember(Change::CompanionEntry {
            pointer,
            key: key.into(),
            previous,
        });
        Ok(true)
    }

    fn content(&self) -> &[Value] {
        self.note["doc"]["content"]
            .as_array()
            .expect("validated on open")
    }

    fn content_mut(&mut self) -> &mut [Value] {
        self.note["doc"]["content"]
            .as_array_mut()
            .expect("validated on open")
    }

    fn supports(&self, plugin: &str, version: u64) -> bool {
        match self.note["plugins"].get(plugin) {
            Some(stored) => stored
                .as_u64()
                .is_some_and(|stored| (1..=version).contains(&stored)),
            None => true,
        }
    }

    fn remember(&mut self, change: Change) {
        self.history.push_back(change);
        if self.history.len() > 100 {
            self.history.pop_front();
        }
    }
}
