use crate::{BlockActionEntry, Result};
use arx_collaboration::{BlockCommand, BlockDestination, NoteBlock, Replica, TableEdit};
use arx_core::{Extensions, runtime::ServicePlugin};
use serde_json::{Value, json};

#[derive(Clone, Copy)]
pub struct BlockAction {
    order: u8,
    label: &'static str,
    action: Action,
}

#[derive(Clone, Copy)]
enum Action {
    Command(fn(&[NoteBlock], &str) -> Option<BlockCommand>),
    Insert(fn() -> Value),
}

#[derive(Clone, Copy)]
enum Operation {
    Move(i32),
    Duplicate,
    Delete,
    ChangeType(&'static str),
    HeadingLevel(u8),
    TableWidth(bool),
}

pub fn plugin() -> ServicePlugin {
    ServicePlugin::new("note-block-actions", |ctx| {
        let actions = [
            (
                "insert-paragraph",
                BlockAction::insert(0, arx_i18n::msgid!("Add paragraph"), || json!({"type":"paragraph"})),
            ),
            (
                "insert-code",
                BlockAction::insert(1, arx_i18n::msgid!("Add code block"), || json!({"type":"code_block"})),
            ),
            (
                "move-up",
                BlockAction::new(2, arx_i18n::msgid!("Move up"), |blocks, id| {
                    Operation::Move(-1).command(blocks, id)
                }),
            ),
            (
                "move-down",
                BlockAction::new(3, arx_i18n::msgid!("Move down"), |blocks, id| {
                    Operation::Move(1).command(blocks, id)
                }),
            ),
            (
                "duplicate",
                BlockAction::new(4, arx_i18n::msgid!("Duplicate block"), |blocks, id| {
                    Operation::Duplicate.command(blocks, id)
                }),
            ),
            (
                "to-paragraph",
                BlockAction::new(
                    5,
                    arx_i18n::msgid!("Convert to paragraph"),
                    |blocks, id| Operation::ChangeType("paragraph").command(blocks, id),
                ),
            ),
            (
                "to-heading",
                BlockAction::new(
                    6,
                    arx_i18n::msgid!("Convert to heading"),
                    |blocks, id| Operation::ChangeType("heading").command(blocks, id),
                ),
            ),
            (
                "to-code",
                BlockAction::new(7, arx_i18n::msgid!("Convert to code"), |blocks, id| {
                    Operation::ChangeType("code_block").command(blocks, id)
                }),
            ),
            ("heading-level-1", BlockAction::new(6, arx_i18n::msgid!("Heading 1"), |blocks, id| Operation::HeadingLevel(1).command(blocks, id))),
            ("heading-level-2", BlockAction::new(6, arx_i18n::msgid!("Heading 2"), |blocks, id| Operation::HeadingLevel(2).command(blocks, id))),
            ("heading-level-3", BlockAction::new(6, arx_i18n::msgid!("Heading 3"), |blocks, id| Operation::HeadingLevel(3).command(blocks, id))),
            (
                "delete",
                BlockAction::new(8, arx_i18n::msgid!("Delete block"), |blocks, id| {
                    Operation::Delete.command(blocks, id)
                }),
            ),
            (
                "insert-heading",
                BlockAction::insert(
                    9,
                    arx_i18n::msgid!("Heading 1"),
                    || json!({"type":"heading","attrs":{"level":1}}),
                ),
            ),
            (
                "insert-heading-2",
                BlockAction::insert(
                    10,
                    arx_i18n::msgid!("Heading 2"),
                    || json!({"type":"heading","attrs":{"level":2}}),
                ),
            ),
            (
                "insert-heading-3",
                BlockAction::insert(
                    11,
                    arx_i18n::msgid!("Heading 3"),
                    || json!({"type":"heading","attrs":{"level":3}}),
                ),
            ),
            (
                "insert-list",
                BlockAction::insert(12, arx_i18n::msgid!("Bulleted list"), || {
                    list("bullet_list", "list_item")
                }),
            ),
            (
                "insert-ordered-list",
                BlockAction::insert(13, arx_i18n::msgid!("Numbered list"), || {
                    list("ordered_list", "list_item")
                }),
            ),
            (
                "insert-tasks",
                BlockAction::insert(14, arx_i18n::msgid!("Task list"), || {
                    list("task_list", "task_item")
                }),
            ),
            (
                "insert-table",
                BlockAction::insert(15, arx_i18n::msgid!("Table"), || {
                    let cell = json!({"type":"table_cell","content":[{"type":"paragraph"}]});
                    let row = json!({"type":"table_row","content":[cell, cell]});
                    json!({"type":"table","content":[row, row]})
                }),
            ),
            ("insert-quote", BlockAction::insert(16, arx_i18n::msgid!("Quote"), || json!({"type":"blockquote","content":[{"type":"paragraph"}]}))),
            ("insert-callout", BlockAction::insert(17, arx_i18n::msgid!("Callout"), || json!({"type":"callout","attrs":{"type":"info"},"content":[{"type":"paragraph"}]}))),
            ("insert-rule", BlockAction::insert(18, arx_i18n::msgid!("Divider"), || json!({"type":"horizontal_rule"}))),
            ("insert-columns", BlockAction::insert(24, arx_i18n::msgid!("Two columns"), || {
                let column = json!({"type":"column","content":[{"type":"paragraph"}]});
                json!({"type":"columns","content":[column, column]})
            })),
            ("unwrap-columns", BlockAction::new(1, arx_i18n::msgid!("Remove columns"), |blocks, id| {
                let target = blocks.iter().find(|block| block.id == id)?;
                let columns = blocks.iter()
                    .filter(|b| b.kind == "columns" && target.path.starts_with(&b.path))
                    .max_by_key(|b| b.path.len())?;
                Some(BlockCommand::UnwrapColumns { block: columns.id.clone() })
            })),
            ("table-stretch", BlockAction::new(1,arx_i18n::msgid!("Stretch to full width"), |b,id| Operation::TableWidth(true).command(b,id))),
            ("table-fit", BlockAction::new(1,arx_i18n::msgid!("Fit to contents"), |b,id| Operation::TableWidth(false).command(b,id))),
            ("table-add-row", BlockAction::new(1,arx_i18n::msgid!("Add row below"), |b,id| table(b,id,TableEdit::AppendRow))),
            ("table-add-column", BlockAction::new(1,arx_i18n::msgid!("Add column to the right"), |b,id| table(b,id,TableEdit::AppendColumn))),
            ("table-header", BlockAction::new(1,arx_i18n::msgid!("Toggle header row"), |b,id| table(b,id,TableEdit::ToggleHeader))),
            ("table-remove-row", BlockAction::new(7,arx_i18n::msgid!("Remove last row"), |b,id| table(b,id,TableEdit::RemoveLastRow))),
            ("table-remove-column", BlockAction::new(7,arx_i18n::msgid!("Remove last column"), |b,id| table(b,id,TableEdit::RemoveLastColumn))),
        ];
        for (id, action) in actions {
            ctx.contribute(id, action)?;
        }
        Ok(())
    })
    .contributes::<BlockAction>()
}

fn table(blocks: &[NoteBlock], id: &str, edit: TableEdit) -> Option<BlockCommand> {
    let table = blocks.iter().find(|b| b.id == id && b.kind == "table")?;
    let rows = table.raw["content"].as_array()?;
    let width = rows.first()?["content"].as_array()?.len();
    if width == 0
        || (edit == TableEdit::RemoveLastRow && rows.len() == 1)
        || (edit == TableEdit::RemoveLastColumn && width == 1)
        || rows.iter().any(|row| {
            row["type"] != "table_row"
                || row["content"].as_array().is_none_or(|cells| {
                    cells.len() != width || !cells.iter().all(crate::structures::basic_table_cell)
                })
        })
    {
        return None;
    }
    Some(BlockCommand::Table {
        block: id.into(),
        edit,
    })
}

fn list(kind: &str, item: &str) -> Value {
    let mut child = json!({"type":item,"content":[{"type":"paragraph"}]});
    if item == "task_item" {
        child["attrs"] = json!({"checked":false});
    }
    let mut list = json!({"type":kind,"content":[child]});
    if kind == "ordered_list" {
        list["attrs"] = json!({"order":1});
    }
    list
}

pub fn entries(
    extensions: &Extensions,
    replica: &Replica,
    note: &str,
    block: &str,
) -> Result<Vec<BlockActionEntry>> {
    let blocks = replica.note_blocks(note)?;
    Ok(choices(extensions, |_, action| {
        action.command(&blocks, block).is_some()
    }))
}

pub fn resolve(extensions: &Extensions, id: &str) -> Result<BlockAction> {
    extensions
        .contribution::<BlockAction>(id)
        .copied()
        .ok_or_else(|| arx_i18n::tr!("Unknown block command").into())
}

pub(super) fn fence_language(source: &str) -> Option<&str> {
    source
        .strip_prefix("```")
        .filter(|info| !info.contains('`') && !info.chars().any(char::is_whitespace))
}

pub fn insertions(extensions: &Extensions, query: &str) -> Vec<BlockActionEntry> {
    let query = query.trim().to_lowercase();
    choices(extensions, |id, action| {
        matches!(action.action, Action::Insert(_))
            && (arx_i18n::translate(action.label)
                .to_lowercase()
                .contains(&query)
                || id.contains(&query))
    })
}

fn choices(
    extensions: &Extensions,
    include: impl Fn(&str, &BlockAction) -> bool,
) -> Vec<BlockActionEntry> {
    let mut entries: Vec<_> = extensions
        .contributions::<BlockAction>()
        .filter(|(id, action)| include(id, action))
        .collect();
    entries.sort_by_key(|(id, action)| (action.order, *id));
    entries
        .into_iter()
        .map(|(id, action)| BlockActionEntry {
            id: id.into(),
            label: arx_i18n::translate(action.label).into(),
            insertion: matches!(action.action, Action::Insert(_)),
        })
        .collect()
}

impl BlockAction {
    pub fn new(
        order: u8,
        label: &'static str,
        command: fn(&[NoteBlock], &str) -> Option<BlockCommand>,
    ) -> Self {
        Self {
            order,
            label,
            action: Action::Command(command),
        }
    }

    pub fn insert(order: u8, label: &'static str, template: fn() -> Value) -> Self {
        Self {
            order,
            label,
            action: Action::Insert(template),
        }
    }

    fn command(self, blocks: &[NoteBlock], id: &str) -> Option<BlockCommand> {
        match self.action {
            Action::Command(make) => make(blocks, id),
            Action::Insert(make) => {
                let block = make();
                let destination = if id.is_empty() {
                    if block["type"] != "paragraph" {
                        return None;
                    }
                    BlockDestination::End { parent: None }
                } else {
                    let target = blocks.iter().find(|target| target.id == id)?;
                    if !allows_sibling(blocks, target) {
                        return None;
                    }
                    BlockDestination::After(id.into())
                };
                Some(BlockCommand::Insert { destination, block })
            }
        }
    }

    pub fn run(self, replica: &mut Replica, note: &str, block: &str) -> Result<()> {
        let blocks = replica.note_blocks(note)?;
        let command = self
            .command(&blocks, block)
            .ok_or(arx_i18n::tr!("Command unavailable for this block"))?;
        replica.execute_block(note, command)?;
        Ok(())
    }

    pub fn insert_at(
        self,
        replica: &mut Replica,
        note: &str,
        block: &str,
        query: Option<&str>,
    ) -> Result<Option<String>> {
        let Action::Insert(make) = self.action else {
            return Err(arx_i18n::tr!("Command does not insert a block").into());
        };
        let blocks = replica.note_blocks(note)?;
        let target = blocks
            .iter()
            .find(|b| b.id == block)
            .ok_or(arx_i18n::tr!("Block unavailable"))?;
        if !allows_sibling(&blocks, target) {
            return Err(arx_i18n::tr!("Cannot insert a block here").into());
        }
        let mut template = make();
        if template["type"] == "code_block"
            && let Some(language) = query.and_then(fence_language).filter(|s| !s.is_empty())
        {
            template["attrs"]["language"] = json!(language);
        }
        let command = if let Some(expected) =
            query.or_else(|| (target.kind == "paragraph" && target.text.is_empty()).then_some(""))
        {
            BlockCommand::ApplyTemplate {
                block: block.into(),
                expected: expected.into(),
                template,
            }
        } else {
            BlockCommand::Insert {
                destination: BlockDestination::After(block.into()),
                block: template,
            }
        };
        let result = replica.execute_block(note, command)?;
        let id = match result.selection {
            Some(arx_collaboration::BlockSelection::Text { block, .. }) => return Ok(Some(block)),
            Some(arx_collaboration::BlockSelection::Block(id)) => id,
            Some(arx_collaboration::BlockSelection::Range(range)) => return Ok(Some(range.first)),
            None => return Ok(None),
        };
        let blocks = replica.note_blocks(note)?;
        let root = blocks
            .iter()
            .find(|b| b.id == id)
            .ok_or(arx_i18n::tr!("Inserted block unavailable"))?;
        Ok(blocks
            .iter()
            .find(|b| b.editable_text && b.path.starts_with(&root.path))
            .map(|b| b.id.clone()))
    }
}

fn allows_sibling(blocks: &[NoteBlock], target: &NoteBlock) -> bool {
    let Some((_, parent)) = target.path.split_last() else {
        return false;
    };
    parent.is_empty()
        || blocks.iter().any(|b| {
            b.path == parent
                && matches!(
                    b.kind.as_str(),
                    "section"
                        | "column"
                        | "blockquote"
                        | "callout"
                        | "list_item"
                        | "task_item"
                        | "table_cell"
                        | "table_header"
                )
        })
}

impl Operation {
    fn command(self, blocks: &[NoteBlock], block: &str) -> Option<BlockCommand> {
        let target = blocks.iter().find(|target| target.id == block)?;
        let (index, parent) = target.path.split_last()?;
        let parent_kind = blocks
            .iter()
            .find(|candidate| candidate.path == parent)
            .map(|candidate| candidate.kind.as_str());
        let known_parent = allows_sibling(blocks, target)
            || matches!(
                parent_kind,
                Some("bullet_list" | "ordered_list" | "task_list")
            );
        let id = || block.to_owned();
        match self {
            Self::TableWidth(full)
                if target.kind == "table"
                    && target.raw["attrs"]["fullWidth"].as_bool().unwrap_or(false) != full =>
            {
                Some(BlockCommand::SetAttributes {
                    block: id(),
                    attrs: [("fullWidth".into(), json!(full))].into_iter().collect(),
                })
            }
            Self::HeadingLevel(level)
                if target.kind == "heading"
                    && target.raw["attrs"]["level"].as_u64().unwrap_or(1) != u64::from(level) =>
            {
                Some(BlockCommand::SetAttributes {
                    block: id(),
                    attrs: [("level".into(), json!(level))].into_iter().collect(),
                })
            }
            Self::Duplicate if known_parent => Some(BlockCommand::Duplicate { block: id() }),
            Self::Delete => {
                if parent_kind == Some("column")
                    && !blocks.iter().any(|other| {
                        other.id != block
                            && other.path.split_last().is_some_and(|(_, p)| p == parent)
                    })
                {
                    return None;
                }
                Some(BlockCommand::Delete { block: id() })
            }
            Self::Move(direction) if known_parent => {
                let other = index.checked_add_signed(direction as isize)?;
                let sibling = blocks
                    .iter()
                    .find(|candidate| candidate.path.split_last() == Some((&other, parent)))?;
                if sibling.path == [0] && sibling.kind == "properties" {
                    return None;
                }
                let destination = if direction < 0 {
                    BlockDestination::Before(sibling.id.clone())
                } else {
                    BlockDestination::After(sibling.id.clone())
                };
                Some(BlockCommand::Move {
                    block: id(),
                    destination,
                })
            }
            Self::ChangeType(kind) if target.editable_text && target.kind != kind => {
                if kind == "code_block"
                    && target.raw["content"].as_array().is_some_and(|children| {
                        children.iter().any(|child| {
                            child["marks"]
                                .as_array()
                                .is_some_and(|marks| !marks.is_empty())
                        })
                    })
                {
                    return None;
                }
                Some(BlockCommand::ChangeType {
                    block: id(),
                    kind: kind.into(),
                })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arx_core::runtime::Runtime;

    #[test]
    fn fenced_code_prefix_accepts_optional_language_and_leaves_prose_alone() {
        assert_eq!(fence_language("```"), Some(""));
        assert_eq!(fence_language("```c++"), Some("c++"));
        for prose in ["```rust more", "```rust`", "before ```rust"] {
            assert_eq!(fence_language(prose), None);
        }
    }

    #[test]
    fn slash_filters_plugin_templates_applies_one_edit_and_preserves_the_paragraph_id() -> Result<()>
    {
        let plugin = ServicePlugin::new("custom", |ctx| {
            ctx.contribute(
                "callout",
                BlockAction::insert(
                    20,
                    "Выноска",
                    || json!({"type":"callout","content":[{"type":"paragraph"}]}),
                ),
            )
        })
        .contributes::<BlockAction>();
        let runtime = Runtime::launch(vec![self::plugin(), plugin], &["note-block-actions"])?;
        assert_eq!(
            insertions(runtime.services(), "ВЫН").last().unwrap().id,
            "callout"
        );
        assert!(insertions(runtime.services(), "удалить").is_empty());
        let mut replica = Replica::new();
        let note = replica.create("slash.arx", br#"{"version":1,"doc":{"type":"doc","content":[{"type":"paragraph","attrs":{"custom":"kept"},"content":[{"type":"text","text":"/call"}]},{"type":"paragraph"}]}}"#)?;
        let original = replica.note_blocks(&note)?;
        let first = &original[0].id;
        let command = resolve(runtime.services(), "callout")?;
        assert!(
            command
                .insert_at(&mut replica, &note, first, Some("/other"))
                .is_err()
        );
        assert!(!replica.can_undo_local_for(&note));
        let focus = command
            .insert_at(&mut replica, &note, first, Some("/call"))?
            .unwrap();
        let result = replica.note_blocks(&note)?;
        assert_eq!(result[0].id, *first);
        assert_eq!(result[0].kind, "callout");
        assert_eq!(result[0].raw["attrs"]["custom"], "kept");
        assert_eq!(result[1].id, focus);
        assert_eq!(result[2].id, original[1].id);
        let (undone, range) = replica.undo_local_for_with_range(&note)?;
        assert!(undone);
        let restored = range.unwrap();
        assert_eq!((&restored.first, restored.end), (first, 5));
        assert_eq!(replica.note_blocks(&note)?[0].text, "/call");
        assert!(!replica.can_undo_local_for(&note));
        let (redone, range) = replica.redo_local_for_with_range(&note)?;
        assert!(redone);
        assert_eq!(range.unwrap().first, focus);
        assert_eq!(replica.note_blocks(&note)?[1].id, focus);
        Ok(())
    }

    #[test]
    fn menu_lists_and_executes_a_plugin_action_in_the_same_registry() -> Result<()> {
        let custom = ServicePlugin::new("horizontal-rule-action", |ctx| {
            ctx.contribute(
                "insert-divider",
                BlockAction::new(1, "Разделитель", |_, block| {
                    block.is_empty().then(|| BlockCommand::Insert {
                        destination: BlockDestination::End { parent: None },
                        block: json!({"type": "horizontal_rule"}),
                    })
                }),
            )
        })
        .contributes::<BlockAction>();
        let runtime = Runtime::launch(vec![plugin(), custom], &["note-block-actions"])?;
        let mut replica = Replica::new();
        let note = replica.create(
            "empty.arx",
            br#"{"version":1,"doc":{"type":"doc","content":[]}}"#,
        )?;
        let actions = entries(runtime.services(), &replica, &note, "")?;
        assert_eq!(
            actions
                .iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            ["insert-paragraph", "insert-divider"]
        );
        resolve(runtime.services(), "insert-divider")?.run(&mut replica, &note, "")?;
        assert_eq!(replica.note_blocks(&note)?[0].kind, "horizontal_rule");
        Ok(())
    }
}
