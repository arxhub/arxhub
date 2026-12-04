mod context;
pub use context::StructuralAction;

mod fragment_books;
mod group;
mod transfer;
pub(crate) use transfer::BlockTransfer;
mod range;

pub(crate) use range::BlockRangeHistory;
pub use range::BlockTextRange;

use crate::{Error, Replica, Result, notes};
use automerge::{
    Cursor, CursorPosition, ObjId, ReadDoc,
    marks::{ExpandMark, Mark},
    transaction::Transactable,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};
use uuid::Uuid;

const LOCATION: &str = "block-location:";
const BODY: &str = "block-body:";
const ATTRIBUTE: &str = "block-attribute:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockSelection {
    Block(String),
    Range(BlockTextRange),
    /// A Unicode scalar range in one text block. Equal offsets represent a caret.
    Text {
        block: String,
        start: usize,
        end: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockDestination {
    End { parent: Option<String> },
    Before(String),
    After(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableEdit {
    AppendRow,
    AppendColumn,
    ToggleHeader,
    RemoveLastRow,
    RemoveLastColumn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictChoice {
    Local,
    Remote,
    Both,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BlockCommand {
    EnsureProperties,
    UnwrapColumns {
        block: String,
    },
    ResolveConflict {
        block: String,
        choice: ConflictChoice,
    },
    Table {
        block: String,
        edit: TableEdit,
    },
    Context {
        selection: BlockSelection,
        action: StructuralAction,
    },
    Insert {
        destination: BlockDestination,
        block: Value,
    },
    Split {
        selection: BlockSelection,
    },
    Merge {
        first: String,
        second: String,
    },
    Move {
        block: String,
        destination: BlockDestination,
    },
    Duplicate {
        block: String,
    },
    Delete {
        block: String,
    },
    ChangeType {
        block: String,
        kind: String,
    },
    /// Apply a block template in place if the paragraph still contains the expected text.
    ApplyTemplate {
        block: String,
        expected: String,
        template: Value,
    },
    SetAttributes {
        block: String,
        attrs: serde_json::Map<String, Value>,
    },
    SetMark {
        selection: BlockSelection,
        mark: Value,
        enabled: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockResult {
    pub selection: Option<BlockSelection>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Rank(Vec<u64>);

impl Rank {
    fn original(index: usize) -> Self {
        Self(vec![index as u64 + 1])
    }

    fn between(left: Option<&Self>, right: Option<&Self>) -> Self {
        let left = left.map_or(&[][..], |rank| &rank.0);
        let right = right.map_or(&[][..], |rank| &rank.0);
        let mut rank = Vec::new();
        let mut index = 0;
        loop {
            let lo = left.get(index).copied().unwrap_or(0);
            let hi = right.get(index).copied().unwrap_or(u64::MAX);
            if lo == hi {
                rank.push(lo);
                index += 1;
            } else if hi - lo == 1 {
                rank.push(lo);
                rank.extend(left.iter().skip(index + 1).copied());
                rank.push(u64::MAX / 2);
                break;
            } else {
                rank.push(lo + (hi - lo) / 2);
                break;
            }
        }
        // Independent inserts between the same neighbors must remain individually addressable.
        let (high, low) = Uuid::new_v4().as_u64_pair();
        rank.extend([high, low, 1]);
        Self(rank)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Placement {
    parent: Option<String>,
    rank: Rank,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Body {
    raw: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    slots: Vec<usize>,
}

#[derive(Clone)]
struct Node {
    placement: Option<Placement>,
    body: Body,
}

struct Tree {
    root: Body,
    nodes: BTreeMap<String, Node>,
}

impl Tree {
    fn from_source(note: &str, source: &Value) -> Result<Self> {
        let paths = notes::blocks(note, source)?
            .into_iter()
            .map(|block| (block.path, block.id))
            .collect::<BTreeMap<_, _>>();
        let mut nodes = BTreeMap::new();
        let root = Self::extract(&source["doc"], &mut Vec::new(), None, &paths, &mut nodes);
        Ok(Self { root, nodes })
    }

    fn extract(
        raw: &Value,
        path: &mut Vec<usize>,
        parent: Option<&str>,
        paths: &BTreeMap<Vec<usize>, String>,
        nodes: &mut BTreeMap<String, Node>,
    ) -> Body {
        let Some(children) = raw.get("content").and_then(Value::as_array) else {
            return Body {
                raw: raw.clone(),
                slots: Vec::new(),
            };
        };
        let fields = raw.as_object().expect("block with content");
        let mut body = Body {
            raw: Value::Object(
                fields
                    .iter()
                    .filter(|(key, _)| key.as_str() != "content")
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect(),
            ),
            slots: Vec::new(),
        };
        {
            let mut retained = Vec::new();
            for (index, child) in children.iter().enumerate() {
                path.push(index);
                if let Some(id) = paths.get(path) {
                    let child_body = Self::extract(child, path, Some(id), paths, nodes);
                    nodes.insert(
                        id.clone(),
                        Node {
                            placement: Some(Placement {
                                parent: parent.map(str::to_owned),
                                rank: Rank::original(index),
                            }),
                            body: child_body,
                        },
                    );
                    retained.push(Value::Null);
                    body.slots.push(index);
                } else {
                    retained.push(child.clone());
                }
                path.pop();
            }
            body.raw["content"] = Value::Array(retained);
        }
        body
    }

    fn body(&self, parent: Option<&str>) -> Result<&Body> {
        match parent {
            None => Ok(&self.root),
            Some(id) => Ok(&self.live(id)?.body),
        }
    }

    fn live(&self, id: &str) -> Result<&Node> {
        let node = self
            .nodes
            .get(id)
            .ok_or_else(|| Error::invalid("block not found"))?;
        let mut parent = Some(id);
        let mut seen = BTreeSet::new();
        while let Some(id) = parent {
            if !seen.insert(id) {
                return Err(Error::invalid("block has cyclic placement"));
            }
            parent = self
                .nodes
                .get(id)
                .and_then(|node| node.placement.as_ref())
                .ok_or_else(|| Error::invalid("block is deleted"))?
                .parent
                .as_deref();
        }
        Ok(node)
    }

    fn siblings<'a>(&'a self, parent: Option<&str>) -> Result<Vec<(Rank, Option<&'a str>)>> {
        let body = self.body(parent)?;
        let mut siblings = body.raw["content"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter(|(index, _)| !body.slots.contains(index))
            .map(|(index, _)| (Rank::original(index), None))
            .collect::<Vec<_>>();
        siblings.extend(self.nodes.iter().filter_map(|(id, node)| {
            let placement = node.placement.as_ref()?;
            (placement.parent.as_deref() == parent)
                .then(|| (placement.rank.clone(), Some(id.as_str())))
        }));
        siblings.sort_unstable();
        Ok(siblings)
    }

    fn destination(&self, target: &BlockDestination) -> Result<Placement> {
        let (parent, anchor) = match target {
            BlockDestination::End { parent } => (parent.clone(), None),
            BlockDestination::Before(id) | BlockDestination::After(id) => (
                self.live(id)?
                    .placement
                    .as_ref()
                    .expect("live placement")
                    .parent
                    .clone(),
                Some(id),
            ),
        };
        if let Some(id) = parent.as_deref() {
            let body = self.body(Some(id))?;
            if !matches!(
                body.raw["type"].as_str(),
                Some(
                    "section"
                        | "column"
                        | "blockquote"
                        | "callout"
                        | "bullet_list"
                        | "ordered_list"
                        | "task_list"
                        | "list_item"
                        | "task_item"
                        | "table_cell"
                        | "table_header"
                )
            ) {
                return Err(Error::invalid("destination does not accept block children"));
            }
        }
        let siblings = self.siblings(parent.as_deref())?;
        let index = if let Some(anchor) = anchor {
            siblings
                .iter()
                .position(|(_, id)| *id == Some(anchor))
                .ok_or_else(|| Error::invalid("destination block missing"))?
                + usize::from(matches!(target, BlockDestination::After(_)))
        } else {
            siblings.len()
        };
        let left = index.checked_sub(1).map(|i| &siblings[i].0);
        let right = siblings.get(index).map(|(rank, _)| rank);
        Ok(Placement {
            parent,
            rank: Rank::between(left, right),
        })
    }

    fn repair_cycles(&mut self) {
        let mut finished = BTreeSet::new();
        let mut reroot = Vec::new();
        for id in self.nodes.keys() {
            let mut path: Vec<&str> = Vec::new();
            let mut indices: BTreeMap<&str, usize> = BTreeMap::new();
            let mut current = Some(id.as_str());
            while let Some(id) = current {
                if finished.contains(id) {
                    break;
                }
                if let Some(&start) = indices.get(id) {
                    reroot.push(
                        path[start..]
                            .iter()
                            .min()
                            .expect("cycle has members")
                            .to_string(),
                    );
                    break;
                }
                indices.insert(id, path.len());
                path.push(id);
                current = self
                    .nodes
                    .get(id)
                    .and_then(|node| node.placement.as_ref())
                    .and_then(|place| place.parent.as_deref());
            }
            finished.extend(path);
        }
        // Both local moves were legal. Break the merged cycle deterministically while keeping
        // every block, with the original placement register available for history or undo.
        for id in reroot {
            if let Some(place) = self
                .nodes
                .get_mut(&id)
                .and_then(|node| node.placement.as_mut())
            {
                place.parent = None;
            }
        }
    }

    fn render(&self) -> Result<Value> {
        let mut children = BTreeMap::<Option<&str>, Vec<(&Rank, &str)>>::new();
        for (id, node) in &self.nodes {
            if let Some(position) = &node.placement {
                children
                    .entry(position.parent.as_deref())
                    .or_default()
                    .push((&position.rank, id));
            }
        }
        for items in children.values_mut() {
            items.sort_unstable();
        }
        self.render_node(None, &children)
    }

    fn render_node<'a>(
        &'a self,
        parent: Option<&'a str>,
        by_parent: &BTreeMap<Option<&'a str>, Vec<(&'a Rank, &'a str)>>,
    ) -> Result<Value> {
        let body = if let Some(id) = parent {
            &self.nodes[id].body
        } else {
            &self.root
        };
        let mut raw = body.raw.clone();
        if let Some(id) = parent
            && (raw["attrs"].is_object() || raw["attrs"].is_null())
        {
            notes::set_id(&mut raw, id)?;
        }
        let mut content = Vec::new();
        let mut moved = by_parent.get(&parent).into_iter().flatten().peekable();
        if let Some(children) = body.raw["content"].as_array() {
            for (index, child) in children.iter().enumerate() {
                if body.slots.binary_search(&index).is_ok() {
                    continue;
                }
                let target = Rank::original(index);
                while moved.peek().is_some_and(|(rank, _)| **rank < target) {
                    let (_, id) = moved.next().expect("peeked child");
                    content.push(self.render_node(Some(id), by_parent)?);
                }
                content.push(child.clone());
            }
        }
        for (_, id) in moved {
            content.push(self.render_node(Some(id), by_parent)?);
        }
        if !content.is_empty() || body.raw["content"].is_array() {
            raw["content"] = Value::Array(content);
        }
        Ok(raw)
    }
}

// Register values identify both ends of a local change. Undo is conditional on the
// original write still winning, so another actor's later move or type change survives.
#[derive(Clone)]
pub(crate) struct BlockChange(Change);

#[derive(Clone)]
enum Change {
    Register {
        key: String,
        previous: Option<String>,
        written: String,
    },
    Text(Box<crate::undo::Edit>),
    Marks(MarkChange),
}

#[derive(Clone)]
struct MarkChange {
    block: String,
    name: String,
    start: Cursor,
    end: Cursor,
    before: Vec<(Cursor, Cursor, String)>,
    written: Vec<(Cursor, Cursor, String)>,
}

impl Replica {
    pub(crate) fn has_block_edits(&self, note: &str) -> Result<bool> {
        Ok(self.doc.keys(self.entry(note)?).any(|key| {
            key.starts_with(LOCATION) || key.starts_with(BODY) || key.starts_with(ATTRIBUTE)
        }))
    }

    fn block_tree(&self, note: &str, source: &Value) -> Result<Tree> {
        let mut tree = Tree::from_source(note, source)?;
        let entry = self.entry(note)?;
        for key in self.doc.keys(&entry) {
            if let Some(id) = key.strip_prefix(BODY) {
                let body = serde_json::from_str::<Option<Body>>(&self.string(&entry, &key)?)?;
                if let Some(body) = body {
                    if let Some(node) = tree.nodes.get_mut(id) {
                        node.body = body;
                    } else {
                        tree.nodes.insert(
                            id.into(),
                            Node {
                                placement: None,
                                body,
                            },
                        );
                    }
                }
            }
        }
        for key in self.doc.keys(&entry) {
            if let Some(id) = key.strip_prefix(LOCATION)
                && let Some(node) = tree.nodes.get_mut(id)
            {
                // The wire uses an object for placement, false for a tombstone, and null for baseline.
                let placement = self.string(&entry, &key)?;
                if placement != "null" {
                    node.placement = if placement == "false" {
                        None
                    } else {
                        Some(serde_json::from_str(&placement)?)
                    };
                }
            }
        }
        tree.repair_cycles();
        Ok(tree)
    }

    pub(crate) fn block_template(&self, note: &str) -> Result<Value> {
        let mut source = self.template(note)?;
        if self.has_block_edits(note)? {
            let mut tree = self.block_tree(note, &source)?;
            let entry = self.entry(note)?;
            for key in self.doc.keys(&entry) {
                if let Some(address) = key.strip_prefix(ATTRIBUTE) {
                    let (id, name): (String, String) = serde_json::from_str(address)?;
                    // JSON null means the register was undone; a one-item array can hold an explicit null.
                    let patch =
                        serde_json::from_str::<Option<[Value; 1]>>(&self.string(&entry, &key)?)?;
                    if let Some([value]) = patch
                        && let Some(node) = tree.nodes.get_mut(&id)
                    {
                        node.body.raw["attrs"][name] = value;
                    }
                }
            }
            source["doc"] = tree.render()?;
            self.project_fragment_books(note, &entry, &mut source)?;
        }
        Ok(source)
    }

    fn block_write(
        &mut self,
        entry: &ObjId,
        key: String,
        value: String,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        let previous = self
            .doc
            .get(entry, &key)?
            .and_then(|(value, _)| value.as_str().map(str::to_owned));
        if previous.as_deref() == Some(&value) {
            return Ok(());
        }
        self.doc.put(entry, &key, value.clone())?;
        changes.push(BlockChange(Change::Register {
            key,
            previous,
            written: value,
        }));
        Ok(())
    }

    pub(crate) fn reverse_blocks(
        &mut self,
        note: &str,
        changes: Vec<BlockChange>,
    ) -> Result<Vec<BlockChange>> {
        let entry = self.entry(note)?;
        let mut reversed = Vec::new();
        for BlockChange(change) in changes.into_iter().rev() {
            match change {
                Change::Register {
                    key,
                    previous,
                    written,
                } => {
                    if self.strings(&entry, &key)?.as_slice() == [written] {
                        self.block_write(
                            &entry,
                            key,
                            previous.unwrap_or_else(|| "null".into()),
                            &mut reversed,
                        )?;
                    }
                }
                Change::Text(edit) => {
                    if let Some(inverse) = self.reverse_text_edit(*edit)? {
                        reversed.push(BlockChange(Change::Text(Box::new(inverse))));
                    }
                }
                Change::Marks(change) => {
                    if let Some(inverse) = self.reverse_marks(note, change)? {
                        reversed.push(BlockChange(Change::Marks(inverse)));
                    }
                }
            }
        }
        Ok(reversed)
    }
}

impl Replica {
    pub fn execute_block(&mut self, note: &str, command: BlockCommand) -> Result<BlockResult> {
        self.edit_blocks(note, |replica, changes| {
            let before = match &command {
                BlockCommand::ApplyTemplate {
                    block, expected, ..
                } => Some((block.clone(), expected.clone())),
                _ => None,
            };
            let mut result = replica.apply_block_command(note, command, changes)?;
            if let (Some((before, text)), Some(BlockSelection::Block(id))) =
                (before, &result.selection)
            {
                let blocks = replica.note_blocks(note)?;
                let root = blocks
                    .iter()
                    .find(|b| b.id == *id)
                    .ok_or_else(|| Error::invalid("inserted block missing"))?;
                let next = if let Some(child) = blocks
                    .iter()
                    .find(|b| b.editable_text && b.path.starts_with(&root.path))
                {
                    Some((child.id.clone(), child.text.clone()))
                } else {
                    let mut path = root.path.clone();
                    *path.last_mut().expect("block has a position") += 1;
                    if let Some(next) = blocks
                        .iter()
                        .find(|b| b.path == path && b.kind == "paragraph" && b.editable_text)
                    {
                        Some((next.id.clone(), next.text.clone()))
                    } else {
                        match replica
                            .apply_block_command(
                                note,
                                BlockCommand::Insert {
                                    destination: BlockDestination::After(root.id.clone()),
                                    block: json!({"type":"paragraph"}),
                                },
                                changes,
                            )?
                            .selection
                        {
                            Some(BlockSelection::Block(id)) => Some((id, String::new())),
                            _ => None,
                        }
                    }
                };
                if let Some((next, contents)) = next {
                    let history = BlockRangeHistory::between_carets(
                        (&before, &text, text.chars().count()),
                        (&next, &contents, 0),
                    );
                    result.selection = Some(BlockSelection::Text {
                        block: next,
                        start: 0,
                        end: 0,
                    });
                    return Ok((result, Some(history)));
                }
            }
            Ok((result, None))
        })
    }

    fn edit_blocks<T>(
        &mut self,
        note: &str,
        edit: impl FnOnce(&mut Self, &mut Vec<BlockChange>) -> Result<(T, Option<BlockRangeHistory>)>,
    ) -> Result<T> {
        self.require_note(note)?;
        let mut changes = Vec::new();
        match edit(self, &mut changes) {
            Ok((result, range)) => {
                if changes.is_empty() {
                    self.doc.rollback();
                } else {
                    self.commit("edit note blocks");
                    self.remember(crate::undo::Edit::Blocks {
                        note: note.into(),
                        changes,
                        range,
                    });
                }
                Ok(result)
            }
            Err(error) => {
                self.doc.rollback();
                Err(error)
            }
        }
    }

    fn apply_block_command(
        &mut self,
        note: &str,
        command: BlockCommand,
        changes: &mut Vec<BlockChange>,
    ) -> Result<BlockResult> {
        let base = self.template(note)?;
        let tree = self.block_tree(note, &base)?;
        let entry = self.entry(note)?;
        let before = self.block_template(note)?;
        let blocks = notes::blocks(note, &before)?;
        self.bind_legacy_paragraphs(note, &blocks)?;
        let selection = match command {
            BlockCommand::UnwrapColumns { block } => {
                self.unwrap_columns(&tree, &entry, &block, changes)?;
                None
            }
            BlockCommand::EnsureProperties => {
                if blocks.first().is_none_or(|b| b.raw["type"] != "properties") {
                    // Independent first edits on different devices address the same metadata node.
                    let id = format!("arx-page-properties-{note}");
                    if tree.nodes.get(&id).is_some_and(|node| {
                        node.body.raw["type"] != "properties" || node.placement.is_some()
                    }) {
                        return Err(Error::invalid("reserved page properties id already in use"));
                    }
                    let destination = blocks
                        .first()
                        .map_or(BlockDestination::End { parent: None }, |b| {
                            BlockDestination::Before(b.id.clone())
                        });
                    let placement = tree.destination(&destination)?;
                    let raw = json!({"type":"properties","attrs":{"favorite":false,"tags":[],"fields":[]}});
                    self.write_subtree(&entry, raw, placement.clone(), changes, Some(&id))?;
                    self.place(&entry, &id, Some(&placement), changes)?;
                }
                None
            }
            BlockCommand::ResolveConflict { block, choice } => {
                self.resolve_conflict(&tree, &entry, &block, choice, changes)?;
                None
            }
            BlockCommand::Table { block, edit } => {
                self.edit_table(&tree, &entry, &block, edit, changes)?;
                Some(BlockSelection::Block(block))
            }
            BlockCommand::Context { selection, action } => {
                self.context_key(note, &tree, &entry, &selection, action, changes)?
            }
            BlockCommand::ApplyTemplate {
                block,
                expected,
                mut template,
            } => {
                let source = self
                    .open_note_block(note, &block)?
                    .ok_or_else(|| Error::invalid("paragraph missing"))?;
                if !source.editable_text || source.kind != "paragraph" || source.text != expected {
                    return Err(Error::invalid("paragraph changed before applying template"));
                }
                if matches!(
                    template["type"].as_str(),
                    Some("paragraph" | "heading" | "code_block" | "math_block")
                ) && !notes::rich_text(&template).is_some_and(|(text, _)| text.is_empty())
                {
                    return Err(Error::invalid("replacement text template must start empty"));
                }
                let placement = tree
                    .live(&block)?
                    .placement
                    .clone()
                    .expect("live placement");
                // A list item keeps a paragraph as its first child.
                let keep_leading_paragraph = source.path.last() == Some(&0)
                    && template["type"] != "paragraph"
                    && matches!(
                        tree.body(placement.parent.as_deref())?.raw["type"].as_str(),
                        Some("list_item" | "task_item")
                    );
                self.require_rich_text(note, &block)?;
                self.change_text(note, &block, 0, expected.chars().count(), "", changes)?;
                if keep_leading_paragraph {
                    let after = tree.destination(&BlockDestination::After(block))?;
                    let id = self.add_subtree(&entry, template, after, changes)?;
                    return Ok(BlockResult {
                        selection: Some(BlockSelection::Block(id)),
                    });
                }
                let fields = template
                    .as_object_mut()
                    .ok_or_else(|| Error::invalid("invalid block template"))?;
                for (key, value) in source.raw.as_object().expect("paragraph") {
                    if key == "attrs" {
                        if let Some(attrs) = value.as_object() {
                            let target = fields
                                .entry("attrs")
                                .or_insert_with(|| json!({}))
                                .as_object_mut()
                                .ok_or_else(|| Error::invalid("invalid template attributes"))?;
                            for (name, value) in attrs {
                                if target.get(name).is_some_and(|current| current != value) {
                                    return Err(Error::invalid(
                                        "template conflicts with an existing paragraph attribute",
                                    ));
                                }
                                target.insert(name.clone(), value.clone());
                            }
                        }
                    } else if key != "content" && key != "type" {
                        if fields.get(key).is_some_and(|current| current != value) {
                            return Err(Error::invalid(
                                "template conflicts with existing paragraph metadata",
                            ));
                        }
                        fields.insert(key.clone(), value.clone());
                    }
                }
                self.write_subtree(&entry, template, placement, changes, Some(&block))?;
                Some(BlockSelection::Block(block))
            }
            BlockCommand::Insert { destination, block } => {
                let placement = tree.destination(&destination)?;
                let block = self.add_subtree(&entry, block, placement, changes)?;
                Some(BlockSelection::Block(block))
            }
            BlockCommand::Move { block, destination } => {
                let origin = tree
                    .live(&block)?
                    .placement
                    .as_ref()
                    .expect("live placement");
                if matches!(&destination, BlockDestination::Before(id) | BlockDestination::After(id) if *id == block)
                {
                    return Ok(BlockResult {
                        selection: Some(BlockSelection::Block(block)),
                    });
                }
                let placement = tree.destination(&destination)?;
                let mut parent = placement.parent.as_deref();
                while let Some(id) = parent {
                    if id == block {
                        return Err(Error::invalid("cannot move a block into its own subtree"));
                    }
                    parent = tree
                        .live(id)?
                        .placement
                        .as_ref()
                        .and_then(|location| location.parent.as_deref());
                }
                if origin.parent != placement.parent
                    && let Some(parent) = origin.parent.as_deref()
                    && tree.body(Some(parent))?.raw["type"] == "column"
                    && tree.siblings(Some(parent))?.len() == 1
                {
                    self.add_subtree(&entry, json!({"type":"paragraph"}), origin.clone(), changes)?;
                }
                self.place(&entry, &block, Some(&placement), changes)?;
                Some(BlockSelection::Block(block))
            }
            BlockCommand::Duplicate { block } => {
                let raw = self
                    .open_note_block(note, &block)?
                    .ok_or_else(|| Error::invalid("block missing"))?
                    .raw;
                let placement = tree.destination(&BlockDestination::After(block))?;
                let block = self.add_subtree(&entry, raw, placement, changes)?;
                Some(BlockSelection::Block(block))
            }
            BlockCommand::Delete { block } => {
                tree.live(&block)?;
                self.place(&entry, &block, None, changes)?;
                None
            }
            BlockCommand::SetAttributes { block, attrs } => {
                let current = blocks
                    .iter()
                    .find(|node| node.id == block)
                    .ok_or_else(|| Error::invalid("block not found"))?;
                if attrs.keys().any(|name| name.is_empty() || name == "arxId")
                    || current.raw.get("attrs").is_some_and(|v| !v.is_object())
                {
                    return Err(Error::invalid("invalid block attributes"));
                }
                for (name, value) in attrs {
                    if current.raw["attrs"].get(&name) != Some(&value) {
                        self.block_write(
                            &entry,
                            format!("{ATTRIBUTE}{}", serde_json::to_string(&(&block, name))?),
                            serde_json::to_string(&[value])?,
                            changes,
                        )?;
                    }
                }
                Some(BlockSelection::Block(block))
            }
            BlockCommand::ChangeType { block, kind } => {
                let mut body = tree.live(&block)?.body.clone();
                let text = self.require_rich_text(note, &block)?;
                if !matches!(kind.as_str(), "paragraph" | "heading" | "code_block") {
                    return Err(Error::invalid("unsupported text block type"));
                }
                if kind == "code_block" && !self.doc.marks(&text)?.is_empty() {
                    return Err(Error::invalid(
                        "remove inline marks before converting to code",
                    ));
                }
                if body.raw["type"] != kind {
                    body.raw["type"] = json!(kind);
                    if body.raw["type"] == "heading" && !body.raw["attrs"]["level"].is_number() {
                        notes::set_id(&mut body.raw, &block)?;
                        body.raw["attrs"]["level"] = json!(1);
                    }
                    // The text CRDT is shared across the editable block types.
                    body.raw
                        .as_object_mut()
                        .expect("text block")
                        .remove("content");
                    self.block_write(
                        &entry,
                        format!("{BODY}{block}"),
                        serde_json::to_string(&body)?,
                        changes,
                    )?;
                }
                Some(BlockSelection::Block(block))
            }
            BlockCommand::Split { selection } => {
                let (block, start, end) = text_selection(&selection)?;
                let placement = tree.destination(&BlockDestination::After(block.into()))?;
                let source = self.require_rich_text(note, block)?;
                check_range(&self.doc, &source, start, end)?;
                let text = self.doc.text(&source)?;
                let marks = self.doc.marks(&source)?;
                let right = text.chars().skip(end).collect::<String>();
                let right_marks = marks
                    .iter()
                    .filter_map(|mark| clipped(mark, end, text.chars().count(), 0))
                    .collect::<Vec<_>>();
                let mut raw = tree.live(block)?.body.raw.clone();
                notes::with_marks(&mut raw, &right, &right_marks)?;
                let right = self.add_subtree(&entry, raw, placement, changes)?;
                self.change_text(
                    note,
                    block,
                    start,
                    text.chars().count() - start,
                    "",
                    changes,
                )?;
                Some(BlockSelection::Text {
                    block: right,
                    start: 0,
                    end: 0,
                })
            }
            BlockCommand::Merge { first, second } => {
                let first_node = tree.live(&first)?;
                let second_node = tree.live(&second)?;
                let parent = first_node
                    .placement
                    .as_ref()
                    .expect("live placement")
                    .parent
                    .as_deref();
                let siblings = tree.siblings(parent)?;
                if !siblings
                    .windows(2)
                    .any(|pair| pair[0].1 == Some(&first) && pair[1].1 == Some(&second))
                {
                    return Err(Error::invalid("merge requires adjacent sibling blocks"));
                }
                let left = self.require_rich_text(note, &first)?;
                let right = self.require_rich_text(note, &second)?;
                let text = self.doc.text(&right)?;
                let marks = self.doc.marks(&right)?;
                if [&first_node.body, &second_node.body].iter().any(|body| {
                    matches!(body.raw["type"].as_str(), Some("code_block" | "math_block"))
                }) && first_node.body.raw["type"] != second_node.body.raw["type"]
                {
                    return Err(Error::invalid(
                        "merge source blocks only with the same type",
                    ));
                }
                if !merge_keeps_metadata(&first_node.body.raw, &second_node.body.raw) {
                    return Err(Error::invalid("merge would discard block metadata"));
                }
                let end = self.doc.length(&left);
                self.change_text(note, &first, end, 0, &text, changes)?;
                for mark in marks {
                    let value = mark
                        .value()
                        .as_str()
                        .ok_or_else(|| Error::invalid("invalid inline mark"))?;
                    self.write_marks(
                        &first,
                        &left,
                        mark.name(),
                        mark.start + end..mark.end + end,
                        Some(value),
                        changes,
                    )?;
                }
                self.place(&entry, &second, None, changes)?;
                Some(BlockSelection::Text {
                    block: first,
                    start: end,
                    end,
                })
            }
            BlockCommand::SetMark {
                selection,
                mark,
                enabled,
            } => {
                let (block, start, end) = text_selection(&selection)?;
                if matches!(tree.kind(block)?, "code_block" | "math_block") {
                    return Err(Error::invalid("source blocks do not accept inline marks"));
                }
                let name = mark_name(&mark, enabled)?;
                let text = self.require_rich_text(note, block)?;
                check_range(&self.doc, &text, start, end)?;
                if start != end {
                    self.write_marks(
                        block,
                        &text,
                        name,
                        start..end,
                        enabled.then(|| mark.to_string()).as_deref(),
                        changes,
                    )?;
                }
                Some(selection)
            }
        };
        Ok(BlockResult { selection })
    }

    fn add_subtree(
        &mut self,
        entry: &ObjId,
        raw: Value,
        placement: Placement,
        changes: &mut Vec<BlockChange>,
    ) -> Result<String> {
        self.write_subtree(entry, raw, placement, changes, None)
    }

    fn write_subtree(
        &mut self,
        entry: &ObjId,
        mut raw: Value,
        placement: Placement,
        changes: &mut Vec<BlockChange>,
        existing: Option<&str>,
    ) -> Result<String> {
        let root = existing
            .map(str::to_owned)
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        if !raw["type"]
            .as_str()
            .is_some_and(|kind| !kind.is_empty() && kind != "doc" && kind != "text")
        {
            return Err(Error::invalid("invalid inserted block"));
        }
        notes::set_id(&mut raw, &root)?;
        let mut source = json!({"doc": {"content": [raw]}});
        let paths = notes::blocks(&root, &source)?
            .into_iter()
            .map(|block| block.path)
            .collect::<Vec<_>>();
        for path in paths.into_iter().skip(1) {
            notes::set_id(
                notes::at_mut(&mut source, &path),
                &Uuid::new_v4().to_string(),
            )?;
        }
        self.write_identified_subtree(
            entry,
            &source,
            placement,
            changes,
            existing,
            &BTreeSet::new(),
        )
    }

    fn write_identified_subtree(
        &mut self,
        entry: &ObjId,
        source: &Value,
        placement: Placement,
        changes: &mut Vec<BlockChange>,
        existing: Option<&str>,
        reuse_text: &BTreeSet<String>,
    ) -> Result<String> {
        let root = notes::explicit_id(&source["doc"]["content"][0])
            .ok_or_else(|| Error::invalid("missing subtree root ID"))?
            .to_owned();
        let mut tree = Tree::from_source(&root, source)?;
        tree.nodes.get_mut(&root).expect("new root").placement = Some(placement);
        for (id, node) in tree.nodes {
            if existing != Some(id.as_str())
                && !reuse_text.contains(&id)
                && let Some((text, marks)) = notes::rich_text(&node.body.raw)
            {
                self.seed_text(entry, &id, &text, marks)?;
            }
            self.block_write(
                entry,
                format!("{BODY}{id}"),
                serde_json::to_string(&node.body)?,
                changes,
            )?;
            if existing != Some(id.as_str()) {
                self.place(entry, &id, node.placement.as_ref(), changes)?;
            }
        }
        Ok(root)
    }

    fn place(
        &mut self,
        entry: &ObjId,
        id: &str,
        placement: Option<&Placement>,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        let value = if let Some(placement) = placement {
            serde_json::to_string(placement)?
        } else {
            "false".into()
        };
        self.block_write(entry, format!("{LOCATION}{id}"), value, changes)
    }

    fn require_rich_text(&mut self, note: &str, block: &str) -> Result<ObjId> {
        if let Some(text) = self.find_editable_text(note, block)? {
            return Ok(text);
        }
        let body = self
            .open_note_block(note, block)?
            .ok_or_else(|| Error::invalid("block not found"))?;
        let (text, marks) = notes::rich_text(&body.raw)
            .ok_or_else(|| Error::invalid("block has opaque inline content"))?;
        self.seed_text(&self.entry(note)?, block, &text, marks)?;
        self.find_editable_text(note, block)?
            .ok_or_else(|| Error::invalid("editable text missing"))
    }

    fn change_text(
        &mut self,
        note: &str,
        block: &str,
        offset: usize,
        delete: usize,
        insert: &str,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        if let Some(edit) = self.capture_text_edit(note, block, offset, delete, insert)? {
            changes.push(BlockChange(Change::Text(Box::new(edit))));
        }
        Ok(())
    }
}

fn text_selection(selection: &BlockSelection) -> Result<(&str, usize, usize)> {
    match selection {
        BlockSelection::Text { block, start, end } => Ok((block, *start, *end)),
        BlockSelection::Block(_) | BlockSelection::Range(_) => {
            Err(Error::invalid("a text selection is required"))
        }
    }
}

fn check_range(doc: &impl ReadDoc, text: &ObjId, start: usize, end: usize) -> Result<()> {
    if start > end || end > doc.length(text) {
        return Err(Error::invalid("invalid text selection"));
    }
    Ok(())
}

fn merge_keeps_metadata(first: &Value, second: &Value) -> bool {
    fn same_fields(first: &Value, second: &Value, skip: &[&str]) -> bool {
        second.as_object().is_some_and(|fields| {
            fields
                .iter()
                .all(|(key, value)| skip.contains(&key.as_str()) || first.get(key) == Some(value))
        })
    }
    let attrs = second.get("attrs");
    same_fields(first, second, &["type", "attrs", "content"])
        && attrs
            .is_none_or(|attrs| attrs.is_null() || same_fields(&first["attrs"], attrs, &["arxId"]))
}

fn mark_name(mark: &Value, enabled: bool) -> Result<&str> {
    let name = mark["type"]
        .as_str()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| Error::invalid("invalid inline mark type"))?;
    if enabled && name == "link" && !mark["attrs"]["href"].as_str().is_some_and(safe_link) {
        return Err(Error::invalid("invalid inline link"));
    }
    Ok(name)
}

fn safe_link(href: &str) -> bool {
    let clean = href.trim();
    if clean.is_empty() || clean.chars().any(|c| c.is_control()) {
        return false;
    }
    let scheme = clean
        .split(['/', '?', '#'])
        .next()
        .and_then(|part| part.split_once(':'))
        .map(|(scheme, _)| scheme.to_ascii_lowercase());
    scheme.is_none_or(|scheme| matches!(scheme.as_str(), "http" | "https" | "mailto" | "arx"))
}

fn clipped(mark: &Mark, start: usize, end: usize, offset: usize) -> Option<Mark> {
    let first = mark.start.max(start);
    let last = mark.end.min(end);
    (first < last).then(|| {
        Mark::new(
            mark.name().into(),
            mark.value().clone(),
            first - start + offset,
            last - start + offset,
        )
    })
}

impl Replica {
    fn write_marks(
        &mut self,
        block: &str,
        text: &ObjId,
        name: &str,
        range: Range<usize>,
        value: Option<&str>,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        let Range { start, end } = range;
        let before = self.mark_ranges(text, name, start, end)?;
        let from = self.text_cursor(text, start)?;
        let to = self.text_cursor(text, end)?;
        if let Some(value) = value {
            self.doc.mark(
                text,
                Mark::new(name.into(), value, start, end),
                ExpandMark::None,
            )?;
        } else {
            self.doc.unmark(text, name, start, end, ExpandMark::None)?;
        }
        let written = self.mark_ranges(text, name, start, end)?;
        if written != before {
            changes.push(BlockChange(Change::Marks(MarkChange {
                block: block.into(),
                name: name.into(),
                start: from,
                end: to,
                before,
                written,
            })));
        }
        Ok(())
    }

    fn text_cursor(&self, text: &ObjId, position: usize) -> Result<Cursor> {
        let position = if position == self.doc.length(text) {
            CursorPosition::End
        } else {
            position.into()
        };
        Ok(self.doc.get_cursor(text, position, None)?)
    }

    fn mark_ranges(
        &self,
        text: &ObjId,
        name: &str,
        start: usize,
        end: usize,
    ) -> Result<Vec<(Cursor, Cursor, String)>> {
        self.doc
            .marks(text)?
            .iter()
            .filter(|mark| mark.name() == name && mark.start < end && mark.end > start)
            .map(|mark| {
                let value = mark
                    .value()
                    .as_str()
                    .ok_or_else(|| Error::invalid("invalid inline mark"))?;
                Ok((
                    self.text_cursor(text, mark.start.max(start))?,
                    self.text_cursor(text, mark.end.min(end))?,
                    value.to_owned(),
                ))
            })
            .collect()
    }

    fn reverse_marks(&mut self, note: &str, change: MarkChange) -> Result<Option<MarkChange>> {
        let Some(text) = self.find_editable_text(note, &change.block)? else {
            return Ok(None);
        };
        let start = self.doc.get_cursor_position(&text, &change.start, None)?;
        let end = self.doc.get_cursor_position(&text, &change.end, None)?;
        if start >= end || self.mark_ranges(&text, &change.name, start, end)? != change.written {
            return Ok(None);
        }
        self.doc
            .unmark(&text, &change.name, start, end, ExpandMark::None)?;
        for (start, end, value) in &change.before {
            let start = self.doc.get_cursor_position(&text, start, None)?;
            let end = self.doc.get_cursor_position(&text, end, None)?;
            if start < end {
                self.doc.mark(
                    &text,
                    Mark::new(change.name.clone(), value.clone(), start, end),
                    ExpandMark::None,
                )?;
            }
        }
        Ok(Some(MarkChange {
            written: self.mark_ranges(&text, &change.name, start, end)?,
            before: change.written,
            ..change
        }))
    }
}

impl Replica {
    /// Applies a replacement as a minimal grapheme-safe splice, leaving other spans intact.
    pub fn edit_text_block_by_id(
        &mut self,
        note: &str,
        block: &str,
        replacement: &str,
    ) -> Result<()> {
        let result = (|| {
            let text = self.require_rich_text(note, block)?;
            let before = self.doc.text(text)?;
            let (range, insert) = crate::changed_range(&before, replacement);
            let start = before[..range.start].chars().count();
            let delete = before[range].chars().count();
            self.capture_text_edit(note, block, start, delete, insert)
        })();
        match result {
            Ok(Some(edit)) => {
                self.commit("edit note text");
                self.remember(edit);
                Ok(())
            }
            Ok(None) => {
                self.doc.rollback();
                Ok(())
            }
            Err(error) => {
                self.doc.rollback();
                Err(error)
            }
        }
    }
}

impl BlockChange {
    pub(crate) fn remap_text(
        &mut self,
        address: &crate::text::TextAddress,
        replacements: &[(&Cursor, Cursor)],
    ) {
        match &mut self.0 {
            Change::Text(edit) => edit.remap_text(address, replacements),
            Change::Marks(mark) if address.block.as_deref() == Some(&mark.block) => {
                for cursor in std::iter::once(&mut mark.start)
                    .chain(std::iter::once(&mut mark.end))
                    .chain(
                        mark.before
                            .iter_mut()
                            .chain(&mut mark.written)
                            .flat_map(|(start, end, _)| [start, end]),
                    )
                {
                    if let Some((_, replacement)) =
                        replacements.iter().find(|(old, _)| *old == cursor)
                    {
                        *cursor = replacement.clone();
                    }
                }
            }
            _ => {}
        }
    }
}

impl Replica {
    pub(crate) fn apply_block_external(
        &mut self,
        note: &str,
        current: &Value,
        incoming: &Value,
    ) -> Result<()> {
        let mut base = self.template(note)?;
        let live = self.block_tree(note, &base)?;
        let old = Tree::from_source(note, current)?;
        let new = Tree::from_source(note, incoming)?;
        let entry = self.entry(note)?;
        let mut ignored = Vec::new();
        let envelope = |source: &Value| {
            let mut envelope = source.clone();
            envelope["doc"]
                .as_object_mut()
                .expect("note doc")
                .remove("content");
            envelope
        };
        if !same_unaddressed(&old.root, &new.root) {
            return Err(Error::invalid(
                "ambiguous external edit to opaque root children",
            ));
        }
        if envelope(current) != envelope(incoming) {
            let mut updated = envelope(incoming);
            updated["doc"]["content"] = base["doc"]["content"].take();
            self.doc.put(&entry, "template", updated.to_string())?;
        }
        let blocks = notes::blocks(note, current)?;
        self.bind_legacy_paragraphs(note, &blocks)?;
        for (id, before) in &old.nodes {
            if !new.nodes.contains_key(id) {
                let deleted_ancestor = before
                    .placement
                    .as_ref()
                    .and_then(|location| location.parent.as_ref())
                    .is_some_and(|parent| !new.nodes.contains_key(parent));
                if !deleted_ancestor {
                    self.place(&entry, id, None, &mut ignored)?;
                }
            }
        }
        for (id, after) in &new.nodes {
            let (before, body) = match old.nodes.get(id) {
                None => {
                    if live.nodes.contains_key(id)
                        || self.doc.get(&entry, format!("{LOCATION}{id}"))?.is_some()
                        || self.find_editable_text(note, id)?.is_some()
                    {
                        return Err(Error::invalid("external block ID was already used"));
                    }
                    if let Some((text, marks)) = notes::rich_text(&after.body.raw) {
                        self.seed_text(&entry, id, &text, marks)?;
                    }
                    (None, after.body.clone())
                }
                Some(before) => {
                    let mut body = after.body.clone();
                    match (
                        notes::rich_text(&before.body.raw),
                        notes::rich_text(&after.body.raw),
                    ) {
                        (Some((previous, before_marks)), Some((value, after_marks))) => {
                            let paint = previous != value
                                || !notes::same_marks(
                                    &before_marks,
                                    &after_marks,
                                    value.chars().count(),
                                );
                            if paint {
                                let text = self.require_rich_text(note, id)?;
                                self.doc.update_text(&text, &value)?;
                                let active = self.doc.marks(&text)?;
                                let names = active
                                    .iter()
                                    .chain(&after_marks)
                                    .map(|mark| mark.name())
                                    .collect::<BTreeSet<_>>();
                                for name in names {
                                    let prior = active
                                        .iter()
                                        .filter(|mark| mark.name() == name)
                                        .cloned()
                                        .collect::<Vec<_>>();
                                    let desired = after_marks
                                        .iter()
                                        .filter(|mark| mark.name() == name)
                                        .cloned()
                                        .collect::<Vec<_>>();
                                    if !notes::same_marks(&prior, &desired, value.chars().count()) {
                                        for span in prior {
                                            self.doc.unmark(
                                                &text,
                                                name,
                                                span.start,
                                                span.end,
                                                ExpandMark::None,
                                            )?;
                                        }
                                        for span in desired {
                                            self.doc.mark(&text, span, ExpandMark::None)?;
                                        }
                                    }
                                }
                            }
                            if before.body.raw["type"] != after.body.raw["type"] {
                                body.raw
                                    .as_object_mut()
                                    .expect("text block")
                                    .remove("content");
                            } else if let Some(value) = before.body.raw.get("content") {
                                body.raw["content"] = value.clone();
                            } else {
                                body.raw
                                    .as_object_mut()
                                    .expect("text block")
                                    .remove("content");
                            }
                        }
                        (None, None) => {}
                        _ => {
                            return Err(Error::invalid(
                                "external edit changes opaque inline format",
                            ));
                        }
                    }
                    (Some(&before.body), body)
                }
            };
            if before.is_none_or(|before| before != &body) {
                self.block_write(
                    &entry,
                    format!("{BODY}{id}"),
                    serde_json::to_string(&body)?,
                    &mut ignored,
                )?;
            }
        }
        let parents = new
            .nodes
            .values()
            .filter_map(|node| {
                node.placement
                    .as_ref()
                    .map(|location| location.parent.clone())
            })
            .collect::<BTreeSet<_>>();
        for parent in &parents {
            let ordered = new.siblings(parent.as_deref())?;
            let mut left = None;
            for (index, (position, id)) in ordered.iter().enumerate() {
                let Some(id) = id else {
                    left = Some(position.clone());
                    continue;
                };
                let original = |id: &str| {
                    live.nodes
                        .get(id)
                        .and_then(|node| node.placement.as_ref())
                        .filter(|location| location.parent == *parent)
                };
                let higher = |rank: &Rank| left.as_ref().is_none_or(|bound| bound < rank);
                let right_static = ordered[index + 1..]
                    .iter()
                    .find(|(_, id)| id.is_none())
                    .map(|(rank, _)| rank);
                if let Some(location) = original(id).filter(|location| {
                    higher(&location.rank)
                        && right_static.is_none_or(|bound| &location.rank < bound)
                }) {
                    left = Some(location.rank.clone());
                    continue;
                }
                let right = ordered[index + 1..].iter().find_map(|(rank, id)| match id {
                    None => Some(rank),
                    Some(id) => original(id).map(|location| &location.rank).filter(|rank| {
                        higher(rank) && right_static.is_none_or(|bound| *rank < bound)
                    }),
                });
                let rank = Rank::between(
                    left.as_ref()
                        .filter(|left| right.is_none_or(|right| *left < right)),
                    right,
                );
                self.place(
                    &entry,
                    id,
                    Some(&Placement {
                        parent: parent.clone(),
                        rank: rank.clone(),
                    }),
                    &mut ignored,
                )?;
                left = Some(rank);
            }
        }
        Ok(())
    }
}

fn same_unaddressed(left: &Body, right: &Body) -> bool {
    fn values(body: &Body) -> impl Iterator<Item = &Value> {
        body.raw["content"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter(|(index, _)| !body.slots.contains(index))
            .map(|(_, value)| value)
    }
    values(left).eq(values(right))
}
