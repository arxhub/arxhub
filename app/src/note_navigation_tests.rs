use super::*;
use crate::{storage::Store, tests::headless};
use serde_json::json;
use slint::SharedString;

fn document(content: Value) -> Vec<u8> {
    serde_json::to_vec(&json!({"version":1,"doc":{"type":"doc","content":content}})).unwrap()
}

#[test]
fn search_heading_link_and_live_edits_use_stable_block_addresses() -> Result<()> {
    headless()?;
    for mobile in [false, true] {
        let temp = tempfile::tempdir()?;
        let s = Rc::new(RefCell::new(Session::open(Store {
            dir: temp.path().into(),
        })?));
        let ui = MainWindow::new()?;
        ui.set_mobile(mobile);
        super::super::wire(&ui, s.clone())?;
        let space = s.borrow_mut().create_vault(&ui, "Мои заметки")?;
        let (src, host) = {
            let mut session = s.borrow_mut();
            let r = &mut session.documents.local.get_mut(&space).unwrap().replica;
            let src=r.create("Расчёт #1.arx",&document(json!([
                    {"type":"heading","attrs":{"level":2,"arxId":"h"},"content":[{"type":"text","text":"Глава"}]},
                    {"type":"section","attrs":{"arxId":"fold","title":"Подробности"},"content":[
                        {"type":"paragraph","attrs":{"arxId":"p &β"},"content":[{"type":"text","text":"🌿 ТЕСТ и тест"}]}]}
                ])))?;
            let link = href("Расчёт #1.arx", &src, "p &β");
            let host=r.create("Работа.arx",&document(json!([
                    {"type":"paragraph","attrs":{"arxId":"back"},"content":[{"type":"text","text":"Перейти","marks":[{"type":"link","attrs":{"href":link}}]}]},
                    {"type":"live_block","attrs":{"arxId":"embed"}}
                ])))?;
            r.rename(&src, "Обновлено.arx")?;
            assert_eq!(resolve_href(r, &link)?, (src.clone(), "p &β".into()));
            (src, host)
        };
        let src_key: SharedString = qualified(&space, &src).into();
        let host_key: SharedString = qualified(&space, &host).into();
        let embed: SharedString = serde_json::to_string(&(&host, "embed"))?.into();
        let ctl = ui.global::<EditorControls>();
        let panel = || ui.get_vault_panels().row_data(0).unwrap();
        let live = || {
            panel()
                .blocks
                .iter()
                .find(|r| r.kind == "live_block")
                .unwrap()
        };
        let current_field = || live().rows.row_data(0).unwrap().fields.row_data(0).unwrap();
        ui.invoke_open_file(src_key.clone());
        let outline = ctl.invoke_doc_hits(src_key.clone(), "outline".into(), "".into(), "".into());
        assert_eq!(outline.row_count(), 1);
        assert_eq!(outline.row_data(0).unwrap().depth, 2);
        let matches = ctl.invoke_doc_hits(src_key.clone(), "find".into(), "тест".into(), "".into());
        assert_eq!(matches.row_count(), 2);
        let folded = serde_json::to_string(&(&src, "fold"))?;
        ui.invoke_edit_vault_block(
            src_key.clone(),
            folded.into(),
            "toggle-section".into(),
            "".into(),
        );
        assert!(
            !panel()
                .blocks
                .iter()
                .any(|b| b.id.as_str().contains("p &β"))
        );
        let hit = matches.row_data(1).unwrap();
        assert_eq!(hit.start as usize, "🌿 ТЕСТ и ".len());
        assert!(ctl.invoke_visit_hit(src_key.clone(), "".into(), hit.clone()));
        assert!(
            panel()
                .blocks
                .iter()
                .any(|b| b.id.as_str().contains("p &β"))
        );
        assert_eq!(
            panel().target,
            serde_json::to_string(&(&src, "p &β"))?.as_str()
        );
        let links = ctl.invoke_link_targets(src_key.clone(), "обнов#тест".into());
        assert_eq!(links.row_count(), 1);
        let backlinks =
            ctl.invoke_doc_hits(src_key.clone(), "backlinks".into(), "".into(), "".into());
        assert_eq!(backlinks.row_count(), 1);
        assert_eq!(backlinks.row_data(0).unwrap().block, "back");
        assert!(ctl.invoke_visit_hit(src_key.clone(), "".into(), backlinks.row_data(0).unwrap()));
        assert_eq!(panel().current.id, host_key);
        let targets =
            ctl.invoke_doc_hits(host_key.clone(), "pick".into(), "".into(), embed.clone());
        let filtered = ctl.invoke_filter_doc_hits(targets, "тест".into());
        assert!(filtered.row_count() >= 1);
        assert!(ctl.invoke_bind_live(
            host_key.clone(),
            embed.clone(),
            filtered.iter().find(|h| h.block == "p &β").unwrap()
        ));
        assert_eq!(live().label, "Обновлено.arx");
        let field = current_field();
        assert!(ctl.invoke_edit_live(
            host_key.clone(),
            embed.clone(),
            field.label.clone(),
            field.value.clone(),
            "новый текст".into()
        ));
        assert_eq!(current_field().value, "новый текст");
        assert!(!ctl.invoke_visit_hit(host_key.clone(), embed.clone(), hit));
        assert!(!ctl.invoke_edit_live(
            host_key.clone(),
            embed.clone(),
            field.label.clone(),
            field.value.clone(),
            "устарело".into()
        ));
        assert!(ctl.invoke_live_history(host_key.clone(), embed.clone(), false));
        assert_eq!(current_field().value, "🌿 ТЕСТ и тест");
        ctl.invoke_redo_file(host_key.clone());
        assert_eq!(current_field().value, "новый текст");
        assert_eq!(panel().current.id, host_key);
        assert!(ctl.invoke_open_live(host_key.clone(), embed.clone()));
        assert_eq!(panel().current.id, src_key);
        let backlinks =
            ctl.invoke_doc_hits(src_key.clone(), "backlinks".into(), "".into(), "".into());
        assert_eq!(backlinks.row_count(), 2);
        assert!(ui.invoke_back_document_link());
        assert_eq!(panel().current.id, host_key);
        let fail = DocHit {
            note: host.as_str().into(),
            block: "embed".into(),
            ..Default::default()
        };
        assert!(!ctl.invoke_bind_live(host_key.clone(), embed.clone(), fail));
        let missing = DocHit {
            note: src.as_str().into(),
            block: "gone".into(),
            ..Default::default()
        };
        assert!(!ctl.invoke_bind_live(host_key.clone(), embed.clone(), missing));
        assert_eq!(current_field().value, "новый текст");
        s.borrow_mut().save()?;
        let mut session = Session::open(Store {
            dir: temp.path().into(),
        })?;
        let r = &mut session.documents.local.get_mut(&space).unwrap().replica;
        let block = r.open_note_block(&host, "embed")?.unwrap();
        assert_eq!(block.raw["attrs"]["object"], src);
        assert!(block.raw.get("content").is_none());
        assert_eq!(
            r.open_note_block(&src, "p &β")?.unwrap().text,
            "новый текст"
        );
        let destination = r.create("Архив.arx", &document(json!([{"type":"paragraph"}])))?;
        let link = href("Обновлено.arx", &src, "p &β");
        r.transfer_block_group(
            &src,
            &destination,
            &["p &β".into()],
            arx_collaboration::BlockDestination::End { parent: None },
        )?;
        assert_eq!(
            resolve_href(r, &link)?,
            (destination.clone(), "p &β".into())
        );
        assert_eq!(
            live_projection(
                r,
                &host,
                &block,
                &Default::default(),
                shared::BlockStyle::Shared
            )?
            .label,
            "Архив.arx"
        );
        assert!(hits(r, &src, "backlinks", "")?.is_empty());
        assert_eq!(hits(r, &destination, "backlinks", "")?.len(), 2);
        assert!(r.undo_local_for(&destination)?);
        assert_eq!(resolve_href(r, &link)?, (src.clone(), "p &β".into()));
    }
    Ok(())
}
#[test]
fn linked_structures_edit_their_own_fields_children_and_table_layout() -> Result<()> {
    headless()?;
    let temp = tempfile::tempdir()?;
    let session = Rc::new(RefCell::new(Session::open(Store {
        dir: temp.path().into(),
    })?));
    let ui = MainWindow::new()?;
    super::super::wire(&ui, session.clone())?;
    let space = session.borrow_mut().create_vault(&ui, "Справочник")?;
    let p = |id: &str| json!({"type":"paragraph","attrs":{"arxId":id},"content":[{"type":"text","text":"Описание"}]});
    let (src, host) = {
        let mut s = session.borrow_mut();
        let r = &mut s.documents.local.get_mut(&space).unwrap().replica;
        let src=r.create("Источник.arx",&document(json!([
                {"type":"section","attrs":{"arxId":"sect","title":"Встреча"},"content":[p("intro")]},
                {"type":"select","attrs":{"arxId":"status","label":"Статус","options":[{"id":"done","label":"Готово"}]}},
                {"type":"task_list","content":[{"type":"task_item","attrs":{"arxId":"task","checked":false},"content":[p("todo")]}]},
                {"type":"table","attrs":{"arxId":"table"},"content":[{"type":"table_row","content":[{"type":"table_cell","attrs":{"arxId":"cell"},"content":[p("a1")]}]}]}
            ])))?;
        let host = r.create(
            "План.arx",
            &document(json!([{"type":"live_block","attrs":{"arxId":"embed"}}])),
        )?;
        (src, host)
    };
    let file: SharedString = qualified(&space, &host).into();
    let embed: SharedString = serde_json::to_string(&(&host, "embed"))?.into();
    let original =
        |id: &str| -> SharedString { serde_json::to_string(&(&src, id)).unwrap().into() };
    let ctl = ui.global::<EditorControls>();
    ui.invoke_open_file(file.clone());
    let row = || {
        ui.get_vault_panels()
            .row_data(0)
            .unwrap()
            .blocks
            .row_data(0)
            .unwrap()
    };
    let bind = |id: &str| {
        assert!(ctl.invoke_bind_live(
            file.clone(),
            embed.clone(),
            DocHit {
                note: src.as_str().into(),
                block: id.into(),
                ..Default::default()
            }
        ))
    };
    let edit = |child: SharedString, key: &str, value: &str| {
        let b = row();
        ctl.invoke_edit_live_field(
            file.clone(),
            embed.clone(),
            b.live_source,
            b.live_revision,
            child,
            key.into(),
            value.into(),
        )
    };
    bind("sect");
    assert!(edit("".into(), "title", "Планёрка"));
    assert!(edit(original("intro"), "text", "Начало в десять"));
    assert!(!edit(original("a1"), "text", "Чужая ячейка"));
    bind("status");
    assert_eq!(row().live_kind, "select");
    assert!(edit("".into(), "value", "done"));
    assert_eq!(
        row()
            .rows
            .row_data(1)
            .unwrap()
            .fields
            .row_data(0)
            .unwrap()
            .value,
        "selected"
    );
    bind("task");
    assert!(edit("".into(), "checked", "true"));
    assert!(row().live_checked);
    assert!(edit(original("todo"), "text", "Созвониться"));
    bind("table");
    assert_eq!(row().live_kind, "table");
    let before = row();
    assert!(edit(original("a1"), "text", "Пять"));
    assert!(!ctl.invoke_edit_live_field(
        file.clone(),
        embed.clone(),
        before.live_source,
        before.live_revision,
        original("a1"),
        "text".into(),
        "Старый снимок".into()
    ));
    let b = row();
    assert!(ctl.invoke_edit_live_table(
        file.clone(),
        embed.clone(),
        b.live_source,
        b.live_revision,
        original("cell"),
        original("cell"),
        "row-after".into()
    ));
    assert_eq!(row().table_rows.row_count(), 2);
    assert!(ctl.invoke_live_history(file.clone(), embed.clone(), false));
    assert_eq!(row().table_rows.row_count(), 1);
    assert_eq!(
        row()
            .table_rows
            .row_data(0)
            .unwrap()
            .cells
            .row_data(0)
            .unwrap()
            .paragraphs
            .row_data(0)
            .unwrap()
            .text,
        "Пять"
    );
    session.borrow_mut().save()?;
    let reopened = Session::open(Store {
        dir: temp.path().into(),
    })?;
    let r = &reopened.documents.local[&space].replica;
    assert_eq!(
        r.open_note_block(&src, "intro")?.unwrap().text,
        "Начало в десять"
    );
    assert_eq!(
        r.open_note_block(&src, "sect")?.unwrap().raw["attrs"]["title"],
        "Планёрка"
    );
    assert_eq!(
        r.open_note_block(&src, "todo")?.unwrap().text,
        "Созвониться"
    );
    assert_eq!(r.open_note_block(&src, "a1")?.unwrap().text, "Пять");
    assert_eq!(
        r.open_note_block(&host, "embed")?.unwrap().raw["attrs"]["block"],
        "table"
    );
    Ok(())
}
