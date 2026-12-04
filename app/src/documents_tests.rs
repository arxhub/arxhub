use crate::documents::wire;
use crate::*;
use crate::{storage::Store, tests::headless};

fn field_at(rows: &ModelRc<crate::FieldRow>, row: usize, column: usize) -> crate::BlockField {
    rows.row_data(row).unwrap().fields.row_data(column).unwrap()
}

#[test]
fn both_frames_edit_markdown_and_code_blocks_in_their_own_vault() -> Result<()> {
    headless()?;
    for mobile in [false, true] {
        let temp = tempfile::tempdir()?;
        let store = Store {
            dir: temp.path().into(),
        };
        let session = Rc::new(RefCell::new(Session::open(store.clone())?));
        let ui = MainWindow::new()?;
        ui.set_mobile(mobile);
        wire(&ui, session.clone())?;
        let space = session.borrow_mut().create_vault(&ui, "Личное")?;
        let controls = ui.global::<EditorControls>();
        let panel = || ui.get_vault_panels().row_data(0).unwrap();
        assert!(controls.invoke_create_file(space.as_str().into(), "Идея.md".into()));
        let file = panel().current.id;
        let content = || panel().text_content.row_data(0).unwrap();
        assert!(panel().visual);
        controls.invoke_set_visual(file.clone(), false);
        let source = "# Идея\r\n**текст**\r\n";
        assert!(controls.invoke_edit_file(file.clone(), "".into(), source.into()));
        controls.invoke_set_visual(file.clone(), true);
        assert_eq!(content().preview_rows.row_data(1).unwrap().text, "текст");
        assert!(controls.invoke_edit_markdown_line(
            file.clone(),
            source.into(),
            1,
            "**новый текст**".into()
        ));
        assert!(!controls.invoke_edit_file(file.clone(), source.into(), "expired".into()));
        assert_eq!(content().source, "# Идея\r\n**новый текст**\r\n");
        ui.invoke_undo_file(file.clone());
        assert_eq!(content().source, source);
        controls.invoke_redo_file(file.clone());
        let markdown = content().source;
        assert!(controls.invoke_create_file(space.as_str().into(), "Код.arx".into()));
        let note = panel().current.id;
        let paragraph = panel().blocks.row_data(0).unwrap().id;
        let actions = controls.invoke_block_actions(note.clone(), paragraph.clone());
        assert_eq!(actions.iter().filter(|entry| entry.insertion).count(), 1);
        assert!(
            ui.global::<SlashPicker>()
                .invoke_candidates("code".into())
                .iter()
                .any(|entry| entry.id == "insert-code")
        );
        controls.invoke_run_block_action(note.clone(), paragraph, "insert-code".into());
        let code = panel().blocks.row_data(1).expect("inserted code block");
        assert_eq!(code.kind, "code_block");
        ui.invoke_edit_vault_block(
            note.clone(),
            code.id.clone(),
            "text".into(),
            "fn main() {}".into(),
        );
        controls.invoke_run_block_action(note.clone(), code.id.clone(), "code-language".into());
        assert_eq!(controls.get_language_target().block, code.id);
        assert!(controls.invoke_apply_language(note.clone(), code.id.clone(), "rust".into()));
        let lang = || {
            controls
                .invoke_block_actions(note.clone(), code.id.clone())
                .iter()
                .find(|a| a.id == "code-language")
                .unwrap()
                .label
        };
        assert_eq!(lang(), "Code language · Rust");
        ui.invoke_undo_file(note.clone());
        assert_eq!(lang(), "Code language · Plain text");
        controls.invoke_redo_file(note.clone());
        controls.invoke_run_block_action(note.clone(), code.id.clone(), "move-up".into());
        assert_eq!(panel().blocks.row_data(0).unwrap().id, code.id);
        assert_eq!(
            field_at(&panel().blocks.row_data(0).unwrap().rows, 0, 0).value,
            "fn main() {}"
        );
        controls.invoke_run_block_action(note.clone(), code.id.clone(), "insert-table".into());
        let table = || panel().blocks.iter().find(|b| b.kind == "table").unwrap();
        assert!(!table().table_full_width);
        controls.invoke_run_block_action(note.clone(), table().id, "table-stretch".into());
        assert!(table().table_full_width);
        controls.invoke_run_block_action(note.clone(), table().id, "table-fit".into());
        assert!(!table().table_full_width);
        ui.invoke_undo_file(note.clone());
        assert!(table().table_full_width);
        ui.invoke_open_file(file.clone());
        assert!(panel().visual);
        assert_eq!(content().source, markdown);
        session.borrow_mut().save()?;
        session.borrow().sync_status(&ui)?;
        assert_eq!(controls.get_dirty_files().row_count(), 0);
        let restored = Session::open(store)?;
        let replica = &restored.documents.local[&space].replica;
        assert_eq!(
            replica.file(file.split_once('/').unwrap().1)?,
            markdown.as_bytes()
        );
        let blocks = replica.note_blocks(note.split_once('/').unwrap().1)?;
        assert_eq!(blocks[0].raw["attrs"]["language"], "rust");
        assert_eq!(
            blocks.iter().find(|b| b.kind == "table").unwrap().raw["attrs"]["fullWidth"],
            true
        );
        assert_eq!(
            replica.note_blocks(note.split_once('/').unwrap().1)?[0].text,
            "fn main() {}"
        );
    }
    Ok(())
}

#[test]
fn tab_names_and_unsaved_files_follow_open_documents() -> Result<()> {
    headless()?;
    let temp = tempfile::tempdir()?;
    let store = Store {
        dir: temp.path().into(),
    };
    let session = Rc::new(RefCell::new(Session::open(store.clone())?));
    let ui = MainWindow::new()?;
    wire(&ui, session.clone())?;
    let controls = ui.global::<EditorControls>();
    let panel = || ui.get_vault_panels().row_data(0).unwrap();
    let space = session.borrow_mut().create_vault(&ui, "Архив")?;
    let create = |space: &str, path: &str| {
        assert!(controls.invoke_create_file(space.into(), path.into()));
        panel().current
    };
    let first = create(&space, "Север/План.md");
    assert_eq!(first.label, "План.md");
    assert_eq!(first.path, "Север/План.md");
    let other = create(&space, "Север/Отчёт.md");
    assert_eq!(other.label, "Отчёт.md");
    let second = create(&space, "Юг/План.md");
    assert_eq!(second.label, "План.md · Юг");
    let another = session.borrow_mut().create_vault(&ui, "Личное")?;
    let third = create(&another, "Север/План.md");
    assert_eq!(third.label, "План.md · Личное / Север");
    let first_tab = panel().tabs.iter().find(|t| t.id == first.id).unwrap();
    assert_eq!(first_tab.label, "План.md · Архив / Север");
    session.borrow_mut().save()?;
    session.borrow().sync_status(&ui)?;
    ui.invoke_open_file(first.id.clone());
    assert!(controls.invoke_edit_markdown_line(first.id.clone(), "".into(), 0, "север".into()));
    ui.invoke_open_file(second.id.clone());
    assert!(controls.invoke_edit_markdown_line(second.id.clone(), "".into(), 0, "юг".into()));
    let dirty = controls.get_dirty_files();
    assert_eq!(dirty.row_count(), 2);
    assert!(dirty.iter().any(|id| id == first.id));
    assert!(dirty.iter().any(|id| id == second.id));
    session.borrow_mut().save()?;
    session.borrow().sync_status(&ui)?;
    assert_eq!(controls.get_dirty_files().row_count(), 0);
    let stale = Rc::new(RefCell::new(Session::open(store)?));
    let second_window = MainWindow::new()?;
    wire(&second_window, stale.clone())?;
    second_window.invoke_open_file(first.id.clone());
    let other_editor = second_window.global::<EditorControls>();
    assert!(other_editor.invoke_edit_markdown_line(
        first.id.clone(),
        "север".into(),
        0,
        "черновик".into()
    ));
    assert!(controls.invoke_edit_markdown_line(
        second.id.clone(),
        "юг".into(),
        0,
        "записано".into()
    ));
    session.borrow_mut().save()?;
    assert!(stale.borrow_mut().save().is_err());
    stale.borrow().sync_status(&second_window)?;
    assert!(
        other_editor
            .get_dirty_files()
            .iter()
            .any(|key| key == first.id)
    );
    Ok(())
}

#[test]
fn separate_views_share_cells_and_drafts_even_when_the_viewer_is_disabled() -> Result<()> {
    headless()?;
    let temp = tempfile::tempdir()?;
    let store = Store {
        dir: temp.path().into(),
    };
    let session = Rc::new(RefCell::new(Session::open(store.clone())?));
    let ui = MainWindow::new()?;
    let note = session.borrow().workspace.note_id.clone();
    let book = session.borrow().workspace.workbook_id.clone();

    wire(&ui, session.clone())?;
    let paragraph = ui
        .get_vault_panels()
        .row_data(0)
        .unwrap()
        .blocks
        .row_data(0)
        .unwrap();
    let field = field_at(&paragraph.rows, 0, 0);
    ui.invoke_edit_vault_block(
        note.as_str().into(),
        paragraph.id,
        field.key,
        "Черновик поездки".into(),
    );
    ui.invoke_open_file(book.as_str().into());
    ui.invoke_split_right();
    ui.invoke_open_file(note.as_str().into());
    assert_eq!(ui.get_vault_panels().row_count(), 2);
    assert_eq!(
        ui.get_vault_panels().row_data(0).unwrap().current.view,
        FileView::Note
    );
    assert_eq!(
        ui.get_vault_panels().row_data(1).unwrap().current.view,
        FileView::Workbook
    );
    let embedded = ui
        .get_vault_panels()
        .row_data(0)
        .unwrap()
        .blocks
        .iter()
        .find(|block| block.kind == arx_editor::SHEET_BLOCK)
        .unwrap();
    ui.invoke_edit_vault_cell(book.as_str().into(), "B2".into(), "17".into());
    assert_eq!(ui.get_focused_group(), 1);
    assert_eq!(field_at(&embedded.rows, 1, 1).value, "17");
    ui.invoke_undo_file(book.as_str().into());
    assert_eq!(
        field_at(&ui.get_vault_panels().row_data(1).unwrap().sheet.rows, 1, 1).value,
        "3"
    );
    ui.invoke_edit_vault_cell(book.as_str().into(), "B2".into(), "19".into());

    session.borrow_mut().toggle()?;
    session.borrow().refresh_documents(&ui)?;
    assert_eq!(
        ui.get_vault_panels().row_data(1).unwrap().current.view,
        FileView::Unavailable
    );
    ui.invoke_edit_vault_cell(book.as_str().into(), "B2".into(), "forbidden".into());
    session.borrow_mut().toggle()?;
    session.borrow().refresh_documents(&ui)?;
    assert_eq!(
        field_at(&ui.get_vault_panels().row_data(1).unwrap().sheet.rows, 1, 1).value,
        "19"
    );
    ui.invoke_close_tab(book.as_str().into());
    assert_eq!(ui.get_vault_panels().row_count(), 1);
    session.borrow_mut().save()?;
    let reopened = Session::open(store)?;
    let saved_blocks = reopened.blocks()?;
    let text = saved_blocks.row_data(0).unwrap();
    let sheet = saved_blocks
        .iter()
        .find(|block| block.kind == arx_editor::SHEET_BLOCK)
        .unwrap();
    assert_eq!(field_at(&text.rows, 0, 0).value, "Черновик поездки");
    assert_eq!(field_at(&sheet.rows, 1, 1).value, "19");
    Ok(())
}

#[test]
fn link_uses_its_own_space_and_stable_document_id_then_returns_to_source_block() -> Result<()> {
    headless()?;
    let temp = tempfile::tempdir()?;
    let session = Rc::new(RefCell::new(Session::open(Store {
        dir: temp.path().into(),
    })?));
    let ui = MainWindow::new()?;
    wire(&ui, session.clone())?;
    let target=br#"{"version":1,"documentId":"target-id","doc":{"type":"doc","content":[{"type":"paragraph","attrs":{"arxId":"target-block"},"content":[{"type":"text","text":"read here"}]}]}}"#;
    let source=br##"{"version":1,"doc":{"type":"doc","content":[{"type":"paragraph","attrs":{"arxId":"source-block"},"content":[{"type":"text","text":"Target","marks":[{"type":"link","attrs":{"href":"/Target.arx#block=target-block&document=target-id"}}]}]}]}}"##;
    let mut paths = Vec::new();
    for label in ["Личное", "Работа"] {
        let space = session.borrow_mut().create_vault(&ui, label)?;
        let mut s = session.borrow_mut();
        let r = &mut s.documents.local.get_mut(&space).unwrap().replica;
        let src = r.create("Inbox.arx", source)?;
        let dst = r.create("Target.arx", target)?;
        r.rename(&dst, "Renamed.arx")?;
        paths.push((format!("{space}/{src}"), format!("{space}/{dst}")));
    }
    let (src, dst) = &paths[1];
    ui.invoke_open_file(src.as_str().into());
    let link = ui
        .get_vault_panels()
        .row_data(0)
        .unwrap()
        .blocks
        .row_data(0)
        .unwrap();
    assert_eq!(link.kind, "document_link");
    ui.invoke_edit_vault_block(
        src.as_str().into(),
        link.id.clone(),
        "open-link".into(),
        "".into(),
    );
    let panel = ui.get_vault_panels().row_data(0).unwrap();
    assert_eq!(panel.current.id, dst.as_str());
    assert_eq!(panel.target, panel.blocks.row_data(0).unwrap().id);
    assert!(ui.invoke_back_document_link());
    let panel = ui.get_vault_panels().row_data(0).unwrap();
    assert_eq!(panel.current.id, src.as_str());
    assert_eq!(panel.target, link.id);
    Ok(())
}

#[test]
fn third_party_block_can_be_inserted_edited_and_reopened_in_both_frames() -> Result<()> {
    use serde_json::json;
    fn custom() -> ServicePlugin {
        ServicePlugin::new("weather", |ctx| {
            register_compose_block(
                ctx,
                "weather.day",
                BlockAction::insert(
                    40,
                    "Погода",
                    || json!({"type":"weather.day","attrs":{"city":"Калининград"}}),
                ),
                ComposeBlockHandlers {
                    draw: |_, b| {
                        Ok((
                            "Прогноз".into(),
                            vec![FieldRow {
                                fields: model(vec![field(
                                    "city",
                                    "Город",
                                    b.item.raw["attrs"]["city"].as_str().unwrap_or(""),
                                )]),
                            }],
                        ))
                    },
                    edit: |r, b, key, value| {
                        if key != "city" {
                            return Err("Поле недоступно".into());
                        }
                        r.execute_block(
                            b.note,
                            arx_collaboration::BlockCommand::SetAttributes {
                                block: b.item.id.clone(),
                                attrs: [(key.into(), json!(value))].into_iter().collect(),
                            },
                        )?;
                        Ok(())
                    },
                },
            )
        })
        .contributes::<BlockAction>()
        .contributes::<ComposeBlockHandlers>()
    }
    headless()?;
    for mobile in [false, true] {
        let temp = tempfile::tempdir()?;
        let store = Store {
            dir: temp.path().into(),
        };
        let session = Rc::new(RefCell::new(Session::open_with_plugins(
            store.clone(),
            &[custom],
        )?));
        let ui = MainWindow::new()?;
        ui.set_mobile(mobile);
        wire(&ui, session.clone())?;
        let space = session.borrow_mut().create_vault(&ui, "Маршруты")?;
        let controls = ui.global::<EditorControls>();
        assert!(controls.invoke_create_file(space.as_str().into(), "Поход.arx".into()));
        let panel = || ui.get_vault_panels().row_data(0).unwrap();
        let file = panel().current.id;
        let paragraph = panel().blocks.row_data(0).unwrap().id;
        assert_eq!(
            ui.global::<SlashPicker>()
                .invoke_candidates("Погода".into())
                .row_count(),
            1
        );
        controls.invoke_run_block_action(file.clone(), paragraph, "weather.day".into());
        let weather = panel()
            .blocks
            .iter()
            .find(|r| r.kind == "weather.day")
            .unwrap();
        assert!(weather.extension_view);
        assert_eq!(field_at(&weather.rows, 0, 0).value, "Калининград");
        ui.invoke_edit_vault_block(file.clone(), weather.id, "city".into(), "Псков".into());
        assert_eq!(
            field_at(
                &panel()
                    .blocks
                    .iter()
                    .find(|r| r.kind == "weather.day")
                    .unwrap()
                    .rows,
                0,
                0
            )
            .value,
            "Псков"
        );
        session.borrow_mut().toggle()?;
        session.borrow_mut().save()?;
        let restored = Session::open_with_plugins(store, &[custom])?;
        let replica = &restored.documents.local[&space].replica;
        assert_eq!(
            replica
                .note_blocks(file.split_once('/').unwrap().1)?
                .iter()
                .find(|b| b.kind == "weather.day")
                .unwrap()
                .raw["attrs"]["city"],
            "Псков"
        );
        assert!(shared::views(restored.app.services()).contains_key("weather.day"));
    }
    Ok(())
}

#[test]
fn slash_columns_focus_the_first_child_and_the_handle_unwraps_the_group() -> Result<()> {
    headless()?;
    let temp = tempfile::tempdir()?;
    let store = Store {
        dir: temp.path().into(),
    };
    let session = Rc::new(RefCell::new(Session::open(store)?));
    let ui = MainWindow::new()?;
    wire(&ui, session.clone())?;
    let panel = || ui.get_vault_panels().row_data(0).unwrap();
    let file = panel().current.id;
    let first = panel().blocks.row_data(0).unwrap().id;
    let query = "/two columns";
    ui.invoke_edit_vault_block(file.clone(), first.clone(), "text".into(), query.into());
    let slash = ui.global::<SlashPicker>();
    let action = slash.invoke_candidates(query.into()).row_data(0).unwrap();
    assert_eq!(action.id, "insert-columns");
    assert!(slash.invoke_apply(file.clone(), first, query.into(), false, action.id));
    let rows = panel().blocks;
    let left = rows.row_data(0).unwrap();
    let right = rows.row_data(1).unwrap();
    assert_eq!(left.column_ranges.row_count(), 2);
    assert_eq!(right.column_index, 1);
    let controls = ui.global::<EditorControls>();
    slint::platform::update_timers_and_animations();
    assert_eq!(controls.get_block_focus().block, left.id);
    let sizes = controls.invoke_column_sizes(left.column_ranges.clone(), 640., 96.);
    assert_eq!(sizes.row_data(0).unwrap().width, 320.);
    assert!(controls.invoke_resize_columns(
        file.clone(),
        left.column_group.clone(),
        left.column_ranges.clone(),
        sizes.clone(),
        0,
        100.
    ));
    let resized = panel().blocks.row_data(0).unwrap().column_ranges;
    let resized = controls.invoke_column_sizes(resized, 640., 96.);
    assert!((resized.row_data(0).unwrap().width - 420.).abs() < 0.01);
    assert!(
        !controls.invoke_resize_columns(
            file.clone(),
            left.column_group.clone(),
            left.column_ranges.clone(),
            sizes,
            0,
            30.
        ),
        "stale drag"
    );
    ui.invoke_undo_file(file.clone());
    assert_eq!(panel().blocks.row_data(0).unwrap().column_weight, 1.);
    ui.invoke_edit_vault_block(file.clone(), right.id.clone(), "text".into(), "Темп".into());
    assert!(
        controls
            .invoke_block_actions(file.clone(), right.id.clone())
            .iter()
            .any(|action| action.id == "unwrap-columns")
    );
    controls.invoke_run_block_action(file.clone(), right.id.clone(), "unwrap-columns".into());
    let flat = panel().blocks.row_data(0).unwrap();
    assert!(flat.column_group.is_empty());
    assert_eq!(flat.paragraphs.row_data(1).unwrap().id, right.id);
    assert_eq!(flat.paragraph_text, "\nТемп");
    ui.invoke_undo_file(file);
    assert_eq!(
        panel()
            .blocks
            .row_data(0)
            .unwrap()
            .column_ranges
            .row_count(),
        2
    );
    Ok(())
}

#[test]
fn page_properties_follow_the_file_and_stay_out_of_the_editable_body() -> Result<()> {
    headless()?;
    for mobile in [false, true] {
        let temp = tempfile::tempdir()?;
        let store = Store {
            dir: temp.path().into(),
        };
        let session = Rc::new(RefCell::new(Session::open(store.clone())?));
        let ui = MainWindow::new()?;
        ui.set_mobile(mobile);
        wire(&ui, session.clone())?;
        let space = session.borrow_mut().create_vault(&ui, "Дневник")?;
        let controls = ui.global::<EditorControls>();
        assert!(controls.invoke_create_file(space.as_str().into(), "План.arx".into()));
        let panel = || ui.get_vault_panels().row_data(0).unwrap();
        let file = panel().current.id;
        let change = |key: &str, old: &str, value: &str| {
            controls.invoke_page_property(file.clone(), key.into(), 0, old.into(), value.into())
        };
        assert!(change("create", "", ""));
        assert!(change("favorite", "", "true"));
        assert!(change("tag-add", "", "Идея"));
        assert!(change("field-add", "", ""));
        assert!(change("key", "", "Место"));
        assert!(change("value", "", "Берег"));
        let para = panel().blocks.row_data(0).unwrap();
        assert_eq!(para.kind, "paragraph");
        ui.invoke_edit_vault_block(file.clone(), para.id, "text".into(), "У воды".into());
        assert_eq!(panel().blocks.row_count(), 1);
        assert!(panel().properties.favorite);
        assert_eq!(field_at(&panel().properties.rows, 1, 0).value, "Берег");
        assert!(controls.invoke_create_file(space.as_str().into(), "Пустая.arx".into()));
        assert!(panel().properties.id.is_empty());
        ui.invoke_open_file(file.clone());
        assert_eq!(field_at(&panel().properties.rows, 0, 0).value, "Идея");
        session.borrow_mut().save()?;
        let restored = Session::open(store)?;
        let replica = &restored.documents.local[&space].replica;
        let blocks = replica.note_blocks(file.split_once('/').unwrap().1)?;
        assert_eq!(blocks[0].kind, "properties");
        assert_eq!(blocks[0].raw["attrs"]["fields"][0]["key"], "Место");
        assert_eq!(blocks[1].text, "У воды");
    }
    Ok(())
}

#[test]
fn link_picker_searches_this_vault_and_follows_a_renamed_target() -> Result<()> {
    headless()?;
    let temp = tempfile::tempdir()?;
    let session = Rc::new(RefCell::new(Session::open(Store {
        dir: temp.path().into(),
    })?));
    let ui = MainWindow::new()?;
    wire(&ui, session.clone())?;
    let space = session.borrow_mut().create_vault(&ui, "Маршруты")?;
    let controls = ui.global::<EditorControls>();
    let panel = || ui.get_vault_panels().row_data(0).unwrap();
    assert!(controls.invoke_create_file(space.as_str().into(), "Карта #1.arx".into()));
    let target = panel().current.id;
    assert!(controls.invoke_create_file(space.as_str().into(), "Планы.arx".into()));
    let file = panel().current.id;
    let result = controls.invoke_link_targets(file.clone(), "карта".into());
    assert_eq!(result.row_count(), 1);
    let entry = result.row_data(0).unwrap();
    assert!(entry.href.contains("%23"));
    let first = panel().blocks.row_data(0).unwrap().id;
    ui.invoke_edit_vault_block(file.clone(), first.clone(), "text".into(), "Карта".into());
    assert!(controls.invoke_block_key(
        file.clone(),
        first.clone(),
        format!("link:{}", entry.href).into(),
        "Карта".into(),
        0,
        "Карта".len() as i32
    ));
    session
        .borrow_mut()
        .documents
        .local
        .get_mut(&space)
        .unwrap()
        .replica
        .rename(target.split_once('/').unwrap().1, "Новая карта.arx")?;
    controls.invoke_open_inline_link(file, first, 1);
    assert_eq!(panel().current.id, target);
    assert_eq!(panel().current.path, "Новая карта.arx");
    Ok(())
}

#[test]
fn dragging_the_last_paragraph_to_another_column_keeps_both_columns_editable() -> Result<()> {
    headless()?;
    let temp = tempfile::tempdir()?;
    let session = Rc::new(RefCell::new(Session::open(Store {
        dir: temp.path().into(),
    })?));
    let ui = MainWindow::new()?;
    wire(&ui, session.clone())?;
    let space = session.borrow_mut().create_vault(&ui, "Колонки")?;
    let controls = ui.global::<EditorControls>();
    let panel = || ui.get_vault_panels().row_data(0).unwrap();
    assert!(controls.invoke_create_file(space.as_str().into(), "План.arx".into()));
    let file = panel().current.id;
    let first = panel().blocks.row_data(0).unwrap();
    assert!(ui.global::<SlashPicker>().invoke_apply(
        file.clone(),
        first.id,
        "".into(),
        false,
        "insert-columns".into()
    ));
    let left = panel().blocks.row_data(0).unwrap();
    let right = panel().blocks.row_data(1).unwrap();
    ui.invoke_edit_vault_block(file.clone(), left.id.clone(), "text".into(), "Карта".into());
    let dragged =
        controls.invoke_drag_block(file.clone(), left.drag_scope, left.id, Default::default());
    assert!(controls.invoke_can_drop_block(
        dragged.clone(),
        file.clone(),
        right.drag_scope,
        right.id.clone()
    ));
    assert!(controls.invoke_move_block(dragged, file.clone(), right.id, true));
    let columns = || -> Result<Vec<Vec<String>>> {
        let s = session.borrow();
        let raw: serde_json::Value = serde_json::from_slice(
            &s.documents.local[&space]
                .replica
                .file(file.split_once('/').unwrap().1)?,
        )?;
        Ok(raw["doc"]["content"][0]["content"]
            .as_array()
            .unwrap()
            .iter()
            .map(|column| {
                column["content"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p["content"][0]["text"].as_str().unwrap_or("").to_owned())
                    .collect()
            })
            .collect())
    };
    assert_eq!(columns()?, vec![vec![""], vec!["", "Карта"]]);
    ui.invoke_undo_file(file.clone());
    assert_eq!(columns()?, vec![vec!["Карта"], vec![""]]);
    Ok(())
}

#[test]
fn syntax_roles_match_across_files_fences_and_note_blocks() -> Result<()> {
    headless()?;
    let temp = tempfile::tempdir()?;
    let session = Rc::new(RefCell::new(Session::open(Store {
        dir: temp.path().into(),
    })?));
    let ui = MainWindow::new()?;
    wire(&ui, session.clone())?;
    let vault = session.borrow_mut().create_vault(&ui, "Код")?;
    for (ext, language, code) in [
        ("json", "JSON", r#"{"ключ": [42, true, "🙂"]}"#),
        ("tsx", "tsx", "const el = <i>{42}</i>;"),
        ("py", "python", "значение = 42"),
        ("toml", "toml", "value = 42"),
    ] {
        let (file, md, note) = {
            let mut s = session.borrow_mut();
            let r = &mut s.documents.local.get_mut(&vault).unwrap().replica;
            let note = serde_json::json!({"version":1,"doc":{"type":"doc","content":[
                {"type":"code_block","attrs":{"language":language},"content":[{"type":"text","text":code}]}
            ]}});
            (
                r.create(&format!("sample.{ext}"), code.as_bytes())?,
                r.create(
                    &format!("{ext}.md"),
                    format!("~~~{language}\r\n{code}\r\n~~~").as_bytes(),
                )?,
                r.create(&format!("{ext}.arx"), &serde_json::to_vec(&note)?)?,
            )
        };
        let open = |id: &str| {
            ui.invoke_open_file(format!("{vault}/{id}").into());
            ui.get_vault_panels().row_data(0).unwrap()
        };
        let roles =
            |runs: ModelRc<InlineRun>| runs.iter().map(|r| (r.text, r.syntax)).collect::<Vec<_>>();
        let standalone = roles(open(&file).text_content.row_data(0).unwrap().source_runs);
        assert!(
            standalone
                .iter()
                .any(|(s, role)| s == "42" && *role == SyntaxRole::Number)
        );
        assert_eq!(
            roles(
                open(&md)
                    .text_content
                    .row_data(0)
                    .unwrap()
                    .preview_rows
                    .row_data(1)
                    .unwrap()
                    .runs
            ),
            standalone
        );
        assert_eq!(
            roles(open(&note).blocks.row_data(0).unwrap().runs),
            standalone
        );
    }
    Ok(())
}

#[test]
fn phone_commits_a_linked_task_without_saving_either_text_draft() -> Result<()> {
    headless()?;
    let temp = tempfile::tempdir()?;
    let store = Store {
        dir: temp.path().into(),
    };
    let session = Rc::new(RefCell::new(Session::open(store.clone())?));
    let ui = MainWindow::new()?;
    ui.set_mobile(true);
    wire(&ui, session.clone())?;
    let space = session.borrow_mut().create_vault(&ui, "Phone")?;
    let paragraph = serde_json::json!({"type":"paragraph","attrs":{"arxId":"p"},"content":[{"type":"text","text":"saved"}]});
    let document = |content| {
        serde_json::to_vec(&serde_json::json!({"version":1,"doc":{"type":"doc","content":content}}))
    };
    let (source, host) = {
        let mut s = session.borrow_mut();
        let v = s.documents.local.get_mut(&space).unwrap();
        let source = v.replica.create("Shopping.arx", &document(serde_json::json!([
            paragraph, {"type":"task_list","content":[{"type":"task_item","attrs":{"arxId":"task","checked":false},"content":[{"type":"paragraph"}]}]}
        ]))?)?;
        let host = v.replica.create(
            "Recipe.arx",
            &document(serde_json::json!([paragraph,
                {"type":"live_block","attrs":{"arxId":"embed","object":source,"block":"task"}}
            ]))?,
        )?;
        v.dirty = true;
        v.save(&store)?;
        (source, host)
    };
    let panel = || ui.get_vault_panels().row_data(0).unwrap();
    for id in [&source, &host] {
        ui.invoke_open_file(format!("{space}/{id}").into());
        ui.invoke_edit_vault_block(
            panel().current.id,
            panel().blocks.row_data(0).unwrap().id,
            "text".into(),
            "draft".into(),
        );
    }
    let linked = || {
        panel()
            .blocks
            .iter()
            .find(|row| row.kind == "live_block")
            .unwrap()
    };
    let embed = linked();
    let files = store
        .dir
        .join("vaults")
        .join(format!("arxhub.vault.v1.{space}"));
    let moved = store.dir.join("temporarily-unavailable");
    std::fs::rename(&files, &moved)?;
    assert!(!ui.global::<EditorControls>().invoke_edit_live_field(
        panel().current.id,
        embed.id,
        embed.live_source,
        embed.live_revision,
        "".into(),
        "checked".into(),
        "true".into()
    ));
    assert!(ui.get_phone_action_failed());
    assert!(!linked().live_checked);
    std::fs::rename(&moved, &files)?;
    ui.invoke_retry_phone_action();
    assert!(!ui.get_phone_action_failed());
    assert!(linked().live_checked);
    let restored = Session::open(store)?;
    let durable = &restored.documents.local[&space].replica;
    for id in [&source, &host] {
        assert_eq!(durable.open_note_block(id, "p")?.unwrap().text, "saved");
        assert_eq!(
            session.borrow().documents.local[&space]
                .replica
                .open_note_block(id, "p")?
                .unwrap()
                .text,
            "draft"
        );
    }
    assert_eq!(
        durable.open_note_block(&source, "task")?.unwrap().raw["attrs"]["checked"],
        true
    );
    ui.invoke_undo_file(panel().current.id);
    assert!(!linked().live_checked);
    Ok(())
}
