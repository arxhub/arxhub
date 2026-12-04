use crate::{Error, Kind, Object, Replica, Result};
use automerge::{ObjId, ObjType, ReadDoc, transaction::Transactable};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const LEGACY_SLOTS: &str = "legacy_paragraph_slots";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteBlock {
    pub id: String,
    /// Indices through the document's successive `content` arrays.
    pub path: Vec<usize>,
    pub kind: String,
    pub text: String,
    pub editable_paragraph: bool,
    pub editable_text: bool,
    pub raw: Value,
}

pub struct NoteContents {
    pub plugins: Value,
    pub blocks: Vec<NoteBlock>,
}

pub(crate) struct Block<'a> {
    pub id: String,
    pub path: Vec<usize>,
    pub raw: &'a Value,
}

impl Block<'_> {
    pub fn plain(&self) -> Option<String> {
        if self.raw["type"] != "paragraph" {
            return None;
        }
        let mut plain = String::new();
        if let Some(content) = self.raw.get("content") {
            for node in content.as_array()? {
                if node["type"] != "text" || node.as_object()?.len() != 2 {
                    return None;
                }
                plain.push_str(node["text"].as_str()?);
            }
        }
        Some(plain)
    }

    fn view(self) -> NoteBlock {
        let editable_paragraph = self.plain().is_some();
        let mut text = String::new();
        block_text(self.raw, &mut text);
        NoteBlock {
            id: self.id,
            path: self.path,
            kind: self.raw["type"].as_str().expect("typed block").into(),
            text,
            editable_paragraph,
            editable_text: rich_text(self.raw).is_some(),
            raw: self.raw.clone(),
        }
    }
}

impl Replica {
    /// Opens precisely this note in the current replica. Missing or non-note IDs have no target.
    pub fn open_note(&self, note_id: &str) -> Result<Option<Object>> {
        if self.doc.get(automerge::ROOT, note_id)?.is_none() {
            return Ok(None);
        }
        let object = self.object(note_id)?;
        Ok((object.kind == Kind::Arx).then_some(object))
    }

    /// Lists addressable blocks, including nested and unknown blocks, in document order.
    pub fn note_blocks(&self, note_id: &str) -> Result<Vec<NoteBlock>> {
        Ok(self.note_contents(note_id)?.blocks)
    }

    pub fn note_contents(&self, note_id: &str) -> Result<NoteContents> {
        self.require_note(note_id)?;
        let source: Value = serde_json::from_slice(&self.file(note_id)?)?;
        Ok(NoteContents {
            plugins: source["plugins"].clone(),
            blocks: blocks(note_id, &source)?
                .into_iter()
                .map(Block::view)
                .collect(),
        })
    }

    pub fn open_note_block(&self, note_id: &str, block_id: &str) -> Result<Option<NoteBlock>> {
        if self.open_note(note_id)?.is_none() {
            return Ok(None);
        }
        Ok(self
            .note_blocks(note_id)?
            .into_iter()
            .find(|block| block.id == block_id))
    }

    /// Provides a complete .arx document with stable IDs for a structural edit.
    /// The ordinary file projection preserves unlabeled legacy JSON until a structural edit is saved.
    pub fn note_with_block_ids(&self, note_id: &str) -> Result<Value> {
        self.require_note(note_id)?;
        let mut source = serde_json::from_slice(&self.file(note_id)?)?;
        let ids = blocks(note_id, &source)?
            .into_iter()
            .map(|block| (block.path, block.id))
            .collect::<Vec<_>>();
        for (path, id) in ids {
            set_id(at_mut(&mut source, &path), &id)?;
        }
        Ok(source)
    }

    pub fn ensure_note_block_ids(&mut self, note_id: &str) -> Result<()> {
        let source = self.note_with_block_ids(note_id)?;
        if self.has_block_edits(note_id)? {
            return Ok(());
        }
        self.apply_external(note_id, &serde_json::to_vec(&source)?)
    }

    /// Duplicates a block next to the original and assigns fresh identities throughout the copy.
    pub fn copy_note_block(&mut self, note_id: &str, block_id: &str) -> Result<String> {
        let mut source = self.note_with_block_ids(note_id)?;
        let path = blocks(note_id, &source)?
            .into_iter()
            .find(|block| block.id == block_id)
            .ok_or_else(|| Error::invalid("block not found"))?
            .path;
        let (&index, parent) = path.split_last().expect("non-root block");
        let children = at_mut(&mut source, parent)["content"]
            .as_array_mut()
            .expect("block parent");
        let mut copy = children[index].clone();
        fresh_ids(&mut copy)?;
        let id = explicit_id(&copy).expect("copy has an identity").to_owned();
        children.insert(index + 1, copy);
        self.apply_external(note_id, &serde_json::to_vec(&source)?)?;
        Ok(id)
    }

    pub fn edit_paragraph_by_id(
        &mut self,
        note_id: &str,
        block_id: &str,
        text: &str,
    ) -> Result<()> {
        let before = if let Some(paragraph) = self.find_paragraph(note_id, block_id)? {
            self.doc.text(paragraph)?
        } else {
            let source = self.block_template(note_id)?;
            let before = blocks(note_id, &source)?
                .into_iter()
                .find(|block| block.id == block_id)
                .and_then(|block| block.plain())
                .ok_or_else(|| Error::invalid("editable paragraph not found"))?;
            if before == text {
                return Ok(());
            }
            self.new_paragraph(&self.entry(note_id)?, block_id, &before)?;
            self.commit("make paragraph editable");
            before
        };
        let old: Vec<_> = before.chars().collect();
        let new: Vec<_> = text.chars().collect();
        let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let end = old[start..]
            .iter()
            .rev()
            .zip(new[start..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let insert: String = new[start..new.len() - end].iter().collect();
        self.splice_paragraph(note_id, block_id, start, old.len() - start - end, &insert)
    }

    pub(crate) fn require_note(&self, note_id: &str) -> Result<()> {
        if self.open_note(note_id)?.is_none() {
            return Err(Error::invalid(format!("note not found: {note_id}")));
        }
        Ok(())
    }

    pub(crate) fn top_block_id(&self, note: &str, index: usize) -> Result<String> {
        self.require_note(note)?;
        let source = self.block_template(note)?;
        blocks(note, &source)?
            .into_iter()
            .find(|block| block.path == [index] && block.plain().is_some())
            .map(|block| block.id)
            .ok_or_else(|| Error::invalid("editable paragraph not found"))
    }

    pub(crate) fn paragraph_id(&self, note: &str, id: &str) -> Result<ObjId> {
        self.find_paragraph(note, id)?
            .ok_or_else(|| Error::invalid("editable paragraph not found"))
    }

    pub(crate) fn find_paragraph(&self, note: &str, id: &str) -> Result<Option<ObjId>> {
        if self.open_note(note)?.is_none() {
            return Ok(None);
        }
        let source = self.block_template(note)?;
        match blocks(note, &source)?
            .into_iter()
            .find(|block| block.id == id && block.plain().is_some())
        {
            Some(block) => self.paragraph_storage(note, &block),
            None => Ok(None),
        }
    }

    pub(crate) fn paragraph_storage(&self, note: &str, block: &Block<'_>) -> Result<Option<ObjId>> {
        let entry = self.entry(note)?;
        match self.doc.get_all(&entry, text_key(&block.id))?.as_slice() {
            [(ValueType::Object(ObjType::Text), text)] => return Ok(Some(text.clone())),
            [] => {}
            _ => {
                return Err(Error::invalid(format!(
                    "conflicting text for block {}",
                    block.id
                )));
            }
        }
        let layouts = self.strings(&entry, LEGACY_SLOTS)?;
        let map = if let Some(first) = layouts.first() {
            if layouts.iter().any(|entry| entry != first) {
                return Err(Error::invalid("conflicting legacy paragraph bindings"));
            }
            serde_json::from_str::<BTreeMap<String, usize>>(first)?
                .get(&block.id)
                .copied()
        } else if let [index] = block.path[..] {
            Some(index)
        } else {
            None
        };
        let Some(key) = map else { return Ok(None) };
        let Some((_, paragraphs)) = self.doc.get(entry, "paragraphs")? else {
            return Ok(None);
        };
        Ok(self
            .doc
            .get(paragraphs, key.to_string())?
            .and_then(|(value, id)| {
                matches!(value, ValueType::Object(ObjType::Text)).then_some(id)
            }))
    }

    pub(crate) fn bind_legacy_paragraphs(&mut self, note: &str, old: &[Block<'_>]) -> Result<()> {
        let entry = self.entry(note)?;
        if self.doc.get(&entry, LEGACY_SLOTS)?.is_some() {
            return Ok(());
        }
        let mut slots = BTreeMap::new();
        if self.doc.get(&entry, "paragraphs")?.is_some() {
            for block in old {
                if let [index] = block.path[..]
                    && block.plain().is_some()
                {
                    slots.insert(block.id.as_str(), index);
                }
            }
        }
        self.doc
            .put(entry, LEGACY_SLOTS, serde_json::to_string(&slots)?)?;
        Ok(())
    }

    pub(crate) fn new_paragraph(&mut self, entry: &ObjId, id: &str, text: &str) -> Result<()> {
        let key = text_key(id);
        if self.doc.get(entry, &key)?.is_some() {
            return Err(Error::invalid(format!(
                "paragraph ID was already used: {id}"
            )));
        }
        let paragraph = self.doc.put_object(entry, key, ObjType::Text)?;
        self.doc.splice_text(paragraph, 0, 0, text)?;
        Ok(())
    }
}

pub(crate) fn text_key(id: &str) -> String {
    format!("paragraph:{id}")
}

use automerge::Value as ValueType;

type Node<'a> = (Vec<usize>, &'a Value);

pub(crate) fn blocks<'a>(note: &str, source: &'a Value) -> Result<Vec<Block<'a>>> {
    let root = source["doc"]["content"]
        .as_array()
        .ok_or_else(|| Error::invalid("invalid note content"))?;
    let mut nodes = Vec::new();
    walk(root, &mut Vec::new(), &mut nodes);
    let reserved: BTreeSet<_> = nodes
        .iter()
        .filter_map(|(_, node)| explicit_id(node))
        .collect();
    let mut seen = BTreeSet::new();
    Ok(nodes
        .into_iter()
        .map(|(path, raw)| {
            let id = explicit_id(raw)
                .filter(|id| seen.insert((*id).to_owned()))
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    let position = path
                        .iter()
                        .map(usize::to_string)
                        .collect::<Vec<_>>()
                        .join("-");
                    let mut id = format!("arx-legacy-{note}-{position}");
                    while reserved.contains(id.as_str()) || !seen.insert(id.clone()) {
                        id.push('-');
                    }
                    id
                });
            Block { id, path, raw }
        })
        .collect())
}

pub(crate) fn explicit_id(node: &Value) -> Option<&str> {
    node["attrs"]["arxId"].as_str().filter(|id| !id.is_empty())
}

fn walk<'a>(children: &'a [Value], path: &mut Vec<usize>, nodes: &mut Vec<Node<'a>>) {
    for (index, child) in children.iter().enumerate() {
        path.push(index);
        if child["type"]
            .as_str()
            .is_some_and(|kind| !matches!(kind, "text" | "image" | "hard_break" | "inline_math"))
            || explicit_id(child).is_some()
        {
            nodes.push((path.clone(), child));
        }
        if let Some(children) = child["content"].as_array() {
            walk(children, path, nodes);
        }
        path.pop();
    }
}

fn block_text(node: &Value, out: &mut String) {
    if let Some(text) = node["text"].as_str() {
        out.push_str(text);
    }
    if let Some(children) = node["content"].as_array() {
        for child in children {
            match child["type"].as_str() {
                Some("text") => block_text(child, out),
                Some("hard_break") => out.push('\n'),
                _ => {}
            }
        }
    }
}

pub(crate) fn at_mut<'a>(source: &'a mut Value, path: &[usize]) -> &'a mut Value {
    let mut node = &mut source["doc"];
    for &index in path {
        node = &mut node["content"][index];
    }
    node
}

pub(crate) fn set_id(node: &mut Value, id: &str) -> Result<()> {
    let attrs = &mut node["attrs"];
    if attrs.is_null() {
        *attrs = json!({});
    }
    attrs
        .as_object_mut()
        .ok_or_else(|| Error::invalid("cannot assign a block ID to opaque attributes"))?
        .insert("arxId".into(), Value::String(id.into()));
    Ok(())
}

fn fresh_ids(node: &mut Value) -> Result<()> {
    if explicit_id(node).is_some() {
        set_id(node, &uuid::Uuid::new_v4().to_string())?;
    }
    if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            fresh_ids(child)?;
        }
    }
    Ok(())
}

pub(crate) fn replace_paragraph(block: &mut Value, text: &str) {
    if text.is_empty() {
        block.as_object_mut().expect("paragraph").remove("content");
    } else {
        block["content"] = json!([{ "type": "text", "text": text }]);
    }
}

pub(crate) fn rich_text(raw: &Value) -> Option<(String, Vec<automerge::marks::Mark>)> {
    if !matches!(
        raw["type"].as_str(),
        Some("paragraph" | "heading" | "code_block" | "math_block")
    ) {
        return None;
    }
    let plain = matches!(raw["type"].as_str(), Some("code_block" | "math_block"));
    let mut text = String::new();
    let mut spans = Vec::new();
    let mut start = 0;
    let children = match raw.get("content") {
        Some(value) => value.as_array()?.as_slice(),
        None => &[],
    };
    for child in children {
        if !plain && child["type"] == "hard_break" && child.as_object()?.len() == 1 {
            text.push('\n');
            start += 1;
            continue;
        }
        if child["type"] != "text"
            || child
                .as_object()?
                .keys()
                .any(|key| !matches!(key.as_str(), "text" | "type" | "marks"))
        {
            return None;
        }
        let piece = child["text"].as_str()?;
        let end = start + piece.chars().count();
        if let Some(marks) = child.get("marks") {
            let marks = marks.as_array()?;
            if plain && !marks.is_empty() {
                return None;
            }
            let mut types = BTreeSet::new();
            for mark in marks {
                let kind = mark["type"].as_str()?;
                if kind.is_empty() || start == end || !types.insert(kind) {
                    return None;
                }
                spans.push(automerge::marks::Mark::new(
                    kind.into(),
                    mark.to_string(),
                    start,
                    end,
                ));
            }
        }
        text.push_str(piece);
        start = end;
    }
    Some((text, spans))
}

pub(crate) fn with_marks(
    raw: &mut Value,
    text: &str,
    marks: &[automerge::marks::Mark],
) -> Result<()> {
    let indices = text
        .char_indices()
        .map(|(index, _)| index)
        .chain([text.len()])
        .collect::<Vec<_>>();
    let mut bounds = vec![0, indices.len() - 1];
    for mark in marks {
        if mark.end >= indices.len() || mark.start > mark.end {
            return Err(Error::invalid("invalid inline mark range"));
        }
        bounds.extend([mark.start, mark.end]);
    }
    bounds.sort_unstable();
    bounds.dedup();
    let keep_break_nodes = raw["content"]
        .as_array()
        .is_some_and(|children| children.iter().any(|c| c["type"] == "hard_break"));
    let mut content = Vec::new();
    for segment in bounds.windows(2) {
        let start = segment[0];
        let end = segment[1];
        let mut node = json!({"type": "text", "text": &text[indices[start]..indices[end]]});
        let active = marks
            .iter()
            .filter(|mark| mark.start <= start && mark.end >= end)
            .map(|mark| {
                let value = mark
                    .value()
                    .as_str()
                    .ok_or_else(|| Error::invalid("invalid inline mark"))?;
                Ok(serde_json::from_str::<Value>(value)?)
            })
            .collect::<Result<Vec<_>>>()?;
        if !active.is_empty() {
            node["marks"] = json!(active);
        }
        let piece = &text[indices[start]..indices[end]];
        if keep_break_nodes && piece.contains('\n') {
            for (i, line) in piece.split('\n').enumerate() {
                if i > 0 {
                    content.push(json!({"type":"hard_break"}));
                }
                if !line.is_empty() {
                    node["text"] = json!(line);
                    content.push(node.clone());
                }
            }
        } else {
            content.push(node);
        }
    }
    if content.is_empty() {
        raw.as_object_mut().expect("text block").remove("content");
    } else {
        raw["content"] = Value::Array(content);
    }
    Ok(())
}

impl Replica {
    pub(crate) fn find_editable_text(&self, note: &str, id: &str) -> Result<Option<ObjId>> {
        if self.open_note(note)?.is_none() {
            return Ok(None);
        }
        let source = self.block_template(note)?;
        match blocks(note, &source)?
            .into_iter()
            .find(|block| block.id == id && rich_text(block.raw).is_some())
        {
            Some(block) => self.paragraph_storage(note, &block),
            None => Ok(None),
        }
    }

    pub(crate) fn seed_text(
        &mut self,
        entry: &ObjId,
        id: &str,
        text: &str,
        marks: Vec<automerge::marks::Mark>,
    ) -> Result<()> {
        self.new_paragraph(entry, id, text)?;
        if !marks.is_empty() {
            let text = self.named_object(entry, &text_key(id), ObjType::Text)?;
            for mark in marks {
                self.doc
                    .mark(&text, mark, automerge::marks::ExpandMark::None)?;
            }
        }
        Ok(())
    }
}

pub(crate) fn same_marks(
    left: &[automerge::marks::Mark],
    right: &[automerge::marks::Mark],
    len: usize,
) -> bool {
    fn canonical(
        marks: &[automerge::marks::Mark],
        len: usize,
    ) -> Vec<(&str, usize, usize, &automerge::ScalarValue)> {
        let mut bounds = marks
            .iter()
            .filter(|mark| mark.start < mark.end.min(len))
            .map(|mark| (mark.name(), mark.start, mark.end.min(len), mark.value()))
            .collect::<Vec<_>>();
        bounds.sort_by_key(|(name, start, end, _)| (*name, *start, *end));
        let mut spans: Vec<(&str, usize, usize, &automerge::ScalarValue)> = Vec::new();
        for (name, start, end, value) in bounds {
            match spans.last_mut() {
                Some((previous_name, _, previous_end, previous_value))
                    if *previous_name == name
                        && *previous_end == start
                        && *previous_value == value =>
                {
                    *previous_end = end
                }
                _ => spans.push((name, start, end, value)),
            }
        }
        spans
    }
    canonical(left, len) == canonical(right, len)
}
