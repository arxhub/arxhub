use super::*;
use arx_collaboration::BlockCommand;
use serde_json::json;
pub(crate) fn source(r: &Replica, owner: &str, embed: &NoteBlock) -> Result<(String, NoteBlock)> {
    let mut visited = BTreeSet::from([(owner.to_owned(), embed.id.clone())]);
    let mut attrs = embed.raw["attrs"].clone();
    loop {
        let note = attrs["object"]
            .as_str()
            .ok_or(arx_i18n::tr!("Choose a source block"))?;
        let block = attrs["block"]
            .as_str()
            .ok_or(arx_i18n::tr!("Choose a source block"))?;
        let note = r
            .resolve_block_owner(note, block)?
            .ok_or(arx_i18n::tr!("Source block deleted"))?;
        if !visited.insert((note.clone(), block.to_owned())) {
            return Err(arx_i18n::tr!("Circular block reference").into());
        }
        let node = r
            .open_note_block(&note, block)?
            .ok_or(arx_i18n::tr!("Source block deleted"))?;
        if node.kind == "live_block" {
            attrs = node.raw["attrs"].clone();
            continue;
        }
        return Ok((note, node));
    }
}

pub(super) fn live_kind(block: &NoteBlock) -> Option<&str> {
    if block.editable_text {
        return Some("text");
    }
    match block.kind.as_str() {
        kind @ ("image_block" | "attachment" | "select" | "section" | "task_item" | "list_item"
        | "table" | "blockquote" | "callout") => Some(kind),
        _ => None,
    }
}

fn revision(block: &NoteBlock) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut stamp = DefaultHasher::new();
    block.raw.hash(&mut stamp);
    stamp.finish().to_string()
}

pub(crate) fn live_projection(
    r: &Replica,
    owner: &str,
    embed: &NoteBlock,
    views: &shared::SharedViews,
    style: shared::BlockStyle,
) -> Result<BlockRow> {
    let mut row = BlockRow {
        id: serde_json::to_string(&(owner, &embed.id))?.into(),
        kind: "live_block".into(),
        extension_view: true,
        ..Default::default()
    };
    if embed.raw["attrs"]["object"].as_str().is_none() {
        return Ok(row);
    }
    let (id, block) = source(r, owner, embed)?;
    let encoded = serde_json::to_string(&(&id, &block.id))?;
    row.label = r.object(&id)?.path.into();
    row.live_source = encoded.as_str().into();
    row.live_revision = revision(&block).into();
    let kind = live_kind(&block).unwrap_or("preview");
    row.live_kind = if block.editable_text {
        block.kind.as_str()
    } else {
        kind
    }
    .into();
    if kind == "text" || kind == "preview" {
        if block.editable_text {
            row.runs = shared::inline_runs(&block.raw);
            row.heading_level = block.raw["attrs"]["level"]
                .as_u64()
                .unwrap_or(1)
                .clamp(1, 6) as i32;
        }
        let text = if block.editable_text {
            block.text.clone()
        } else {
            crate::structures::readable(&block.raw)
        };
        row.rows = model(vec![FieldRow {
            fields: model(vec![field(kind, &encoded, &text)]),
        }]);
        return Ok(row);
    }
    let contents = r.note_contents(&id)?;
    if kind == "table" {
        let table = crate::structures::Structure::new(&contents.blocks).table(&id, &block)?;
        row.table_columns = table.table_columns;
        row.table_full_width = table.table_full_width;
        row.table_rows = table.table_rows;
        if row.table_columns == 0 {
            row.live_kind = "preview".into();
            row.rows = model(vec![FieldRow {
                fields: model(vec![field("preview", &encoded, &table.label)]),
            }]);
        }
    } else {
        if matches!(kind, "select" | "section" | "image_block" | "attachment") {
            row.rows = shared::project_block(r, &id, &contents.plugins, &block, views, style)?.rows;
        }
        row.live_checked = block.raw["attrs"]["checked"].as_bool().unwrap_or(false);
        row.live_children = model(
            contents
                .blocks
                .iter()
                .filter(|child| {
                    child.editable_text
                        && child.path.len() > block.path.len()
                        && child.path.starts_with(&block.path)
                })
                .map(|child| {
                    Ok(crate::ParagraphPart {
                        id: serde_json::to_string(&(&id, &child.id))?.into(),
                        text: child.text.as_str().into(),
                        runs: shared::inline_runs(&child.raw),
                    })
                })
                .collect::<Result<Vec<_>>>()?,
        );
    }
    Ok(row)
}

fn live_node(r: &Replica, owner: &str, encoded: &str) -> Result<NoteBlock> {
    let id = editors::block_id(owner, encoded)?;
    Ok(r.open_note_block(owner, &id)?
        .filter(|b| b.kind == "live_block")
        .ok_or(arx_i18n::tr!("Linked block unavailable"))?)
}

fn edit_source(
    s: &mut Session,
    ui: &MainWindow,
    file: &str,
    embed: &str,
    expected: &str,
    stamp: Option<&str>,
    apply: impl FnOnce(&mut Replica, &str, NoteBlock) -> Result<()>,
) -> Result<bool> {
    if !focus(s, ui, file) {
        return Ok(false);
    }
    let (space, owner) = address(file);
    let source_note = s.change_replica(space, |r| {
        let (id, node) = source(r, owner, &live_node(r, owner, embed)?)?;
        if serde_json::to_string(&(&id, &node.id))? != expected
            || stamp.is_some_and(|v| revision(&node) != v)
        {
            return Err(arx_i18n::tr!("Source block changed. Retry the edit").into());
        }
        apply(r, &id, node)?;
        Ok(id)
    })?;
    s.documents.live_history = Some((file.to_owned(), source_note));
    s.refresh_documents(ui)?;
    s.sync_status(ui)?;
    Ok(true)
}

pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    let controls = ui.global::<EditorControls>();
    let state = session.clone();
    let win = ui.as_weak();
    controls.on_bind_live(move |file, encoded, hit| {
        editors::update(&state, &win, |s, ui| {
            if !focus(s, ui, &file) {
                return Ok(false);
            }
            let (space, owner) = address(&file);
            s.change_replica(space, |r| {
                let mut embed = live_node(r, owner, &encoded)?;
                embed.raw["attrs"] = json!({"object":hit.note.as_str(),"block":hit.block.as_str()});
                source(r, owner, &embed)?;
                r.execute_block(
                    owner,
                    BlockCommand::SetAttributes {
                        block: embed.id,
                        attrs: embed.raw["attrs"].as_object().unwrap().clone(),
                    },
                )?;
                Ok(())
            })?;
            s.refresh_documents(ui)?;
            s.sync_status(ui)?;
            Ok(true)
        })
    });
    let state = session.clone();
    let win = ui.as_weak();
    controls.on_edit_live(move |file, encoded, expected_id, expected, value| {
        editors::update(&state, &win, |s, ui| {
            edit_source(
                s,
                ui,
                &file,
                &encoded,
                &expected_id,
                None,
                |r, id, block| {
                    if !block.editable_text || block.text != expected.as_str() {
                        return Err(arx_i18n::tr!("Source text changed. Retry the edit").into());
                    }
                    Ok(r.edit_text_block_by_id(id, &block.id, &value)?)
                },
            )
        })
    });
    let state = session.clone();
    let win = ui.as_weak();
    controls.on_edit_live_table(move |file, encoded, expected, stamp, first, last, action| {
        editors::update(&state, &win, |s, ui| {
            let Some(op) = document_tables::cell_action(&action) else {
                return Ok(false);
            };
            let edited = edit_source(
                s,
                ui,
                &file,
                &encoded,
                &expected,
                Some(&stamp),
                |r, id, table| {
                    if table.kind != "table" {
                        return Err(arx_i18n::tr!("Source table unavailable").into());
                    }
                    r.edit_table_cells(
                        id,
                        &table.id,
                        &editors::block_id(id, &first)?,
                        &editors::block_id(id, &last)?,
                        op,
                    )?;
                    Ok(())
                },
            )?;
            if edited {
                ui.global::<crate::TableControls>()
                    .set_file(Default::default());
            }
            Ok(edited)
        })
    });
    let state = session.clone();
    let win = ui.as_weak();
    controls.on_edit_live_field(move |file, encoded, expected, stamp, child, key, value| {
        if child.is_empty()
            && matches!(
                key.as_str(),
                "checked" | "value" | "add-option" | "remove-option" | "width"
            )
            && win.upgrade().is_some_and(|ui| ui.get_mobile())
        {
            return run_phone_action(
                &state,
                &win,
                Rc::new(move |s, _| {
                    let (space, owner) = address(&file);
                    let (id, node) = s.with_replica(space, |r| {
                        source(r, owner, &live_node(r, owner, &encoded)?)
                    })?;
                    if serde_json::to_string(&(&id, &node.id))? != expected.as_str()
                        || revision(&node) != stamp.as_str()
                    {
                        return Err(arx_i18n::tr!("Source block changed. Retry the edit").into());
                    }
                    let views = shared::views(s.app.services());
                    let style = if space == DEMO {
                        shared::BlockStyle::Local
                    } else {
                        shared::BlockStyle::Shared
                    };
                    s.commit_action(space, |r| {
                        shared::edit_block(r, &expected, &key, &value, &views, style)
                    })?;
                    s.documents.live_history = Some((file.to_string(), id));
                    Ok(())
                }),
            );
        }
        editors::update(&state, &win, |s, ui| {
            let views = shared::views(s.app.services());
            let style = if address(&file).0 == DEMO {
                shared::BlockStyle::Local
            } else {
                shared::BlockStyle::Shared
            };
            edit_source(
                s,
                ui,
                &file,
                &encoded,
                &expected,
                Some(&stamp),
                |r, id, node| {
                    if !child.is_empty() {
                        let child_id = editors::block_id(id, &child)?;
                        let target = r
                            .open_note_block(id, &child_id)?
                            .ok_or(arx_i18n::tr!("Cell or paragraph deleted"))?;
                        if !target.editable_text
                            || key != "text"
                            || !target.path.starts_with(&node.path)
                            || target.path.len() <= node.path.len()
                        {
                            return Err(arx_i18n::tr!("Source paragraph unavailable").into());
                        }
                        r.edit_text_block_by_id(id, &child_id, &value)?;
                    } else if matches!(
                        node.kind.as_str(),
                        "section" | "select" | "image_block" | "attachment" | "task_item"
                    ) {
                        shared::edit_block(r, &expected, &key, &value, &views, style)?;
                    } else {
                        return Err(arx_i18n::tr!("Source block field unavailable").into());
                    }
                    Ok(())
                },
            )
        })
    });
    let state = session.clone();
    let win = ui.as_weak();
    controls.on_live_history(move |file, encoded, redo| {
        editors::update(&state, &win, |s, ui| {
            let (space, owner) = address(&file);
            let (id, _) =
                s.with_replica(space, |r| source(r, owner, &live_node(r, owner, &encoded)?))?;
            s.documents.live_history = Some((file.to_string(), id));
            editors::history(s, ui, &file, redo)?;
            Ok(true)
        })
    });
    let state = session.clone();
    let win = ui.as_weak();
    controls.on_open_live(move |file, encoded| {
        editors::update(&state, &win, |s, ui| {
            let (space, owner) = address(&file);
            let embed = editors::block_id(owner, &encoded)?;
            let (id, node) =
                s.with_replica(space, |r| source(r, owner, &live_node(r, owner, &encoded)?))?;
            if !focus(s, ui, &file) {
                return Ok(false);
            }
            s.reveal_note(ui, space, &id, &node.id, owner, &embed)?;
            Ok(true)
        })
    });
}
