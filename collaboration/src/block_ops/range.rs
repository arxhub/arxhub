use super::{BlockChange, BlockCommand, BlockResult, BlockSelection, Tree, clipped};
use crate::{Error, Replica, Result, TextBuffer, notes};
use automerge::{ReadDoc, marks::ExpandMark, transaction::Transactable};
use serde_json::Value;
use std::rc::Rc;

/// An ordered text range. Offsets count Unicode scalar values within their respective blocks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BlockTextRange {
    pub first: String,
    pub start: usize,
    pub last: String,
    pub end: usize,
}

#[derive(Clone)]
pub(crate) struct BlockRangeHistory {
    before: RangeSnapshot,
    after: RangeSnapshot,
}

#[derive(Clone)]
struct RangeSnapshot {
    selection: BlockTextRange,
    first: Rc<str>,
    last: Option<Rc<str>>,
    following: Vec<String>,
}

impl BlockRangeHistory {
    pub(super) fn between_carets(before: (&str, &str, usize), after: (&str, &str, usize)) -> Self {
        let snapshot = |(id, text, at): (&str, &str, usize)| RangeSnapshot {
            selection: BlockTextRange {
                first: id.into(),
                start: at,
                last: id.into(),
                end: at,
            },
            first: Rc::from(text),
            last: None,
            following: Vec::new(),
        };
        Self {
            before: snapshot(before),
            after: snapshot(after),
        }
    }

    pub(crate) fn reversed(&self) -> Self {
        Self {
            before: self.after.clone(),
            after: self.before.clone(),
        }
    }

    pub(crate) fn restored(self, replica: &Replica, note: &str) -> Option<BlockTextRange> {
        let snapshot = self.before;
        let selection = &snapshot.selection;
        let text = |block| {
            replica
                .find_editable_text(note, block)
                .ok()
                .flatten()
                .and_then(|object| replica.doc.text(object).ok())
        };
        if text(&selection.first)?.as_str() != snapshot.first.as_ref() {
            return None;
        }
        if let Some(last) = snapshot.last {
            if text(&selection.last)?.as_str() != last.as_ref() {
                return None;
            }
            let tree = replica
                .block_tree(note, &replica.template(note).ok()?)
                .ok()?;
            let following = tree
                .text_range_tail(&selection.first, &selection.last)
                .ok()?;
            if following != snapshot.following {
                return None;
            }
        }
        Some(snapshot.selection)
    }
}

enum RangeChange<'a> {
    Replace(&'a str),
    Split,
}

impl Replica {
    /// Replaces text between ordered, inclusive block IDs, at Unicode scalar offsets.
    /// Crossing block boundaries joins compatible siblings into the first block.
    pub fn replace_block_range(
        &mut self,
        note: &str,
        first: &str,
        start: usize,
        last: &str,
        end: usize,
        inserted: &str,
    ) -> Result<BlockResult> {
        self.edit_blocks(note, |replica, changes| {
            replica.edit_text_range(
                note,
                (first, start),
                (last, end),
                RangeChange::Replace(inserted),
                changes,
            )
        })
    }

    /// One history entry for marks across neighbouring paragraphs, preserving the selection.
    pub fn format_block_range(
        &mut self,
        note: &str,
        range: BlockTextRange,
        mark: Value,
        enabled: bool,
    ) -> Result<BlockResult> {
        if range.first == range.last {
            return self.execute_block(
                note,
                BlockCommand::SetMark {
                    selection: BlockSelection::Text {
                        block: range.first,
                        start: range.start,
                        end: range.end,
                    },
                    mark,
                    enabled,
                },
            );
        }
        self.edit_blocks(note, |replica, changes| {
            let name = super::mark_name(&mark, enabled)?;
            let tree = replica.block_tree(note, &replica.template(note)?)?;
            let following = tree.text_range_tail(&range.first, &range.last)?;
            let source = replica.block_template(note)?;
            replica.bind_legacy_paragraphs(note, &notes::blocks(note, &source)?)?;
            let mut snapshot = RangeSnapshot {
                selection: range.clone(),
                first: Rc::from(""),
                last: None,
                following: following.iter().map(|id| (*id).to_owned()).collect(),
            };
            let encoded = mark.to_string();
            for id in std::iter::once(range.first.as_str()).chain(following) {
                let object = replica.require_rich_text(note, id)?;
                let text = replica.doc.text(&object)?;
                let start = if id == range.first { range.start } else { 0 };
                let end = if id == range.last {
                    range.end
                } else {
                    text.chars().count()
                };
                range_offset(&text, start)?;
                range_offset(&text, end)?;
                if start > end {
                    return Err(Error::invalid("text selection is reversed"));
                }
                if start < end {
                    replica.write_marks(
                        id,
                        &object,
                        name,
                        start..end,
                        enabled.then_some(encoded.as_str()),
                        changes,
                    )?;
                }
                if id == range.first {
                    snapshot.first = Rc::from(text);
                } else if id == range.last {
                    snapshot.last = Some(Rc::from(text));
                }
            }
            Ok((
                BlockResult {
                    selection: Some(BlockSelection::Text {
                        block: range.last,
                        start: range.end,
                        end: range.end,
                    }),
                },
                Some(BlockRangeHistory {
                    before: snapshot.clone(),
                    after: snapshot,
                }),
            ))
        })
    }

    /// Replaces a selection with a paragraph boundary, keeping the suffix in its own block.
    pub fn split_block_range(
        &mut self,
        note: &str,
        first: &str,
        start: usize,
        last: &str,
        end: usize,
    ) -> Result<BlockResult> {
        if first == last {
            let block = self
                .open_note_block(note, first)?
                .ok_or_else(|| Error::invalid("block not found"))?;
            let (text, _) = notes::rich_text(&block.raw)
                .ok_or_else(|| Error::invalid("block has opaque inline content"))?;
            range_offset(&text, start)?;
            range_offset(&text, end)?;
            return self.execute_block(
                note,
                BlockCommand::Split {
                    selection: BlockSelection::Text {
                        block: first.to_owned(),
                        start,
                        end,
                    },
                },
            );
        }
        self.edit_blocks(note, |replica, changes| {
            replica.edit_text_range(
                note,
                (first, start),
                (last, end),
                RangeChange::Split,
                changes,
            )
        })
    }

    fn edit_text_range(
        &mut self,
        note: &str,
        (first, start): (&str, usize),
        (last, end): (&str, usize),
        edit: RangeChange<'_>,
        changes: &mut Vec<BlockChange>,
    ) -> Result<(BlockResult, Option<BlockRangeHistory>)> {
        let tree = if first == last {
            None
        } else {
            Some(self.block_tree(note, &self.template(note)?)?)
        };
        let following = match &tree {
            Some(tree) => tree.text_range_tail(first, last)?,
            None => Vec::new(),
        };
        let before = self.block_template(note)?;
        self.bind_legacy_paragraphs(note, &notes::blocks(note, &before)?)?;

        let target = self.require_rich_text(note, first)?;
        let prefix = self.doc.text(&target)?;
        let from = range_offset(&prefix, start)?;
        let mut last_text = None;
        let (caret_block, caret, text) = if let Some(tree) = &tree {
            let retain_last = matches!(edit, RangeChange::Split);
            let discard = &following[..following.len() - usize::from(retain_last)];
            for id in discard {
                if !can_remove(&tree.live(id)?.body.raw) {
                    return Err(Error::invalid("text range would discard block metadata"));
                }
            }

            let tail = self.require_rich_text(note, last)?;
            let tail_text = self.doc.text(&tail)?;
            let to = range_offset(&tail_text, end)?;
            let left_len = prefix.chars().count() - start;
            let outcome = match edit {
                RangeChange::Replace(inserted) => {
                    let replacement = [inserted, &tail_text[to..]].concat();
                    self.change_text(note, first, start, left_len, &replacement, changes)?;
                    let caret = start + inserted.chars().count();
                    let suffix = end..tail_text.chars().count();
                    self.copy_suffix_marks(&target, &tail, suffix, caret)?;
                    (first, caret, self.doc.text(&target)?)
                }
                RangeChange::Split => {
                    self.change_text(note, first, start, left_len, "", changes)?;
                    self.change_text(note, last, 0, end, "", changes)?;
                    (last, 0, self.doc.text(&tail)?)
                }
            };

            let entry = self.entry(note)?;
            // Keep the source CRDTs behind the placement tombstones for peer changes and undo.
            for id in discard {
                self.place(&entry, id, None, changes)?;
            }
            last_text = Some(Rc::from(tail_text));
            outcome
        } else {
            let RangeChange::Replace(inserted) = edit else {
                unreachable!("split uses distinct siblings")
            };
            let to = range_offset(&prefix, end)?;
            let selected = prefix
                .get(from..to)
                .ok_or_else(|| Error::invalid("text selection is reversed"))?;
            if selected != inserted {
                self.change_text(note, first, start, end - start, inserted, changes)?;
            }
            (
                first,
                start + inserted.chars().count(),
                self.doc.text(&target)?,
            )
        };

        let byte = text
            .char_indices()
            .map(|(byte, _)| byte)
            .chain([text.len()])
            .nth(caret)
            .expect("caret within replacement");
        let buffer = TextBuffer::new(&text);
        let caret = if buffer.is_boundary(byte) {
            caret
        } else {
            // A replacement may join a combining mark or CRLF across the former boundary.
            let boundary = buffer.next_boundary(byte).expect("text end is a boundary");
            text[..boundary].chars().count()
        };
        let range = (!changes.is_empty()).then(|| BlockRangeHistory {
            before: RangeSnapshot {
                selection: BlockTextRange {
                    first: first.into(),
                    start,
                    last: last.into(),
                    end,
                },
                first: Rc::from(prefix),
                last: last_text,
                following: following.into_iter().map(str::to_owned).collect(),
            },
            after: RangeSnapshot {
                selection: BlockTextRange {
                    first: caret_block.into(),
                    start: caret,
                    last: caret_block.into(),
                    end: caret,
                },
                first: Rc::from(text),
                last: None,
                following: Vec::new(),
            },
        });
        Ok((
            BlockResult {
                selection: Some(BlockSelection::Text {
                    block: caret_block.to_owned(),
                    start: caret,
                    end: caret,
                }),
            },
            range,
        ))
    }

    fn copy_suffix_marks(
        &mut self,
        target: &automerge::ObjId,
        tail: &automerge::ObjId,
        suffix: std::ops::Range<usize>,
        caret: usize,
    ) -> Result<()> {
        // The text history captures these marks with the inserted suffix on undo.
        let new_end = caret + suffix.len();
        for mark in self.doc.marks(target)? {
            let from = mark.start.max(caret);
            let to = mark.end.min(new_end);
            if from < to {
                self.doc
                    .unmark(target, mark.name(), from, to, ExpandMark::None)?;
            }
        }
        for mark in self
            .doc
            .marks(tail)?
            .iter()
            .filter_map(|mark| clipped(mark, suffix.start, suffix.end, caret))
        {
            self.doc.mark(target, mark, ExpandMark::None)?;
        }
        Ok(())
    }
}

impl Tree {
    fn text_range_tail<'a>(&'a self, first: &str, last: &str) -> Result<Vec<&'a str>> {
        let first_node = self.live(first)?;
        let first_raw = &first_node.body.raw;
        if !is_prose(first_raw) {
            return Err(Error::invalid(
                "text range must start in a paragraph or heading",
            ));
        }
        let parent = first_node
            .placement
            .as_ref()
            .and_then(|location| location.parent.as_deref());
        let siblings = self.siblings(parent)?;
        let start = siblings
            .iter()
            .position(|(_, id)| *id == Some(first))
            .expect("live sibling");
        let end = siblings
            .iter()
            .skip(start + 1)
            .position(|(_, id)| *id == Some(last))
            .map(|offset| start + offset + 1)
            .ok_or_else(|| Error::invalid("text range must end in a later sibling"))?;
        siblings[start + 1..=end]
            .iter()
            .map(|(_, id)| {
                let id = id.ok_or_else(|| Error::invalid("text range crosses opaque content"))?;
                let raw = &self.live(id)?.body.raw;
                if !is_prose(raw) {
                    return Err(Error::invalid(
                        "text range crosses non-text block structure",
                    ));
                }
                Ok(id)
            })
            .collect()
    }
}

fn is_prose(raw: &Value) -> bool {
    matches!(raw["type"].as_str(), Some("paragraph" | "heading")) && notes::rich_text(raw).is_some()
}

fn can_remove(raw: &Value) -> bool {
    raw.as_object().is_some_and(|fields| {
        fields
            .keys()
            .all(|key| matches!(key.as_str(), "type" | "attrs" | "content"))
    }) && raw.get("attrs").is_none_or(|attrs| {
        attrs.is_null()
            || attrs.as_object().is_some_and(|attrs| {
                attrs.iter().all(|(key, value)| match key.as_str() {
                    "arxId" => value.as_str().is_some_and(|id| !id.is_empty()),
                    "level" if raw["type"] == "heading" => {
                        value.as_u64().is_some_and(|level| (1..=6).contains(&level))
                    }
                    _ => false,
                })
            })
    })
}

fn range_offset(text: &str, scalar: usize) -> Result<usize> {
    text.char_indices()
        .map(|(byte, _)| byte)
        .chain([text.len()])
        .nth(scalar)
        .filter(|&byte| TextBuffer::new(text).is_boundary(byte))
        .ok_or_else(|| Error::invalid("selection splits a grapheme or exceeds block text"))
}
