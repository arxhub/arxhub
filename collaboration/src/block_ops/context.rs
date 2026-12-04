use super::*;
#[path = "table_cells.rs"]
mod cells;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StructuralAction {
    Enter,
    Indent,
    Outdent,
    After,
    ToggleTask,
}

fn caret(block: impl Into<String>, at: usize) -> Option<BlockSelection> {
    Some(BlockSelection::Text {
        block: block.into(),
        start: at,
        end: at,
    })
}

fn paragraph() -> Value {
    json!({"type": "paragraph"})
}

fn is_list(kind: &str) -> bool {
    matches!(kind, "bullet_list" | "ordered_list" | "task_list")
}

fn is_item(kind: &str) -> bool {
    matches!(kind, "list_item" | "task_item")
}

fn is_cell(kind: &str) -> bool {
    matches!(kind, "table_cell" | "table_header")
}

struct ListContext<'a> {
    item: &'a str,
    list: &'a str,
    index: usize,
    siblings: Vec<&'a str>,
}

impl Tree {
    fn parent(&self, id: &str) -> Result<Option<&str>> {
        Ok(self
            .live(id)?
            .placement
            .as_ref()
            .and_then(|p| p.parent.as_deref()))
    }

    pub(super) fn kind(&self, id: &str) -> Result<&str> {
        self.live(id)?.body.raw["type"]
            .as_str()
            .ok_or_else(|| Error::invalid("block type missing"))
    }

    fn children(&self, id: &str) -> Result<Option<Vec<&str>>> {
        Ok(self
            .siblings(Some(id))?
            .into_iter()
            .map(|(_, id)| id)
            .collect())
    }

    fn list_context(&self, block: &str) -> Result<Option<ListContext<'_>>> {
        let Some(item) = self.parent(block)? else {
            return Ok(None);
        };
        if !is_item(self.kind(item)?) {
            return Ok(None);
        }
        let Some(list) = self.parent(item)? else {
            return Ok(None);
        };
        if !is_list(self.kind(list)?) {
            return Ok(None);
        }
        let Some(siblings) = self.children(list)? else {
            return Ok(None);
        };
        let Some(index) = siblings.iter().position(|id| *id == item) else {
            return Ok(None);
        };
        if siblings
            .iter()
            .any(|id| self.kind(id).is_ok_and(|kind| !is_item(kind)))
        {
            return Ok(None);
        }
        Ok(Some(ListContext {
            item,
            list,
            index,
            siblings,
        }))
    }

    fn table_context(&self, block: &str) -> Result<Option<(&str, &str)>> {
        let Some(cell) = self.parent(block)? else {
            return Ok(None);
        };
        if !is_cell(self.kind(cell)?) {
            return Ok(None);
        }
        let Some(row) = self.parent(cell)? else {
            return Ok(None);
        };
        if self.kind(row)? != "table_row" {
            return Ok(None);
        }
        let Some(table) = self.parent(row)? else {
            return Ok(None);
        };
        Ok((self.kind(table)? == "table").then_some((table, cell)))
    }

    fn fresh_end(&self, parent: &str) -> Result<Placement> {
        Ok(Placement {
            parent: Some(parent.to_owned()),
            rank: Rank::between(
                self.siblings(Some(parent))?.last().map(|(rank, _)| rank),
                None,
            ),
        })
    }

    fn next_rank(&self, id: &str) -> Result<Option<Rank>> {
        let siblings = self.siblings(self.parent(id)?)?;
        Ok(siblings
            .windows(2)
            .find(|pair| pair[0].1 == Some(id))
            .map(|pair| pair[1].0.clone()))
    }

    fn following_paragraph(&self, id: &str) -> Result<Option<&str>> {
        let siblings = self.siblings(self.parent(id)?)?;
        let next = siblings
            .windows(2)
            .find(|pair| pair[0].1 == Some(id))
            .and_then(|pair| pair[1].1);
        Ok(next.filter(|id| {
            self.live(id).is_ok_and(|node| {
                node.body.raw["type"] == "paragraph" && notes::rich_text(&node.body.raw).is_some()
            })
        }))
    }
}

impl Replica {
    pub(super) fn unwrap_columns(
        &mut self,
        tree: &Tree,
        entry: &ObjId,
        block: &str,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        let invalid = || Error::invalid("expected columns with addressable block children");
        if tree.kind(block)? != "columns" {
            return Err(invalid());
        }
        let mut kept = Vec::new();
        for column in tree.children(block)?.ok_or_else(invalid)? {
            if tree.kind(column)? != "column" {
                return Err(invalid());
            }
            kept.extend(tree.children(column)?.ok_or_else(invalid)?);
        }
        self.replace_with_children(tree, entry, block, kept, changes)
    }

    pub(super) fn resolve_conflict(
        &mut self,
        tree: &Tree,
        entry: &ObjId,
        block: &str,
        choice: super::ConflictChoice,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        use super::ConflictChoice;
        let invalid = || Error::invalid("expected a conflict with local and remote alternatives");
        if tree.kind(block)? != "conflict" {
            return Err(invalid());
        }
        let sides = tree.children(block)?.ok_or_else(invalid)?;
        let mut kept = Vec::new();
        if sides.len() != 2 {
            return Err(invalid());
        }
        for (name, keep) in [
            ("local", choice != ConflictChoice::Remote),
            ("remote", choice != ConflictChoice::Local),
        ] {
            let side = sides
                .iter()
                .copied()
                .find(|id| {
                    tree.live(id).is_ok_and(|n| {
                        n.body.raw["type"] == "conflict_side" && n.body.raw["attrs"]["side"] == name
                    })
                })
                .ok_or_else(invalid)?;
            let children = tree.children(side)?.ok_or_else(invalid)?;
            if keep {
                kept.extend(children);
            }
        }
        self.replace_with_children(tree, entry, block, kept, changes)
    }

    fn replace_with_children(
        &mut self,
        tree: &Tree,
        entry: &ObjId,
        block: &str,
        kept: Vec<&str>,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        let mut placement = tree.live(block)?.placement.clone().expect("live block");
        let next = tree.next_rank(block)?;
        if kept.is_empty() && tree.siblings(placement.parent.as_deref())?.len() == 1 {
            self.add_subtree(entry, paragraph(), placement.clone(), changes)?;
        }
        for child in kept {
            self.place(entry, child, Some(&placement), changes)?;
            placement.rank = Rank::between(Some(&placement.rank), next.as_ref());
        }
        self.place(entry, block, None, changes)
    }

    pub(super) fn edit_table(
        &mut self,
        tree: &Tree,
        entry: &ObjId,
        table: &str,
        edit: super::TableEdit,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        use super::TableEdit::*;
        let invalid = || Error::invalid("expected a rectangular note table");
        if tree.kind(table)? != "table" {
            return Err(invalid());
        }
        let rows = tree
            .children(table)?
            .filter(|r| !r.is_empty())
            .ok_or_else(invalid)?;
        let mut grid = Vec::new();
        for row in &rows {
            let cells = tree
                .children(row)?
                .filter(|c| !c.is_empty())
                .ok_or_else(invalid)?;
            if tree.kind(row)? != "table_row"
                || grid
                    .first()
                    .is_some_and(|first: &Vec<&str>| first.len() != cells.len())
            {
                return Err(invalid());
            }
            for cell in &cells {
                let body = &tree.live(cell)?.body.raw;
                if !is_cell(tree.kind(cell)?)
                    || ["rowspan", "colspan"]
                        .iter()
                        .any(|key| body["attrs"][key].as_u64().unwrap_or(1) != 1)
                {
                    return Err(invalid());
                }
            }
            grid.push(cells);
        }
        let cell = |kind| json!({"type":kind,"content":[{"type":"paragraph"}]});
        match edit {
            AppendRow => {
                self.append_table_row(tree, entry, table, grid[0].len(), changes)?;
            }
            AppendColumn => {
                for (row, cells) in rows.iter().zip(&grid) {
                    self.add_subtree(
                        entry,
                        cell(tree.kind(cells[cells.len() - 1])?),
                        tree.fresh_end(row)?,
                        changes,
                    )?;
                }
            }
            ToggleHeader => {
                let kind = if grid[0]
                    .iter()
                    .all(|id| tree.kind(id).ok() == Some("table_header"))
                {
                    "table_cell"
                } else {
                    "table_header"
                };
                for id in &grid[0] {
                    let mut body = tree.live(id)?.body.clone();
                    body.raw["type"] = json!(kind);
                    self.block_write(
                        entry,
                        format!("{}{id}", super::BODY),
                        serde_json::to_string(&body)?,
                        changes,
                    )?;
                }
            }
            RemoveLastRow if rows.len() > 1 => {
                self.place(entry, rows[rows.len() - 1], None, changes)?;
            }
            RemoveLastColumn if grid[0].len() > 1 => {
                for cells in &grid {
                    self.place(entry, cells[cells.len() - 1], None, changes)?;
                }
            }
            _ => return Err(Error::invalid("table must retain one row and column")),
        }
        Ok(())
    }

    pub(super) fn context_key(
        &mut self,
        note: &str,
        tree: &Tree,
        entry: &ObjId,
        selection: &BlockSelection,
        action: StructuralAction,
        changes: &mut Vec<BlockChange>,
    ) -> Result<Option<BlockSelection>> {
        let (block, start, end) = text_selection(selection)?;
        let list = tree.list_context(block)?;
        if action == StructuralAction::ToggleTask {
            let Some(list) = list else { return Ok(None) };
            if tree.kind(list.item)? != "task_item" {
                return Ok(None);
            }
            let mut body = tree.live(list.item)?.body.clone();
            notes::set_id(&mut body.raw, list.item)?;
            body.raw["attrs"]["checked"] =
                json!(!body.raw["attrs"]["checked"].as_bool().unwrap_or(false));
            self.block_write(
                entry,
                format!("{BODY}{}", list.item),
                serde_json::to_string(&body)?,
                changes,
            )?;
            return Ok(Some(selection.clone()));
        }
        let text = self.require_rich_text(note, block)?;
        check_range(&self.doc, &text, start, end)?;
        let kind = tree.kind(block)?;
        let cell = tree.table_context(block)?;
        if let StructuralAction::After = action {
            let after = if matches!(kind, "code_block" | "math_block" | "heading") {
                Some(block)
            } else if let Some((table, _)) = cell {
                Some(table)
            } else if let Some(list) = &list {
                let mut last = list.list;
                while let Some(owner) = tree.parent(last)? {
                    if !is_item(tree.kind(owner)?) {
                        break;
                    }
                    let Some(outer) = tree.parent(owner)? else {
                        break;
                    };
                    if !is_list(tree.kind(outer)?) {
                        break;
                    }
                    last = outer;
                }
                Some(last)
            } else {
                None
            };
            return after.map_or(Ok(None), |id| {
                if let Some(next) = tree.following_paragraph(id)? {
                    return Ok(caret(next, 0));
                }
                let placement = tree.destination(&BlockDestination::After(id.into()))?;
                Ok(caret(
                    self.add_subtree(entry, paragraph(), placement, changes)?,
                    0,
                ))
            });
        }
        if matches!(kind, "code_block" | "math_block") {
            return self.code_key(note, block, &text, start..end, action, changes);
        }
        if let Some((table, cell)) = cell {
            return match action {
                StructuralAction::Enter if kind == "paragraph" => {
                    let result = self.apply_block_command(
                        note,
                        BlockCommand::Split {
                            selection: selection.clone(),
                        },
                        changes,
                    )?;
                    Ok(result.selection)
                }
                StructuralAction::Indent | StructuralAction::Outdent => {
                    self.table_tab(note, tree, table, cell, selection, action, changes)
                }
                _ => Ok(None),
            };
        }
        if let Some(list) = list {
            return match action {
                StructuralAction::Enter if kind == "paragraph" => {
                    self.list_enter(note, tree, list, block, start..end, changes)
                }
                StructuralAction::Indent => {
                    self.sink_item(tree, entry, &list, changes)?;
                    Ok(Some(selection.clone()))
                }
                StructuralAction::Outdent => {
                    self.lift_item(tree, entry, &list, changes)?;
                    Ok(Some(selection.clone()))
                }
                _ => Ok(None),
            };
        }
        if matches!(kind, "paragraph" | "heading") {
            match action {
                StructuralAction::Indent => {
                    self.change_text(note, block, start, end - start, "\t", changes)?;
                    return Ok(caret(block, start + 1));
                }
                StructuralAction::Outdent => return Ok(Some(selection.clone())),
                _ => {}
            }
        }
        if action != StructuralAction::Enter || !matches!(kind, "heading" | "paragraph") {
            return Ok(None);
        }
        if kind == "heading" && start == end && end == self.doc.length(&text) {
            let placement = tree.destination(&BlockDestination::After(block.into()))?;
            return Ok(caret(
                self.add_subtree(entry, paragraph(), placement, changes)?,
                0,
            ));
        }
        let result = self.apply_block_command(
            note,
            BlockCommand::Split {
                selection: selection.clone(),
            },
            changes,
        )?;
        Ok(result.selection)
    }

    fn list_enter(
        &mut self,
        note: &str,
        tree: &Tree,
        list: ListContext<'_>,
        block: &str,
        range: Range<usize>,
        changes: &mut Vec<BlockChange>,
    ) -> Result<Option<BlockSelection>> {
        let entry = &self.entry(note)?;
        let Some(item_children) = tree.children(list.item)? else {
            return Ok(None);
        };
        let Some(index) = item_children.iter().position(|id| *id == block) else {
            return Ok(None);
        };
        let source = self.require_rich_text(note, block)?;
        let length = self.doc.length(&source);
        if length == 0 && item_children.len() == 1 {
            self.lift_item(tree, entry, &list, changes)?;
            return Ok(caret(block, 0));
        }
        let text = self.doc.text(&source)?;
        let marks = self.doc.marks(&source)?;
        let mut next_paragraph = tree.live(block)?.body.raw.clone();
        let right = text.chars().skip(range.end).collect::<String>();
        let clipped_marks = marks
            .iter()
            .filter_map(|m| clipped(m, range.end, length, 0))
            .collect::<Vec<_>>();
        notes::with_marks(&mut next_paragraph, &right, &clipped_marks)?;
        let mut next_item = tree.live(list.item)?.body.raw.clone();
        next_item["content"] = json!([next_paragraph]);
        if next_item["type"] == "task_item" {
            next_item["attrs"]["checked"] = json!(false);
        }
        let placement = tree.destination(&BlockDestination::After(list.item.to_owned()))?;
        let new_item = self.add_subtree(entry, next_item, placement, changes)?;
        let new_tree = self.block_tree(note, &self.template(note)?)?;
        let Some(next) = new_tree
            .children(&new_item)?
            .and_then(|ids| ids.first().map(|id| id.to_string()))
        else {
            return Err(Error::invalid("new list paragraph is missing"));
        };
        let mut place = new_tree.fresh_end(&new_item)?;
        for child in &item_children[index + 1..] {
            self.place(entry, child, Some(&place), changes)?;
            place.rank = Rank::between(Some(&place.rank), None);
        }
        self.change_text(note, block, range.start, length - range.start, "", changes)?;
        Ok(caret(next, 0))
    }

    fn code_key(
        &mut self,
        note: &str,
        block: &str,
        object: &ObjId,
        selected: Range<usize>,
        action: StructuralAction,
        changes: &mut Vec<BlockChange>,
    ) -> Result<Option<BlockSelection>> {
        let indent = match action {
            StructuralAction::Indent => true,
            StructuralAction::Outdent => false,
            _ => return Ok(None),
        };
        let text = self.doc.text(object)?;
        let (edits, range) = crate::indent_lines(&text, selected, !indent)?;
        for edit in edits.into_iter().rev() {
            self.change_text(
                note,
                block,
                edit.start,
                edit.len(),
                if indent { "\t" } else { "" },
                changes,
            )?;
        }
        Ok(Some(BlockSelection::Text {
            block: block.to_owned(),
            start: range.start,
            end: range.end,
        }))
    }

    /// Reparent adjacent selected items together in a single undo step.
    pub fn indent_list_items(
        &mut self,
        note: &str,
        ids: &[String],
        outdent: bool,
    ) -> Result<Vec<String>> {
        self.edit_blocks(note, |r, changes| {
            let tree = r.block_tree(note, &r.template(note)?)?;
            let mut items = Vec::new();
            for id in ids {
                let item = if is_item(tree.kind(id)?) {
                    id
                } else if let Some(ctx) = tree.list_context(id)? {
                    ctx.item
                } else {
                    return Ok((ids.to_vec(), None));
                };
                if items.last().copied() != Some(item) {
                    items.push(item);
                }
            }
            let Some(&first) = items.first() else {
                return Ok((Vec::new(), None));
            };
            let Some(list) = tree.parent(first)? else {
                return Ok((ids.to_vec(), None));
            };
            let siblings = tree.children(list)?.unwrap_or_default();
            if !siblings.windows(items.len()).any(|part| part == items)
                || (!outdent && siblings.first() == Some(&first))
            {
                return Ok((ids.to_vec(), None));
            }
            let mut children = Vec::new();
            for item in &items {
                let Some(child) = tree.children(item)?.and_then(|v| v.first().copied()) else {
                    return Ok((ids.to_vec(), None));
                };
                children.push(child.to_owned());
            }
            if outdent {
                children.reverse();
            }
            let entry = r.entry(note)?;
            for child in children {
                let current = r.block_tree(note, &r.template(note)?)?;
                let list = current
                    .list_context(&child)?
                    .ok_or_else(|| Error::invalid("list item changed"))?;
                if outdent {
                    r.lift_item(&current, &entry, &list, changes)?;
                } else {
                    r.sink_item(&current, &entry, &list, changes)?;
                }
            }
            let current = r.block_tree(note, &r.template(note)?)?;
            let mut selected = Vec::new();
            for id in ids {
                if current.live(id).is_ok() {
                    selected.push(id.clone());
                } else {
                    selected.extend(
                        tree.children(id)?
                            .unwrap_or_default()
                            .into_iter()
                            .map(str::to_owned),
                    );
                }
            }
            Ok((selected, None))
        })
    }

    fn sink_item(
        &mut self,
        tree: &Tree,
        entry: &ObjId,
        list: &ListContext<'_>,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        let Some(previous) = list.index.checked_sub(1).map(|i| list.siblings[i]) else {
            return Ok(());
        };
        let Some(children) = tree.children(previous)? else {
            return Ok(());
        };
        let kind = tree.kind(list.list)?;
        let placement = match children
            .last()
            .filter(|id| tree.kind(id).is_ok_and(|ty| ty == kind))
        {
            Some(nested) => tree.fresh_end(nested)?,
            None => {
                let placement = tree.fresh_end(previous)?;
                let nested = self.add_subtree(entry, json!({"type":kind}), placement, changes)?;
                Placement {
                    parent: Some(nested),
                    rank: Rank::original(0),
                }
            }
        };
        self.place(entry, list.item, Some(&placement), changes)
    }

    fn lift_item(
        &mut self,
        tree: &Tree,
        entry: &ObjId,
        list: &ListContext<'_>,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        let trailing = &list.siblings[list.index + 1..];
        if let Some(owner) = tree.parent(list.list)?
            && is_item(tree.kind(owner)?)
            && let Some(outer) = tree.parent(owner)?
            && is_list(tree.kind(outer)?)
        {
            if tree.kind(outer)? != tree.kind(list.list)? {
                return Ok(());
            }
            let placement = tree.destination(&BlockDestination::After(owner.to_owned()))?;
            self.place(entry, list.item, Some(&placement), changes)?;
            if list.index == 0 {
                if trailing.is_empty() {
                    self.place(entry, list.list, None, changes)?;
                } else {
                    let child = tree.fresh_end(list.item)?;
                    self.rebase_order(tree, entry, list.list, 1, changes)?;
                    self.place(entry, list.list, Some(&child), changes)?;
                }
            } else if !trailing.is_empty() {
                let child = tree.fresh_end(list.item)?;
                self.move_suffix(tree, entry, list, trailing, child, changes)?;
            }
            return Ok(());
        }

        // Lifting out of the outermost list discards only the standard item wrapper.
        let raw = &tree.live(list.item)?.body.raw;
        if raw.as_object().is_some_and(|o| {
            o.keys()
                .any(|key| !matches!(key.as_str(), "type" | "attrs" | "content"))
        }) || raw["attrs"].as_object().is_some_and(|o| {
            o.keys()
                .any(|key| !matches!(key.as_str(), "arxId" | "checked"))
        }) {
            return Ok(());
        }
        let Some(children) = tree.children(list.item)? else {
            return Ok(());
        };
        let target = if list.index == 0 {
            BlockDestination::Before(list.list.to_owned())
        } else {
            BlockDestination::After(list.list.to_owned())
        };
        let mut placement = tree.destination(&target)?;
        let right = if list.index == 0 {
            tree.live(list.list)?
                .placement
                .as_ref()
                .map(|p| p.rank.clone())
        } else {
            tree.next_rank(list.list)?
        };
        for child in children {
            self.place(entry, child, Some(&placement), changes)?;
            placement.rank = Rank::between(Some(&placement.rank), right.as_ref());
        }
        self.place(entry, list.item, None, changes)?;
        if list.index == 0 {
            if trailing.is_empty() {
                self.place(entry, list.list, None, changes)?;
            } else {
                self.rebase_order(tree, entry, list.list, 1, changes)?;
            }
        } else if !trailing.is_empty() {
            self.move_suffix(tree, entry, list, trailing, placement, changes)?;
        }
        Ok(())
    }

    fn move_suffix(
        &mut self,
        tree: &Tree,
        entry: &ObjId,
        list: &ListContext<'_>,
        trailing: &[&str],
        placement: Placement,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        let mut raw = tree.live(list.list)?.body.raw.clone();
        raw.as_object_mut().expect("list object").remove("content");
        shift_order(&mut raw, list.index + 1);
        let suffix = self.add_subtree(entry, raw, placement, changes)?;
        for (index, item) in trailing.iter().enumerate() {
            let placement = Placement {
                parent: Some(suffix.clone()),
                rank: Rank::original(index),
            };
            self.place(entry, item, Some(&placement), changes)?;
        }
        Ok(())
    }

    fn rebase_order(
        &mut self,
        tree: &Tree,
        entry: &ObjId,
        list: &str,
        removed: usize,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        if tree.kind(list)? == "ordered_list" {
            let mut body = tree.live(list)?.body.clone();
            shift_order(&mut body.raw, removed);
            self.block_write(
                entry,
                format!("{BODY}{list}"),
                serde_json::to_string(&body)?,
                changes,
            )?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn table_tab(
        &mut self,
        note: &str,
        tree: &Tree,
        table: &str,
        cell: &str,
        selection: &BlockSelection,
        action: StructuralAction,
        changes: &mut Vec<BlockChange>,
    ) -> Result<Option<BlockSelection>> {
        let mut cells = Vec::new();
        for row in tree.children(table)?.unwrap_or_default() {
            for id in tree.children(row)?.unwrap_or_default() {
                let content = tree.children(id)?.unwrap_or_default();
                if let Some(first) = content.first()
                    && content.iter().all(|leaf| {
                        tree.live(leaf).is_ok_and(|node| {
                            node.body.raw["type"] == "paragraph"
                                && notes::rich_text(&node.body.raw).is_some()
                        })
                    })
                {
                    cells.push((id, *first, content[content.len() - 1]));
                }
            }
        }
        let Some(index) = cells.iter().position(|(id, _, _)| *id == cell) else {
            return Ok(None);
        };
        let next = if action == StructuralAction::Outdent {
            index.checked_sub(1).and_then(|i| cells.get(i))
        } else {
            cells.get(index + 1)
        };
        if let Some(&(_, first, last)) = next {
            let text = self.require_rich_text(note, last)?;
            let end = self.doc.length(&text);
            if first != last {
                return Ok(Some(BlockSelection::Range(BlockTextRange {
                    first: first.to_owned(),
                    start: 0,
                    last: last.to_owned(),
                    end,
                })));
            }
            return Ok(Some(BlockSelection::Text {
                block: first.to_owned(),
                start: 0,
                end,
            }));
        }
        if action == StructuralAction::Outdent {
            return Ok(Some(selection.clone()));
        }
        let width = cells::table_width(tree, table)?;
        let row = self.append_table_row(tree, &self.entry(note)?, table, width, changes)?;
        let updated = self.block_tree(note, &self.template(note)?)?;
        let first = updated
            .children(&row)?
            .and_then(|r| r.first().copied())
            .ok_or_else(|| Error::invalid("missing appended cell"))?;
        let leaf = updated
            .children(first)?
            .and_then(|c| c.first().copied())
            .ok_or_else(|| Error::invalid("missing appended paragraph"))?;
        Ok(caret(leaf, 0))
    }

    fn append_table_row(
        &mut self,
        tree: &Tree,
        entry: &ObjId,
        table: &str,
        width: usize,
        changes: &mut Vec<BlockChange>,
    ) -> Result<String> {
        let cells = vec![json!({"type":"table_cell","content":[paragraph()]}); width];
        self.add_subtree(
            entry,
            json!({"type":"table_row","content":cells}),
            tree.fresh_end(table)?,
            changes,
        )
    }
}

fn shift_order(raw: &mut Value, removed: usize) {
    if raw["type"] == "ordered_list" {
        let start = raw["attrs"]["order"].as_u64().unwrap_or(1);
        raw["attrs"]["order"] = json!(start.saturating_add(removed as u64));
    }
}
