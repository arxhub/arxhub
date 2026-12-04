use super::*;
use slint::SharedString;

#[path = "active_marks.rs"]
mod active_marks;
#[path = "block_selection.rs"]
mod block_selection;
pub(in crate::documents) use block_selection::reconcile;
#[path = "document_text_ranges.rs"]
mod ranges;
pub(super) use ranges::{SelectionDirection, history, paragraph_groups, sync_note_rows};

pub(super) fn update<T: Default>(
    state: &Rc<RefCell<Session>>,
    window: &slint::Weak<MainWindow>,
    action: impl FnOnce(&mut Session, &MainWindow) -> Result<T>,
) -> T {
    let Some(ui) = window.upgrade() else {
        return T::default();
    };
    let mut state = state.borrow_mut();
    match action(&mut state, &ui) {
        Ok(result) => result,
        Err(error) => {
            ui.set_activity(error.to_string().into());
            ui.global::<EditorControls>()
                .set_file_error(error.to_string().into());
            T::default()
        }
    }
}

pub(super) fn block_id(key: &str, encoded: &str) -> Result<String> {
    if encoded.is_empty() {
        return Ok(String::new());
    }
    let (owner, block): (String, String) = serde_json::from_str(encoded)?;
    if owner != key {
        return Err(arx_i18n::tr!("Block belongs to another note").into());
    }
    Ok(block)
}

pub(super) const LINK_PATH_ESCAPES: &percent_encoding::AsciiSet = &percent_encoding::CONTROLS
    .add(b'%')
    .add(b'#')
    .add(b'?')
    .add(b' ');

pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    block_selection::wire(ui, session.clone());
    let controls = ui.global::<EditorControls>();
    controls.on_column_sizes(|columns, available, minimum| {
        model(crate::structures::column_sizes(
            &columns.iter().collect::<Vec<_>>(),
            available,
            minimum,
        ))
    });
    let state = session.clone();
    let window = ui.as_weak();
    controls.on_resize_columns(move |file, group, ranges, sizes, divider, delta| {
        update(&state, &window, |s, ui| {
            if !focus(s, ui, &file) {
                return Ok(false);
            }
            let (space, note) = address(&file);
            s.change_replica(space, |r| {
                let rows = r.note_blocks(note)?;
                let group = rows
                    .iter()
                    .find(|b| b.id == group.as_str() && b.kind == "columns")
                    .ok_or(arx_i18n::tr!("Columns have changed"))?;
                let children = rows
                    .iter()
                    .filter(|b| b.path.split_last().is_some_and(|(_, p)| p == group.path))
                    .collect::<Vec<_>>();
                let divider = usize::try_from(divider)?;
                if divider + 1 >= children.len()
                    || ranges.row_count() != children.len()
                    || sizes.row_count() != children.len()
                    || !children
                        .iter()
                        .zip(ranges.iter())
                        .enumerate()
                        .all(|(i, (child, range))| {
                            child.id == range.id.as_str()
                                && range.weight == crate::structures::column_weight(&group.raw, i)
                        })
                {
                    return Err(arx_i18n::tr!("Columns have changed").into());
                }
                let mut widths: Vec<_> = sizes.iter().map(|size| size.width).collect();
                widths[divider] += delta;
                widths[divider + 1] -= delta;
                if !widths.iter().all(|width| width.is_finite() && *width > 0.) {
                    return Err(arx_i18n::tr!("Invalid column width").into());
                }
                let total: f64 = widths.iter().map(|w| f64::from(*w)).sum();
                let shares: Vec<_> = widths
                    .into_iter()
                    .map(|w| 100. * f64::from(w) / total)
                    .collect();
                r.execute_block(
                    note,
                    arx_collaboration::BlockCommand::SetAttributes {
                        block: group.id.clone(),
                        attrs: [("widths".into(), serde_json::json!(shares))]
                            .into_iter()
                            .collect(),
                    },
                )?;
                Ok(())
            })?;
            s.refresh_documents(ui)?;
            s.sync_status(ui)?;
            Ok(true)
        })
    });
    #[derive(Clone)]
    struct DraggedBlock {
        file: SharedString,
        scope: SharedString,
        id: SharedString,
        selected: Vec<SharedString>,
    }
    let win = ui.as_weak();
    controls.on_drag_block(move |file, scope, id, ids| {
        let selected = if win.upgrade().is_some_and(|ui| {
            ui.global::<crate::BlockSelectionControls>().invoke_has(
                file.clone(),
                id.clone(),
                ids.clone(),
            )
        }) {
            ids.iter().collect()
        } else {
            Vec::new()
        };
        let mut data = slint::DataTransfer::default();
        data.set_user_data(Rc::new(DraggedBlock {
            file,
            scope,
            id,
            selected,
        }));
        data
    });
    let win = ui.as_weak();
    controls.on_can_drop_block(move |data, file, scope, id| {
        data.user_data()
            .and_then(|d| d.downcast::<DraggedBlock>().ok())
            .is_some_and(|src| {
                address(&src.file).0 == address(&file).0
                    && (src.file != file || (src.scope == scope && src.id != id))
                    && (src.file != file
                        || src.selected.is_empty()
                        || (!src.selected.contains(&id)
                            && !win.upgrade().is_some_and(|ui| {
                                ui.global::<crate::BlockSelectionControls>().invoke_has(
                                    file,
                                    id,
                                    model(src.selected.clone()),
                                )
                            })))
            })
    });
    let state = session.clone();
    let win = ui.as_weak();
    controls.on_move_block(move |data, file, target, after| {
        let Some(src) = data
            .user_data()
            .and_then(|d| d.downcast::<DraggedBlock>().ok())
        else {
            return false;
        };
        if address(&src.file).0 != address(&file).0 || (src.file == file && src.id == target) {
            return false;
        }
        update(&state, &win, |s, ui| {
            if !focus(s, ui, &file) {
                return Ok(false);
            }
            let (space, note) = address(&file);
            let (_, source_note) = address(&src.file);
            let block = block_id(source_note, &src.id)?;
            let target = block_id(note, &target)?;
            let ctrl = ui.global::<crate::BlockSelectionControls>();
            let group = src
                .selected
                .iter()
                .map(|id| block_id(source_note, id))
                .collect::<Result<Vec<_>>>()?;
            use arx_collaboration::{BlockCommand, BlockDestination};
            let destination = if after {
                BlockDestination::After(target.clone())
            } else {
                BlockDestination::Before(target.clone())
            };
            if source_note != note {
                let roots = if group.is_empty() { vec![block] } else { group };
                let transferred = s.change_replica(space, |r| {
                    Ok(r.transfer_block_group(source_note, note, &roots, destination)?)
                })?;
                ctrl.set_file(file.clone());
                ctrl.set_ids(model(
                    transferred
                        .into_iter()
                        .map(|id| {
                            serde_json::to_string(&(note, id))
                                .expect("string pair")
                                .into()
                        })
                        .collect(),
                ));
                s.refresh_documents(ui)?;
                s.sync_status(ui)?;
                return Ok(true);
            }
            s.change_replica(space, |r| {
                let rows = r.note_blocks(note)?;
                let structure = crate::structures::Structure::new(&rows);
                let source = rows
                    .iter()
                    .find(|row| row.id == block)
                    .ok_or(arx_i18n::tr!("Block unavailable"))?;
                let dest = rows
                    .iter()
                    .find(|row| row.id == target)
                    .ok_or(arx_i18n::tr!("Target unavailable"))?;
                if dest.path.starts_with(&source.path)
                    || structure.drag_scope(&source.path) != structure.drag_scope(&dest.path)
                {
                    return Err(arx_i18n::tr!("Blocks are in different containers").into());
                }
                if group.is_empty() {
                    r.execute_block(note, BlockCommand::Move { block, destination })?;
                } else {
                    r.move_block_group(note, &group, destination)?;
                }
                Ok(())
            })?;
            s.refresh_documents(ui)?;
            s.sync_status(ui)?;
            Ok(true)
        })
    });
    let state = session.clone();
    controls.on_link_targets(move |file, query| {
        let (space, _) = address(&file);
        let query = query.trim().to_lowercase();
        if query.contains("://") || query.starts_with('/') {
            return Default::default();
        }
        state
            .try_borrow()
            .ok()
            .and_then(|state| {
                state
                    .with_replica(space, |replica| {
                        note_navigation::link_targets(replica, &query)
                    })
                    .ok()
            })
            .unwrap_or_default()
    });
    let state = session.clone();
    controls.on_current_link(move |file, encoded, anchor, cursor| {
        let (space, note) = address(&file);
        let Ok(block) = block_id(note, &encoded) else {
            return Default::default();
        };
        state
            .borrow()
            .with_replica(space, |replica| {
                let Some(node) = replica.open_note_block(note, &block)? else {
                    return Ok(Default::default());
                };
                let mut end = 0;
                let position = usize::try_from(anchor.min(cursor))?;
                for run in node.raw["content"].as_array().into_iter().flatten() {
                    end += if run["type"] == "hard_break" {
                        1
                    } else {
                        run["text"].as_str().unwrap_or("").len()
                    };
                    if end > position {
                        return Ok(run["marks"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .find(|mark| mark["type"] == "link")
                            .and_then(|mark| mark["attrs"]["href"].as_str())
                            .unwrap_or("")
                            .into());
                    }
                }
                Ok(Default::default())
            })
            .unwrap_or_default()
    });
    controls.on_choice_labels(|row| {
        model(
            std::iter::once(arx_i18n::tr!("Choose…").into())
                .chain(row.fields.iter().map(|f| f.label))
                .chain([arx_i18n::tr!("Configure options…").into()])
                .collect(),
        )
    });
    controls.on_choice_index(|row| {
        row.fields
            .iter()
            .position(|f| f.value == "selected")
            .map_or(0, |i| i as i32 + 1)
    });
    controls.on_equation(|latex, display, ink| {
        crate::equations::render(&latex, display, ink).unwrap_or_default()
    });
    controls.on_inline_lines(|runs| {
        let mut lines = Vec::new();
        let mut words = Vec::new();
        for run in runs.iter() {
            if run.formula {
                words.push(run);
                continue;
            }
            for (index, line) in run.text.split('\n').enumerate() {
                if index > 0 {
                    lines.push(crate::InlineLine {
                        words: model(std::mem::take(&mut words)),
                    });
                }
                let mut start = 0;
                for end in text_editors::run_breaks(line, run.code) {
                    if end > start {
                        words.push(crate::InlineRun {
                            text: line[start..end].into(),
                            ..run.clone()
                        });
                        start = end;
                    }
                }
            }
        }
        lines.push(crate::InlineLine {
            words: model(words),
        });
        model(lines)
    });
    let window = ui.as_weak();
    controls.on_open_web_link(move |href| {
        if !crate::shared::web_link(&href) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let result = webbrowser::open(&href).map_err(|e| e.to_string());
        #[cfg(target_arch = "wasm32")]
        let result = web_sys::window()
            .ok_or(arx_i18n::tr!("Browser window not found").to_owned())
            .and_then(|w| {
                w.open_with_url_and_target_and_features(&href, "_blank", "noopener,noreferrer")
                    .map(|_| ())
                    .map_err(|_| arx_i18n::tr!("Could not open link").to_owned())
            });
        if let Err(message) = result
            && let Some(ui) = window.upgrade()
        {
            ui.set_activity(message.into());
        }
    });
    let window = ui.as_weak();
    controls.on_open_inline_link(move |file, encoded, number| {
        if let Some(ui) = window.upgrade()
            && let Ok((note, block)) = serde_json::from_str::<(String, String)>(&encoded)
            && address(&file).1 == note
            && number > 0
            && let Ok(target) = serde_json::to_string(&(note, block, number - 1))
        {
            ui.invoke_edit_vault_block(file, target.into(), "open-link".into(), "".into());
        }
    });
    controls.on_vault_choice(|vaults, id| {
        vaults
            .iter()
            .find(|vault| vault.id == id)
            .unwrap_or_default()
    });
    controls.on_markdown_caret(|value, cursor| text_editors::markdown_caret(&value, cursor));
    let binding = || (session.clone(), ui.as_weak());
    let (state, window) = binding();
    controls.on_set_visual(move |key, visual| {
        update(&state, &window, |s, ui| {
            if s.entry(&key)?.view != FileView::Markdown || !focus(s, ui, &key) {
                return Ok(());
            }
            if visual {
                s.documents.markdown_source.remove(key.as_str());
            } else {
                s.documents.markdown_source.insert(key.to_string());
            }
            s.refresh_documents(ui)
        })
    });

    let edit = || {
        let (state, window) = binding();
        move |key: SharedString, expected: SharedString, line: Option<i32>, value: SharedString| {
            update(&state, &window, |s, ui| {
                if !focus(s, ui, &key) {
                    return Err(arx_i18n::tr!("File panel already closed").into());
                }
                let panels = ui.get_vault_panels();
                let index = s.panels.active_group();
                let mut panel = panels
                    .row_data(index)
                    .ok_or(arx_i18n::tr!("Panel unavailable"))?;
                if !matches!(panel.current.view, FileView::Markdown | FileView::Text)
                    || panel.visual != line.is_some()
                    || panel
                        .text_content
                        .row_data(0)
                        .is_none_or(|c| c.source != expected)
                {
                    return Err(arx_i18n::tr!("File view changed. Retry the edit").into());
                }
                let (space, id) = address(&key);
                s.change_replica(space, |r| match line {
                    Some(index) => text_editors::edit_line(r, id, &expected, index, &value),
                    None => text_editors::edit_file(r, id, &expected, &value),
                })?;
                s.with_replica(space, |r| {
                    let source = if line.is_some() {
                        r.read_source(arx_collaboration::TextSource::File(id))?
                            .into()
                    } else {
                        value
                    };
                    s.project_text(&mut panel, r, id, source)
                })?;
                if panels.row_data(index).as_ref() != Some(&panel) {
                    panels.set_row_data(index, panel);
                }
                s.sync_status(ui)?;
                Ok(true)
            })
        }
    };
    let indent_edit = edit();
    let weak = ui.as_weak();
    controls.on_indent_source(move |key, before, outdent| {
        let Some((a, c)) = weak
            .upgrade()
            .and_then(|ui| crate::hotkeys::focused_selection(&ui, &before))
        else {
            return (-1, -1);
        };
        let start = before[..a.min(c)].chars().count();
        let end = start + before[a.min(c)..a.max(c)].chars().count();
        let Ok((edits, range)) = arx_collaboration::indent_lines(&before, start..end, outdent)
        else {
            return (-1, -1);
        };
        let mut chars = before.chars();
        let mut value = String::new();
        let mut offset = 0;
        for edit in edits {
            value.extend(chars.by_ref().take(edit.start - offset));
            for _ in edit.clone() {
                chars.next();
            }
            if !outdent {
                value.push('\t');
            }
            offset = edit.end;
        }
        value.extend(chars);
        let byte = |index| {
            value
                .char_indices()
                .nth(index)
                .map_or(value.len(), |(i, _)| i) as i32
        };
        let selection = if a <= c {
            (byte(range.start), byte(range.end))
        } else {
            (byte(range.end), byte(range.start))
        };
        if value == before.as_str() || indent_edit(key, before, None, value.into()) {
            selection
        } else {
            (-1, -1)
        }
    });
    let raw = edit();
    controls.on_edit_file(move |key, before, value| raw(key, before, None, value));
    let line = edit();
    controls.on_edit_markdown_line(move |key, before, index, value| {
        line(key, before, Some(index), value)
    });

    let (state, window) = binding();
    controls.on_redo_file(move |key| update(&state, &window, |s, ui| history(s, ui, &key, true)));
    let (state, window) = binding();
    controls.on_create_file(move |space, name| {
        let create = move |s: &mut Session, ui: &MainWindow| -> Result<()> {
            if !ui.get_vaults().iter().any(|v| v.id == space && v.writable) {
                return Err(arx_i18n::tr!("Choose a writable vault to create a file").into());
            }
            let name = name.trim();
            let extension = arx_collaboration::file_extension(name).unwrap_or("");
            let initial: &[u8] = match s.viewer(extension) {
                FileView::Note => {
                    br#"{"version":1,"doc":{"type":"doc","content":[{"type":"paragraph"}]}}"#
                }
                FileView::Text | FileView::Markdown => b"",
                _ => return Err(arx_i18n::tr!("Enter a supported text extension or .arx").into()),
            };
            let create = |r: &mut Replica| Ok(r.create(name, initial)?);
            let id = if ui.get_mobile() {
                s.commit_action(&space, create)?
            } else {
                s.change_replica(&space, create)?
            };
            ui.set_active_vault(space.clone());
            s.reveal_root(&space);
            s.panels.open(qualified(&space, &id));
            s.remember_phone_file(ui)?;
            s.refresh_tree(ui)?;
            s.refresh_documents(ui)?;
            s.sync_status(ui)?;
            if ui.get_mobile() {
                ui.invoke_show_mobile_file();
            }
            Ok(())
        };
        if window.upgrade().is_some_and(|ui| ui.get_mobile()) {
            run_phone_action(&state, &window, Rc::new(create))
        } else {
            update(&state, &window, |s, ui| create(s, ui).map(|()| true))
        }
    });
    let (state, window) = binding();
    controls.on_contains_file(|files, id| files.iter().any(|file| file == id));
    controls.on_block_actions(move |key, encoded| {
        update(&state, &window, |s, ui| {
            if !focus(s, ui, &key) {
                return Ok(Default::default());
            }
            let (space, id) = address(&key);
            let block = block_id(id, &encoded)?;
            s.with_replica(space, |r| {
                let selection = ui.global::<crate::BlockSelectionControls>();
                let group = selection.get_file() == key && selection.get_ids().row_count() > 0;
                let entry = |id: &str, label: &str| crate::BlockActionEntry {
                    id: id.into(),
                    label: label.into(),
                    insertion: false,
                };
                if group
                    && (selection.get_picking()
                        || selection.invoke_has(key.clone(), encoded.clone(), selection.get_ids()))
                {
                    return Ok(model(vec![
                        entry("group-copy", arx_i18n::tr!("Copy blocks")),
                        entry("group-cut", arx_i18n::tr!("Cut blocks")),
                        entry("group-paste", arx_i18n::tr!("Paste blocks")),
                        entry("group-duplicate", arx_i18n::tr!("Duplicate blocks")),
                        entry("group-up", arx_i18n::tr!("Move up")),
                        entry("group-down", arx_i18n::tr!("Move down")),
                        entry("group-delete", arx_i18n::tr!("Delete blocks")),
                        entry("group-clear", arx_i18n::tr!("Clear selection")),
                    ]));
                }
                let mut actions = block_actions::entries(s.app.services(), r, id, &block)?;
                if let Some(node) = r.open_note_block(id, &block)?
                    && matches!(node.kind.as_str(), "image_block" | "attachment")
                {
                    actions.insert(
                        0,
                        crate::BlockActionEntry {
                            id: "asset-options".into(),
                            label: arx_i18n::tr!("Attachment settings…").into(),
                            insertion: false,
                        },
                    );
                    actions.insert(
                        0,
                        crate::BlockActionEntry {
                            id: "choose-asset".into(),
                            label: arx_i18n::tr!("Choose file…").into(),
                            insertion: false,
                        },
                    );
                }
                if let Some(node) = r.open_note_block(id, &block)?
                    && node.kind == "code_block"
                {
                    let language = node.raw["attrs"]["language"].as_str().unwrap_or("");
                    let label = if language.is_empty() {
                        arx_i18n::tr!("Plain text")
                    } else {
                        arx_editor::syntax::language_label(language)
                    };
                    actions.insert(
                        0,
                        entry(
                            "code-language",
                            &arx_i18n::tr!("Code language · {label}"; label),
                        ),
                    );
                }
                if !block.is_empty() && actions.iter().any(|entry| entry.insertion) {
                    actions.retain(|entry| !entry.insertion);
                    actions.insert(
                        0,
                        crate::BlockActionEntry {
                            insertion: true,
                            label: arx_i18n::tr!("Insert block…").into(),
                            ..Default::default()
                        },
                    );
                }
                if !block.is_empty() {
                    actions.push(entry("group-select", arx_i18n::tr!("Select blocks")));
                }
                if !block.is_empty() {
                    actions.push(crate::BlockActionEntry {
                        id: "copy-block-link".into(),
                        label: arx_i18n::tr!("Copy block link").into(),
                        insertion: false,
                    });
                }
                Ok(model(actions))
            })
        })
    });
    let (state, window) = binding();
    controls.on_run_block_action(move |key, encoded, action| {
        if let Some(action) = action.strip_prefix("group-") {
            if let Some(ui) = window.upgrade() {
                ui.global::<crate::BlockSelectionControls>().invoke_command(
                    key,
                    encoded,
                    action.into(),
                );
            }
            return;
        }
        if action == "copy-block-link" {
            if let Some(ui) = window.upgrade() {
                let url = ui
                    .global::<EditorControls>()
                    .invoke_copy_block_href(key, encoded);
                if !url.is_empty() {
                    ui.invoke_copy_href(url);
                }
            }
            return;
        }
        if action == "asset-options" {
            if let Some(ui) = window.upgrade() {
                ui.global::<EditorControls>()
                    .set_asset_options(crate::ActiveParagraph {
                        file: key,
                        block: encoded,
                    });
            }
            return;
        }
        if action == "choose-asset" {
            if let Some(ui) = window.upgrade() {
                ui.global::<EditorControls>()
                    .invoke_choose_asset(key, encoded);
            }
            return;
        }
        update(&state, &window, |s, ui| {
            if !focus(s, ui, &key) {
                return Ok(());
            }
            let (space, id) = address(&key);
            let block = block_id(id, &encoded)?;
            if action == "code-language" {
                if let Some(node) = s.with_replica(space, |r| Ok(r.open_note_block(id, &block)?))?
                    && node.kind == "code_block"
                {
                    let controls = ui.global::<EditorControls>();
                    controls.set_language_value(
                        node.raw["attrs"]["language"].as_str().unwrap_or("").into(),
                    );
                    controls.set_language_target(crate::ActiveParagraph {
                        file: key,
                        block: encoded,
                    });
                }
                return Ok(());
            }
            let command = block_actions::resolve(s.app.services(), &action)?;
            s.change_replica(space, |r| command.run(r, id, &block))?;
            s.refresh_documents(ui)?;
            s.sync_status(ui)
        })
    });
    let (state, window) = binding();
    controls.on_apply_language(move |file, encoded, language| {
        update(&state, &window, |s, ui| {
            let (space, note) = address(&file);
            let block = block_id(note, &encoded)?;
            s.change_replica(space, |r| {
                let node = r
                    .open_note_block(note, &block)?
                    .ok_or(arx_i18n::tr!("Code block unavailable"))?;
                if node.kind != "code_block" {
                    return Err(arx_i18n::tr!("Code block unavailable").into());
                }
                let language = language.trim();
                if node.raw["attrs"]["language"].as_str().unwrap_or("") != language {
                    r.execute_block(
                        note,
                        arx_collaboration::BlockCommand::SetAttributes {
                            block,
                            attrs: [("language".into(), serde_json::json!(language))]
                                .into_iter()
                                .collect(),
                        },
                    )?;
                }
                Ok(())
            })?;
            s.refresh_documents(ui)?;
            s.sync_status(ui)?;
            Ok(true)
        })
    });
    active_marks::wire(ui);
    ranges::wire(ui, session.clone());
    wire_block_keys(ui, session);
}

fn wire_block_keys(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    use arx_collaboration::{BlockCommand, BlockSelection};
    use serde_json::json;

    let window = ui.as_weak();
    ui.global::<EditorControls>().on_block_key(
        move |key, encoded, action, rendered, anchor, cursor| {
            update(&session, &window, |s, ui| {
                if !focus(s, ui, &key) {
                    return Ok(false);
                }
                let (space, note) = address(&key);
                let id = block_id(note, &encoded)?;
                if matches!(action.as_str(), "previous-text" | "next-text") {
                    if let Some((block, byte)) = s.with_replica(space, |replica| {
                        neighboring_text(
                            replica,
                            note,
                            &id,
                            &rendered,
                            cursor,
                            action == "previous-text",
                        )
                    })? {
                        restore_focus(
                            ui,
                            crate::BlockFocus {
                                file: key.clone(),
                                block: serde_json::to_string(&(note, block))?.into(),
                                anchor: byte,
                                cursor: byte,
                            },
                        );
                        return Ok(true);
                    }
                    return Ok(false);
                }
                let transfer = s.change_replica(space, |replica| {
                    let Some(block) = replica.open_note_block(note, &id)? else {
                        return Ok(None);
                    };
                    if !block.editable_text || block.text != rendered.as_str() {
                        return Ok(None);
                    }
                    let Some((a, c)) = byte_selection(&block.text, anchor, cursor) else {
                        return Ok(None);
                    };
                    let (start, end) = (a.min(c), a.max(c));
                    let selection = BlockSelection::Text {
                        block: id.clone(),
                        start,
                        end,
                    };
                    let response = match action.as_str() {
                        "enter" | "indent" | "outdent" | "after" => {
                            let Some(result) =
                                crate::block_keys::run(replica, note, &id, &action, start, end)?
                            else {
                                return Ok(None);
                            };
                            result
                        }
                        "merge" | "merge-forward"
                            if start == end
                                && !matches!(block.kind.as_str(), "code_block" | "math_block") =>
                        {
                            let backward = action == "merge";
                            if (backward && start != 0)
                                || (!backward && end != block.text.chars().count())
                            {
                                return Ok(None);
                            }
                            let Some((&index, parent)) = block.path.split_last() else {
                                return Ok(None);
                            };
                            let Some(other) =
                                index.checked_add_signed(if backward { -1 } else { 1 })
                            else {
                                return Ok(None);
                            };
                            let Some(other) =
                                replica.note_blocks(note)?.into_iter().find(|candidate| {
                                    candidate.path.split_last() == Some((&other, parent))
                                })
                            else {
                                return Ok(None);
                            };
                            if !other.editable_text
                                || matches!(other.kind.as_str(), "code_block" | "math_block")
                            {
                                return Ok(None);
                            }
                            let (first, second) = if backward {
                                (other.id, id)
                            } else {
                                (id, other.id)
                            };
                            replica.execute_block(note, BlockCommand::Merge { first, second })?
                        }
                        link if link.starts_with("link:")
                            && start != end
                            && !matches!(block.kind.as_str(), "code_block" | "math_block") =>
                        {
                            let href = link[5..].trim();
                            replica.execute_block(
                                note,
                                BlockCommand::SetMark {
                                    enabled: !href.is_empty(),
                                    mark: json!({"type":"link","attrs":{"href":href}}),
                                    selection,
                                },
                            )?
                        }
                        "strong" | "em" | "underline" | "strike" | "code" | "highlight"
                        | "inline_math"
                            if start != end
                                && !matches!(block.kind.as_str(), "code_block" | "math_block") =>
                        {
                            replica.execute_block(
                                note,
                                BlockCommand::SetMark {
                                    enabled: !fully_marked(&block.raw, &action, start, end),
                                    mark: json!({"type": action.as_str()}),
                                    selection,
                                },
                            )?
                        }
                        _ => return Ok(None),
                    };
                    let (first, start, last, end) = match response.selection {
                        Some(BlockSelection::Text { block, start, end }) => {
                            let (a, c) = if a > c { (end, start) } else { (start, end) };
                            (block.clone(), a, block, c)
                        }
                        Some(BlockSelection::Range(range)) => {
                            (range.first, range.start, range.last, range.end)
                        }
                        _ => return Ok(None),
                    };
                    let read = |id: &str| -> Result<String> {
                        Ok(replica
                            .open_note_block(note, id)?
                            .ok_or(arx_i18n::tr!("Block unavailable"))?
                            .text)
                    };
                    let text = read(&first)?;
                    let anchor = ranges::byte(&text, start)?;
                    let cursor = if first == last {
                        ranges::byte(&text, end)?
                    } else {
                        ranges::byte(&read(&last)?, end)?
                    };
                    Ok(Some(crate::BlockRangeFocus {
                        file: key.clone(),
                        anchor_block: serde_json::to_string(&(note, first))?.into(),
                        cursor_block: serde_json::to_string(&(note, last))?.into(),
                        anchor,
                        cursor,
                    }))
                })?;
                let Some(transfer) = transfer else {
                    return Ok(false);
                };
                s.refresh_documents(ui)?;
                s.sync_status(ui)?;
                if transfer.anchor_block == transfer.cursor_block {
                    restore_focus(
                        ui,
                        crate::BlockFocus {
                            file: transfer.file,
                            block: transfer.cursor_block,
                            anchor: transfer.anchor,
                            cursor: transfer.cursor,
                        },
                    );
                } else {
                    ranges::restore_range(ui, transfer);
                }
                Ok(true)
            })
        },
    );
}

pub(super) fn restore_focus(ui: &MainWindow, transfer: crate::BlockFocus) {
    in_active_panel(ui, transfer.file.clone(), move |ui| {
        let controls = ui.global::<EditorControls>();
        controls.set_range_focus(Default::default());
        controls.set_block_focus(transfer);
        controls.set_focus_serial(controls.get_focus_serial().wrapping_add(1));
    });
}

fn neighboring_text(
    replica: &Replica,
    note: &str,
    id: &str,
    rendered: &str,
    cursor: i32,
    backward: bool,
) -> Result<Option<(String, i32)>> {
    let rows = replica.note_blocks(note)?;
    let compatible = |block: &arx_collaboration::NoteBlock| {
        block.editable_text && matches!(block.kind.as_str(), "paragraph" | "heading")
    };
    let Some(block) = rows.iter().find(|block| block.id == id) else {
        return Ok(None);
    };
    let boundary = if backward {
        0
    } else {
        i32::try_from(rendered.len())?
    };
    if !compatible(block) || block.text != rendered || cursor != boundary {
        return Ok(None);
    }
    let Some((&index, parent)) = block.path.split_last() else {
        return Ok(None);
    };
    let Some(next) = index.checked_add_signed(if backward { -1 } else { 1 }) else {
        return Ok(None);
    };
    let Some(target) = rows
        .iter()
        .find(|block| compatible(block) && block.path.split_last() == Some((&next, parent)))
    else {
        return Ok(None);
    };
    let offset = if backward {
        i32::try_from(target.text.len())?
    } else {
        0
    };
    Ok(Some((target.id.clone(), offset)))
}

fn in_active_panel(ui: &MainWindow, file: SharedString, apply: impl FnOnce(&MainWindow) + 'static) {
    let window = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        if let Some(ui) = window.upgrade()
            && ui
                .get_vault_panels()
                .row_data(ui.get_focused_group() as usize)
                .is_some_and(|panel| panel.current.id == file)
        {
            apply(&ui);
        }
    });
}

fn byte_selection(text: &str, anchor: i32, cursor: i32) -> Option<(usize, usize)> {
    let a = text.get(..usize::try_from(anchor).ok()?)?.chars().count();
    let c = text.get(..usize::try_from(cursor).ok()?)?.chars().count();
    Some((a, c))
}

fn fully_marked(raw: &serde_json::Value, mark: &str, start: usize, end: usize) -> bool {
    let mut position = 0;
    for node in raw["content"].as_array().into_iter().flatten() {
        let next = position
            + if node["type"] == "hard_break" {
                1
            } else {
                node["text"].as_str().unwrap_or("").chars().count()
            };
        if next > start
            && position < end
            && !node["marks"]
                .as_array()
                .is_some_and(|marks| marks.iter().any(|value| value["type"] == mark))
        {
            return false;
        }
        position = next;
    }
    position >= end
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod block_key_tests {
    use super::*;
    use slint::{
        LogicalPosition, LogicalSize,
        platform::{Key, PointerEventButton, WindowEvent, update_timers_and_animations},
    };

    #[test]
    fn keyboard_splits_and_merges_in_the_working_note_and_restores_the_caret() -> Result<()> {
        crate::tests::headless()?;
        let temp = tempfile::tempdir()?;
        let session = Rc::new(RefCell::new(Session::open(crate::storage::Store {
            dir: temp.path().into(),
        })?));
        let ui = MainWindow::new()?;
        crate::wire_navigation(&ui, session.clone())?;
        crate::documents::wire(&ui, session.clone())?;
        ui.show()?;
        ui.window().set_size(LogicalSize::new(1060., 740.));
        ui.window()
            .dispatch_event(WindowEvent::WindowActiveChanged(true));
        let note = session.borrow().workspace.note_id.clone();
        let blocks = || {
            session
                .borrow()
                .workspace
                .replica
                .note_blocks(&note)
                .unwrap()
        };
        let count = blocks().len();
        let initial = blocks()[0].id.clone();
        let panel = ui
            .get_vault_panels()
            .row_data(0)
            .expect("initial note panel");
        ui.invoke_edit_vault_block(
            panel.current.id.clone(),
            panel.blocks.row_data(0).unwrap().id,
            "text".into(),
            "а🙂б".into(),
        );

        let position = LogicalPosition::new(420., 192.);
        let button = PointerEventButton::Left;
        ui.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        ui.window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        let key = |text: SharedString| {
            ui.window()
                .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            ui.window()
                .dispatch_event(WindowEvent::KeyReleased { text });
            update_timers_and_animations();
        };
        key(Key::End.into());
        key(Key::LeftArrow.into());
        key(Key::Return.into());
        assert_eq!(blocks().len(), count + 1);
        assert_eq!(blocks()[0].text, "а🙂");
        assert_eq!(blocks()[0].id, initial);
        assert_eq!(blocks()[1].text, "б");
        key("X".into());
        assert_eq!(blocks()[1].text, "Xб");
        key(Key::Home.into());
        key(Key::Backspace.into());
        assert_eq!(blocks().len(), count);
        key("Y".into());
        assert_eq!(blocks()[0].text, "а🙂YXб");
        assert_eq!(blocks()[0].id, initial);

        let hold = |modifier: Key, send: SharedString| {
            ui.window().dispatch_event(WindowEvent::KeyPressed {
                text: modifier.into(),
            });
            key(send);
            ui.window().dispatch_event(WindowEvent::KeyReleased {
                text: modifier.into(),
            });
        };
        key(Key::End.into());
        hold(Key::Shift, Key::LeftArrow.into());
        hold(Key::Control, "b".into());
        hold(Key::Control, "i".into());
        let runs = blocks()[0].raw["content"].as_array().unwrap().clone();
        assert_eq!(runs[0]["text"], "а🙂YX");
        assert_eq!(runs[1]["text"], "б");
        assert!(runs[0]["marks"].is_null());
        let marks = runs[1]["marks"].as_array().unwrap();
        assert!(marks.iter().any(|mark| mark["type"] == "strong"));
        assert!(marks.iter().any(|mark| mark["type"] == "em"));
        key(Key::End.into());
        hold(Key::Shift, Key::Return.into());
        key("Z".into());
        assert_eq!(blocks().len(), count);
        assert_eq!(blocks()[0].text, "а🙂YXб\nZ");
        assert_eq!(blocks()[1].kind, "spreadsheet_embed");

        key(Key::Return.into());
        key("#".into());
        key("#".into());
        key(" ".into());
        assert_eq!(blocks()[1].kind, "heading");
        assert_eq!(blocks()[1].raw["attrs"]["level"], 2);
        hold(Key::Control, "z".into());
        assert_eq!(blocks()[1].text, "##");
        key(" ".into());
        key("План".into());
        assert_eq!(blocks()[1].text, "План");
        key(Key::Return.into());
        key("[".into());
        key("]".into());
        key(" ".into());
        key("Проверить".into());
        assert_eq!(blocks()[2].kind, "task_list");
        assert_eq!(blocks()[3].raw["attrs"]["checked"], false);
        assert_eq!(blocks()[4].text, "Проверить");
        let heading = blocks()[1].id.clone();
        let encoded: SharedString = serde_json::to_string(&(&note, &heading))?.into();
        let file = panel.current.id;
        let controls = ui.global::<EditorControls>();
        let actions = controls.invoke_block_actions(file.clone(), encoded.clone());
        assert!(actions.iter().any(|entry| entry.id == "heading-level-3"));
        assert!(!actions.iter().any(|entry| entry.id == "heading-level-2"));
        controls.invoke_run_block_action(file.clone(), encoded, "heading-level-3".into());
        assert_eq!(blocks()[1].id, heading);
        assert_eq!(blocks()[1].text, "План");
        assert_eq!(blocks()[1].raw["attrs"]["level"], 3);
        ui.invoke_undo_file(file);
        assert_eq!(blocks()[1].raw["attrs"]["level"], 2);
        Ok(())
    }
}
