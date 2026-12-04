use crate::{
    Error, Replica, Result,
    block_ops::{BlockChange, BlockRangeHistory, BlockTextRange},
    text::TextAddress,
};
use automerge::marks::{ExpandMark, Mark};
use automerge::{ChangeHash, Cursor, CursorPosition, ObjId, ReadDoc, transaction::Transactable};
use std::collections::VecDeque;
use std::ops::Range;

const UNDO_DEPTH: usize = 100;

#[derive(Clone)]
pub(crate) enum Edit {
    Text(TextEdit),
    Transfer(crate::block_ops::BlockTransfer),
    Blocks {
        note: String,
        changes: Vec<BlockChange>,
        range: Option<BlockRangeHistory>,
    },
    Cell(CellEdit),
    Row {
        book: String,
        row: String,
    },
}

#[derive(Clone)]
pub(crate) struct CellEdit {
    owner: String,
    book: String,
    row: String,
    column: String,
    before: Option<(String, ObjId)>,
    own: Option<ObjId>,
    revision: ChangeHash,
}

#[derive(Clone)]
pub(crate) struct TextEdit {
    address: TextAddress,
    added: Vec<Cursor>,
    removed: Vec<Removal>,
}

#[derive(Clone)]
struct Removal {
    anchor: Cursor,
    text: Vec<(Cursor, char)>,
    marks: Vec<Mark>,
}

pub(super) enum Deletion<'a> {
    Count(usize),
    Source(&'a str),
}

impl Replica {
    pub fn can_undo_local(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Compensates a local edit. A peer can supersede an edit, in which case there is nothing to undo.
    pub fn undo_local(&mut self) -> Result<bool> {
        self.apply_history(None, false).map(|(changed, _)| changed)
    }

    pub fn can_undo_local_for(&self, object_id: &str) -> bool {
        self.undo.iter().any(|edit| edit.owner() == object_id)
    }

    /// Compensates the newest local edit made through this object.
    pub fn undo_local_for(&mut self, object_id: &str) -> Result<bool> {
        self.undo_local_for_with_range(object_id)
            .map(|(changed, _)| changed)
    }

    pub fn can_redo_local_for(&self, object_id: &str) -> bool {
        self.redo.iter().any(|edit| edit.owner() == object_id)
    }

    pub fn redo_local_for(&mut self, object_id: &str) -> Result<bool> {
        self.redo_local_for_with_range(object_id)
            .map(|(changed, _)| changed)
    }

    /// Compensates the newest local edit and returns its restored range when it is still valid.
    pub fn undo_local_for_with_range(
        &mut self,
        object_id: &str,
    ) -> Result<(bool, Option<BlockTextRange>)> {
        self.apply_history(Some(object_id), false)
    }

    /// Reapplies the newest undone edit and returns its caret when it is still valid.
    pub fn redo_local_for_with_range(
        &mut self,
        object_id: &str,
    ) -> Result<(bool, Option<BlockTextRange>)> {
        self.apply_history(Some(object_id), true)
    }

    fn edit_history(&mut self, redo: bool) -> &mut VecDeque<Edit> {
        if redo { &mut self.redo } else { &mut self.undo }
    }

    fn apply_history(
        &mut self,
        object_id: Option<&str>,
        redo: bool,
    ) -> Result<(bool, Option<BlockTextRange>)> {
        let history = self.edit_history(redo);
        let Some(index) = history
            .iter()
            .rposition(|edit| object_id.is_none_or(|id| edit.owner() == id))
        else {
            return Ok((false, None));
        };
        let edit = history.remove(index).expect("selected history entry");
        match self.reverse_edit(&edit, redo) {
            Ok((changed, inverse)) => {
                if changed {
                    self.commit(if redo {
                        "redo local edit"
                    } else {
                        "undo local edit"
                    });
                }
                if let Some(inverse) = inverse {
                    push_history(self.edit_history(!redo), inverse);
                }
                let selection = match edit {
                    Edit::Blocks {
                        note,
                        range: Some(range),
                        ..
                    } if changed => range.restored(self, &note),
                    _ => None,
                };
                Ok((changed, selection))
            }
            Err(error) => {
                self.doc.rollback();
                self.edit_history(redo).insert(index, edit);
                Err(error)
            }
        }
    }

    fn reverse_edit(&mut self, edit: &Edit, redo: bool) -> Result<(bool, Option<Edit>)> {
        let changed = match edit {
            Edit::Transfer(edit) => {
                let inverse = self.reverse_transfer(edit)?;
                return Ok((true, Some(Edit::Transfer(inverse))));
            }
            Edit::Text(edit) => {
                let inverse = self.reverse_managed_text(edit)?.map(Edit::Text);
                return Ok((inverse.is_some(), inverse));
            }
            Edit::Blocks {
                note,
                changes,
                range,
            } => {
                let changes = self.reverse_blocks(note, changes.clone())?;
                let inverse = (!changes.is_empty()).then(|| Edit::Blocks {
                    note: note.clone(),
                    changes,
                    range: range.as_ref().map(BlockRangeHistory::reversed),
                });
                return Ok((inverse.is_some(), inverse));
            }
            Edit::Cell(cell) => return self.reverse_cell(cell, redo),
            Edit::Row { book, row } => {
                let position = self
                    .rows(book)?
                    .iter()
                    .position(|candidate| candidate.id == *row && candidate.cells.is_empty());
                if let Some(position) = position {
                    self.doc.delete(self.row_list(book)?, position)?;
                }
                position.is_some()
            }
        };
        Ok((changed, None))
    }

    pub(crate) fn remember(&mut self, edit: Edit) {
        self.redo.retain(|pending| pending.owner() != edit.owner());
        push_history(&mut self.undo, edit);
    }

    pub(super) fn splice_paragraph(
        &mut self,
        note: &str,
        block: &str,
        index: usize,
        delete: usize,
        insert: &str,
    ) -> Result<()> {
        self.splice_managed_text(
            TextAddress {
                object: note.into(),
                block: Some(block.into()),
            },
            self.paragraph_id(note, block)?,
            index,
            Deletion::Count(delete),
            insert,
            "edit paragraph",
        )
    }

    pub(super) fn splice_managed_text(
        &mut self,
        address: TextAddress,
        target: ObjId,
        index: usize,
        delete: Deletion<'_>,
        insert: &str,
        message: &str,
    ) -> Result<()> {
        match self.capture_managed_text(address, target, index, delete, insert) {
            Ok(Some(edit)) => {
                self.commit(message);
                self.remember(edit);
            }
            Ok(None) => {}
            Err(error) => {
                self.doc.rollback();
                return Err(error);
            }
        }
        Ok(())
    }

    pub(crate) fn capture_text_edit(
        &mut self,
        note: &str,
        block: &str,
        index: usize,
        delete: usize,
        insert: &str,
    ) -> Result<Option<Edit>> {
        let target = self
            .find_editable_text(note, block)?
            .ok_or_else(|| Error::invalid("editable block text not found"))?;
        self.capture_managed_text(
            TextAddress {
                object: note.into(),
                block: Some(block.into()),
            },
            target,
            index,
            Deletion::Count(delete),
            insert,
        )
    }

    pub(crate) fn reverse_text_edit(&mut self, edit: Edit) -> Result<Option<Edit>> {
        let Edit::Text(edit) = edit else {
            return Err(Error::invalid("expected a text edit"));
        };
        Ok(self.reverse_managed_text(&edit)?.map(Edit::Text))
    }

    fn capture_managed_text(
        &mut self,
        address: TextAddress,
        target: ObjId,
        index: usize,
        deletion: Deletion<'_>,
        insert: &str,
    ) -> Result<Option<Edit>> {
        let delete = match deletion {
            Deletion::Count(count) => count,
            Deletion::Source(text) => text.chars().count(),
        };
        let len = self.doc.length(&target);
        if index > len || delete > len - index {
            return Err(Error::invalid("text splice is outside source"));
        }
        if delete == 0 && insert.is_empty() {
            return Ok(None);
        }
        let mut removed = Vec::new();
        if delete != 0 {
            let chars: Vec<_> = match deletion {
                Deletion::Source(text) => text.chars().collect(),
                Deletion::Count(_) => self
                    .doc
                    .text(&target)?
                    .chars()
                    .skip(index)
                    .take(delete)
                    .collect(),
            };
            removed.push(self.text_removal(
                &target,
                index..index + delete,
                &chars,
                len,
                &self.doc.marks(&target)?,
            )?);
        }
        self.doc
            .splice_text(&target, index, delete as isize, insert)?;
        let added = (index..index + insert.chars().count())
            .map(|pos| self.doc.get_cursor(&target, pos, None).map_err(Error::from))
            .collect::<Result<_>>()?;
        Ok(Some(Edit::Text(TextEdit {
            address,
            added,
            removed,
        })))
    }

    fn text_removal(
        &self,
        target: &ObjId,
        range: Range<usize>,
        chars: &[char],
        length: usize,
        marks: &[Mark],
    ) -> Result<Removal> {
        if range.len() != chars.len() {
            return Err(Error::invalid("invalid text removal range"));
        }
        let anchor = if range.end == length {
            self.doc.get_cursor(target, CursorPosition::End, None)?
        } else {
            self.doc.get_cursor(target, range.end, None)?
        };
        let start = range.start;
        let marks = overlapping_marks(marks, &range)
            .map(|mark| {
                Mark::new(
                    mark.name().into(),
                    mark.value().clone(),
                    mark.start.max(start) - start,
                    mark.end.min(range.end) - start,
                )
            })
            .collect();
        let text = range
            .zip(chars)
            .map(|(pos, &ch)| Ok((self.doc.get_cursor(target, pos, None)?, ch)))
            .collect::<Result<_>>()?;
        Ok(Removal {
            anchor,
            text,
            marks,
        })
    }

    pub(super) fn edit_cell_with_undo(
        &mut self,
        owner: &str,
        book: &str,
        row: &str,
        column: &str,
        value: &str,
    ) -> Result<()> {
        let register = self.cell_register(book, row, column)?;
        let before = self
            .doc
            .get(&register.fields, &register.key)?
            .and_then(|(value, id)| value.as_str().map(|text| (text.to_owned(), id)));
        self.write_cell(book, row, column, value)?;
        if let Some(revision) = self.commit("edit cell") {
            let own = self
                .doc
                .get(&register.fields, &register.key)?
                .map(|(_, id)| id);
            self.remember(Edit::Cell(CellEdit {
                owner: owner.into(),
                book: book.into(),
                row: row.into(),
                column: column.into(),
                before,
                own,
                revision,
            }));
        }
        Ok(())
    }

    fn reverse_managed_text(&mut self, edit: &TextEdit) -> Result<Option<TextEdit>> {
        let Some(target) = self.find_managed_text(&edit.address)? else {
            return Ok(None);
        };
        let mut positions = Vec::new();
        let len = self.doc.length(&target);
        for cursor in &edit.added {
            let at = self.doc.get_cursor_position(&target, cursor, None)?;
            // A tombstone can resolve at a peer insertion. Check its current ID before deleting.
            if at < len && self.doc.get_cursor(&target, at, None)? == *cursor {
                positions.push(at);
            }
        }
        if positions.is_empty() && edit.removed.is_empty() {
            return Ok(None);
        }
        positions.sort_unstable();
        let mut ranges: Vec<Range<usize>> = Vec::new();
        for pos in positions {
            match ranges.last_mut() {
                Some(range) if range.end == pos => range.end += 1,
                _ => ranges.push(pos..pos + 1),
            }
        }

        // Record each run separately so redo can restore it around concurrent insertions.
        let mut removed = Vec::new();
        if !ranges.is_empty() {
            let before: Vec<_> = self.doc.text(&target)?.chars().collect();
            let marks = self.doc.marks(&target)?;
            for range in ranges.into_iter().rev() {
                removed.push(self.text_removal(
                    &target,
                    range.clone(),
                    &before[range.clone()],
                    before.len(),
                    &marks,
                )?);
                self.doc
                    .splice_text(&target, range.start, range.len() as isize, "")?;
            }
        }
        removed.reverse();

        let mut replacements = Vec::new();
        let mut added = Vec::new();
        for removal in &edit.removed {
            let at = self
                .doc
                .get_cursor_position(&target, &removal.anchor, None)?;
            let restore: String = removal
                .text
                .iter()
                .map(|(_, character)| character)
                .collect();
            self.doc.splice_text(&target, at, 0, &restore)?;
            let restore_range = at..at + removal.text.len();
            for mark in overlapping_marks(&self.doc.marks(&target)?, &restore_range) {
                self.doc.unmark(
                    &target,
                    mark.name(),
                    mark.start.max(at),
                    mark.end.min(restore_range.end),
                    ExpandMark::None,
                )?;
            }
            for mark in &removal.marks {
                let restored = Mark::new(
                    mark.name().into(),
                    mark.value().clone(),
                    at + mark.start,
                    at + mark.end,
                );
                self.doc.mark(&target, restored, ExpandMark::None)?;
            }
            for (offset, (lost, _)) in removal.text.iter().enumerate() {
                let cursor = self.doc.get_cursor(&target, at + offset, None)?;
                replacements.push((lost, cursor.clone()));
                added.push(cursor);
            }
        }
        if !replacements.is_empty() {
            for entry in self.undo.iter_mut().chain(&mut self.redo) {
                entry.remap_text(&edit.address, &replacements);
            }
        }
        Ok(Some(TextEdit {
            address: edit.address.clone(),
            added,
            removed,
        }))
    }

    fn reverse_cell(&mut self, cell: &CellEdit, redo: bool) -> Result<(bool, Option<Edit>)> {
        let Ok(register) = self.cell_register(&cell.book, &cell.row, &cell.column) else {
            return Ok((false, None));
        };
        let candidates = self.doc.get_all(&register.fields, &register.key)?;
        if let Some(own) = &cell.own {
            if !candidates.iter().any(|(_, id)| id == own) {
                return Ok((false, None));
            }
            if candidates.len() > 1 {
                // Undo only the local candidate on its own branch. Replaying into the merged
                // register would overwrite the concurrent peer, who now owns its value.
                let mut local = self.fork_at(&[cell.revision])?;
                local.doc.delete(&register.fields, &register.key)?;
                local.commit("undo conflicting local cell edit");
                self.merge(&mut local)?;
                return Ok((true, None));
            }
        } else if !candidates.is_empty() {
            return Ok((false, None));
        }
        let before = candidates
            .first()
            .and_then(|(value, id)| value.as_str().map(|text| (text.to_owned(), id.clone())));
        self.write_register(
            &register,
            cell.before.as_ref().map(|(value, _)| value.as_str()),
        )?;
        let Some(revision) = self.commit(if redo {
            "redo local cell edit"
        } else {
            "undo local cell edit"
        }) else {
            return Ok((false, None));
        };
        let own = self
            .doc
            .get(&register.fields, &register.key)?
            .map(|(_, id)| id);
        // Compensation re-creates the register. The next edit on the same history stack
        // must recognize that new operation ID when the user undoes or redoes again.
        if let Some(next) = self
            .edit_history(redo)
            .iter_mut()
            .rev()
            .find_map(|entry| match entry {
                Edit::Cell(next)
                    if next.book == cell.book
                        && next.row == cell.row
                        && next.column == cell.column =>
                {
                    Some(next)
                }
                _ => None,
            })
            .filter(|next| next.own.as_ref() == cell.before.as_ref().map(|(_, id)| id))
        {
            next.own.clone_from(&own);
            next.revision = revision;
        }
        Ok((
            true,
            Some(Edit::Cell(CellEdit {
                before,
                own,
                revision,
                ..cell.clone()
            })),
        ))
    }
}

impl Edit {
    fn owner(&self) -> &str {
        match self {
            Self::Text(edit) => &edit.address.object,
            Self::Transfer(edit) => &edit.owner,
            Self::Blocks { note, .. } => note,
            Self::Cell(cell) => &cell.owner,
            Self::Row { book, .. } => book,
        }
    }

    pub(crate) fn remap_text(&mut self, address: &TextAddress, replacements: &[(&Cursor, Cursor)]) {
        let edit = match self {
            Self::Text(edit) if &edit.address == address => edit,
            Self::Blocks { note, changes, .. } if note == &address.object => {
                for change in changes {
                    change.remap_text(address, replacements);
                }
                return;
            }
            _ => return,
        };
        for cursor in edit
            .added
            .iter_mut()
            .chain(edit.removed.iter_mut().map(|removal| &mut removal.anchor))
        {
            if let Some((_, replacement)) = replacements.iter().find(|(lost, _)| *lost == cursor) {
                *cursor = replacement.clone();
            }
        }
    }
}

fn push_history(history: &mut VecDeque<Edit>, edit: Edit) {
    history.push_back(edit);
    if history.len() > UNDO_DEPTH {
        history.pop_front();
    }
}

fn overlapping_marks<'a>(
    marks: &'a [Mark],
    range: &Range<usize>,
) -> impl Iterator<Item = &'a Mark> {
    let (start, end) = (range.start, range.end);
    marks
        .iter()
        .filter(move |mark| mark.start < end && mark.end > start)
}
