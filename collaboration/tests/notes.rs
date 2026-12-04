use arx_collaboration::Replica;
use automerge::{AutoCommit, ObjType, ROOT, transaction::Transactable};
use serde_json::{Value, json};

const BOOK: &[u8] = include_bytes!("../../editor/fixtures/План.arxs");

fn paragraph(text: &str) -> Value {
    json!({"type": "paragraph", "content": [{"type": "text", "text": text}]})
}

fn source(children: Vec<Value>) -> Value {
    json!({
        "version": 1,
        "future_envelope": {"raw": [1, null]},
        "doc": {"type": "doc", "content": children}
    })
}

fn legacy() -> (String, Value, Replica) {
    let source = source(vec![
        paragraph("same caption"),
        json!({
            "type": "future_group",
            "attrs": {"raw": [1, null]},
            "content": [paragraph("вокзал")],
            "future_fields": {"keep": "whole"}
        }),
        paragraph("same caption"),
    ]);
    let id = "legacy-note";
    let mut doc = AutoCommit::new();
    let note = doc.put_object(ROOT, id, ObjType::Map).unwrap();
    doc.put(&note, "path", "Изначальная.arx").unwrap();
    doc.put(&note, "template", source.to_string()).unwrap();
    doc.put_object(&note, "links", ObjType::Map).unwrap();
    let paragraphs = doc.put_object(&note, "paragraphs", ObjType::Map).unwrap();
    for index in ["0", "2"] {
        let text = doc.put_object(&paragraphs, index, ObjType::Text).unwrap();
        doc.splice_text(text, 0, 0, "same caption").unwrap();
    }
    doc.commit();
    (id.into(), source, Replica::load(&doc.save()).unwrap())
}

fn update(replica: &mut Replica, id: &str, note: &Value) {
    replica
        .apply_external(id, &serde_json::to_vec(note).unwrap())
        .unwrap();
}

#[test]
fn legacy_nested_addresses_survive_reopen_and_persist_without_rewriting_opaque_data() {
    let (id, original, mut replica) = legacy();
    let historic = replica.heads();
    let initial_file: Value = serde_json::from_slice(&replica.file(&id).unwrap()).unwrap();
    assert_eq!(initial_file, original);
    let initial = replica.note_blocks(&id).unwrap();
    assert_eq!(initial.len(), 4);
    assert_eq!(initial[2].path, [1, 0]);
    assert_eq!(initial[2].text, "вокзал");
    assert_ne!(initial[0].id, initial[3].id);
    assert_eq!(initial[1].raw, original["doc"]["content"][1]);

    let mut reopened = Replica::load(&replica.save()).unwrap();
    assert_eq!(reopened.note_blocks(&id).unwrap(), initial);
    reopened.ensure_note_block_ids(&id).unwrap();
    let persisted = reopened.heads();
    reopened.ensure_note_block_ids(&id).unwrap();
    assert_eq!(persisted, reopened.heads());
    let updated = reopened.note_with_block_ids(&id).unwrap();
    let group = &updated["doc"]["content"][1];
    assert_eq!(group["attrs"]["arxId"], initial[1].id);
    assert_eq!(
        group["attrs"]["raw"],
        original["doc"]["content"][1]["attrs"]["raw"]
    );
    assert_eq!(
        group["future_fields"],
        original["doc"]["content"][1]["future_fields"]
    );
    assert_eq!(updated["future_envelope"], original["future_envelope"]);

    reopened
        .edit_paragraph_by_id(&id, &initial[2].id, "новый вокзал")
        .unwrap();
    assert_eq!(
        reopened
            .open_note_block(&id, &initial[2].id)
            .unwrap()
            .unwrap()
            .text,
        "новый вокзал"
    );
    let past = reopened.fork_at(&historic).unwrap();
    assert_eq!(
        past.open_note_block(&id, &initial[2].id)
            .unwrap()
            .unwrap()
            .text,
        "вокзал"
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&reopened.file_at(&id, &historic).unwrap()).unwrap(),
        original
    );
    assert!(
        reopened
            .open_note_block("missing", &initial[2].id)
            .unwrap()
            .is_none()
    );
    assert!(past.open_note("missing").unwrap().is_none());
}

#[test]
fn reorder_copy_delete_and_legacy_peer_edits_use_exact_block_id() {
    let (id, _, mut replica) = legacy();
    let initial = replica.note_blocks(&id).unwrap();
    let first = &initial[0].id;
    let group = &initial[1].id;
    let nested = &initial[2].id;
    let last = &initial[3].id;
    let mut editor = replica.fork();

    editor
        .edit_paragraph(&id, 0, "same caption + peer")
        .unwrap();
    // Equal captions cannot substitute for stable identity.
    let mut moved = replica.note_with_block_ids(&id).unwrap();
    moved["doc"]["content"].as_array_mut().unwrap().swap(0, 2);
    update(&mut replica, &id, &moved);
    replica.merge(&mut editor).unwrap();
    replica.rename(&id, "Переименованная.arx").unwrap();
    assert_eq!(
        replica.open_note(&id).unwrap().unwrap().path,
        "Переименованная.arx"
    );
    assert_eq!(
        replica.open_note_block(&id, first).unwrap().unwrap().path,
        [2]
    );
    assert_eq!(
        replica.open_note_block(&id, first).unwrap().unwrap().text,
        "same caption + peer"
    );
    assert_eq!(
        replica.open_note_block(&id, last).unwrap().unwrap().text,
        "same caption"
    );

    let new_group = replica.copy_note_block(&id, group).unwrap();
    let copied_blocks = replica.note_blocks(&id).unwrap();
    let copied_nested = copied_blocks
        .iter()
        .find(|block| block.path == [2, 0])
        .unwrap();
    assert_ne!(new_group, *group);
    assert_ne!(copied_nested.id, *nested);
    assert_eq!(copied_nested.text, "вокзал");

    replica
        .edit_paragraph_by_id(&id, first, "local edit before deletion")
        .unwrap();
    let before_delete = replica.heads();
    let mut removed = replica.note_with_block_ids(&id).unwrap();
    removed["doc"]["content"].as_array_mut().unwrap().remove(3);
    update(&mut replica, &id, &removed);
    assert!(replica.open_note_block(&id, first).unwrap().is_none());
    assert!(!replica.undo_local_for(&id).unwrap());
    assert_eq!(
        replica.open_note_block(&id, last).unwrap().unwrap().text,
        "same caption"
    );
    assert_eq!(
        replica
            .fork_at(&before_delete)
            .unwrap()
            .open_note_block(&id, first)
            .unwrap()
            .unwrap()
            .text,
        "local edit before deletion"
    );
}

#[test]
fn unlabeled_legacy_reorder_is_rejected_and_explicit_nested_ids_are_retained() {
    let mut first = paragraph("first");
    first["attrs"] = json!({"arxId": "first-block"});
    let note = source(vec![
        first,
        json!({"type": "blockquote", "content": [paragraph("nested")]}),
        paragraph("last"),
    ]);
    let mut replica = Replica::new();
    let id = replica
        .create("notes.arx", &serde_json::to_vec(&note).unwrap())
        .unwrap();
    let before = replica.heads();
    let mut reordered = note;
    reordered["doc"]["content"]
        .as_array_mut()
        .unwrap()
        .swap(0, 2);
    assert!(
        replica
            .apply_external(&id, &serde_json::to_vec(&reordered).unwrap())
            .is_err()
    );
    assert_eq!(replica.heads(), before);
    assert_eq!(
        replica
            .open_note_block(&id, "first-block")
            .unwrap()
            .unwrap()
            .path,
        [0]
    );
}

#[test]
fn scoped_undo_keeps_edits_made_in_another_note_and_by_a_peer() {
    let mut replica = Replica::new();
    let sample = serde_json::to_vec(&source(vec![paragraph("Нулевая строка")])).unwrap();
    let a = replica.create("a.arx", &sample).unwrap();
    let b = replica.create("b.arx", &sample).unwrap();
    let book = replica.create("book.arxs", BOOK).unwrap();
    assert!(replica.open_note(&book).unwrap().is_none());
    assert!(replica.open_note_block(&book, "missing").unwrap().is_none());
    replica.link(&a, &book).unwrap();
    replica.link(&b, &book).unwrap();
    let row = replica.rows(&book).unwrap()[0].id.clone();
    let mut peer = replica.fork();
    replica.splice_text(&a, 0, 0, "А ").unwrap();
    replica.splice_text(&b, 0, 0, "Б ").unwrap();
    peer.splice_text(&a, "Нулевая строка".chars().count(), 0, " удалённо")
        .unwrap();
    replica.merge(&mut peer).unwrap();

    replica
        .set_cell_from_note(&a, &book, &row, "A", "A value")
        .unwrap();
    replica
        .set_cell_from_note(&b, &book, &row, "B", "B value")
        .unwrap();
    assert!(replica.can_undo_local_for(&a));
    assert!(replica.undo_local_for(&a).unwrap());
    assert_eq!(
        replica.cell(&book, &row, "A").unwrap().as_deref(),
        Some("Задача")
    );
    assert_eq!(
        replica.cell(&book, &row, "B").unwrap().as_deref(),
        Some("B value")
    );

    assert!(replica.undo_local_for(&a).unwrap());
    assert!(!replica.can_undo_local_for(&a));
    assert_eq!(replica.text(&a).unwrap(), "Нулевая строка удалённо");
    assert_eq!(replica.text(&b).unwrap(), "Б Нулевая строка");
    assert!(replica.undo_local().unwrap());
    assert_eq!(
        replica.cell(&book, &row, "B").unwrap().as_deref(),
        Some("Часы")
    );
}

#[test]
fn parallel_identity_preparation_and_new_nested_storage_do_not_hide_peer_edits() {
    let (id, _, mut local) = legacy();
    let mut peer = local.fork();
    local.ensure_note_block_ids(&id).unwrap();
    peer.ensure_note_block_ids(&id).unwrap();
    local.merge(&mut peer).unwrap();
    assert_eq!(local.note_blocks(&id).unwrap().len(), 4);
    let joined = local.heads();
    let mut peer = local.fork_at(&joined).unwrap();

    let blocks = local.note_blocks(&id).unwrap();
    let group = &blocks[1].id;
    let nested = &blocks[2].id;
    let copied = local.copy_note_block(&id, group).unwrap();
    peer.edit_paragraph_by_id(&id, nested, "вокзал от коллеги")
        .unwrap();
    local.merge(&mut peer).unwrap();
    let result = local.note_blocks(&id).unwrap();
    assert_eq!(
        result
            .iter()
            .find(|block| &block.id == nested)
            .unwrap()
            .text,
        "вокзал от коллеги"
    );
    let copy = result.iter().find(|block| block.id == copied).unwrap();
    assert_eq!(copy.raw["content"][0]["content"][0]["text"], "вокзал");
}
