use arx_collaboration::{Kind, Replica};
use serde_json::{Value, json};

const NOTE: &[u8] = include_bytes!("../../editor/fixtures/Заметка.arx");
const BOOK: &[u8] = include_bytes!("../../editor/fixtures/План.arxs");

fn json_file(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap()
}

#[test]
fn offline_text_and_row_changes_converge_and_restoration_keeps_history() {
    let mut left = Replica::new();
    let note = left.create("Заметка.arx", NOTE).unwrap();
    let book = left.create("План.arxs", BOOK).unwrap();
    left.link(&note, &book).unwrap();
    let initial_text = left.text(&note).unwrap();
    let stable_row = left.rows(&book).unwrap()[1].id.clone();
    let initial = left.heads()[0];
    let mut right = left.fork();

    left.splice_text(&note, 0, 0, "а ").unwrap();
    left.set_cell(&book, &stable_row, "B", "9").unwrap();
    right
        .splice_text(&note, initial_text.chars().count(), 0, " б")
        .unwrap();
    let inserted = right.insert_row(&book, 1).unwrap();
    right
        .set_cell(&book, &inserted, "A", "Новая строка")
        .unwrap();
    let latest_right = right.heads()[0];

    let mut independently_merged = right.fork();
    independently_merged.merge(&mut left).unwrap();
    left.merge(&mut right).unwrap();
    assert_eq!(
        left.file(&note).unwrap(),
        independently_merged.file(&note).unwrap()
    );
    assert_eq!(
        left.file(&book).unwrap(),
        independently_merged.file(&book).unwrap()
    );
    assert_eq!(left.text(&note).unwrap(), format!("а {initial_text} б"));
    assert_eq!(left.rows(&book).unwrap()[1].id, inserted);
    assert_eq!(left.rows(&book).unwrap()[2].id, stable_row);
    assert_eq!(
        left.cell(&book, &stable_row, "B").unwrap().as_deref(),
        Some("9")
    );
    assert_eq!(left.object(&book).unwrap().kind, Kind::Arxs);
    assert_eq!(left.links(&note).unwrap(), vec![book.clone()]);
    assert_eq!(
        json_file(&left.file(&note).unwrap())["doc"]["content"][1],
        json_file(NOTE)["doc"]["content"][1]
    );

    let history = left.history();
    left.restore_paragraph(&note, 0, initial).unwrap();
    assert_eq!(left.text(&note).unwrap(), initial_text);
    assert!(
        left.history()
            .iter()
            .any(|rev| rev.message == "restore paragraph")
    );
    for prior in history {
        assert!(left.history().contains(&prior));
    }
    let old = json_file(&left.file_at(&note, &[latest_right]).unwrap());
    assert_eq!(
        old["doc"]["content"][0]["content"][0]["text"],
        format!("{initial_text} б")
    );
    left.restore_cell(&book, &stable_row, "B", initial).unwrap();
    assert_eq!(
        left.cell(&book, &stable_row, "B").unwrap().as_deref(),
        Some("3")
    );

    let reopened = Replica::load(&left.save()).unwrap();
    assert_eq!(reopened.file(&book).unwrap(), left.file(&book).unwrap());
    assert_eq!(reopened.file(&note).unwrap(), left.file(&note).unwrap());
    assert_eq!(reopened.rows(&book).unwrap()[1].id, inserted);
}

#[test]
fn duplicate_reordered_and_outdated_wire_changes_do_not_replace_newer_state() {
    let mut parent = Replica::new();
    let note = parent.create("Заметка.arx", NOTE).unwrap();
    let initial = parent.heads();
    let mut left = parent.fork();
    left.splice_text(&note, 0, 0, "Начало ").unwrap();
    left.splice_text(&note, 0, 0, "Ещё ").unwrap();
    let changes = left.changes_since(&initial);

    let mut right = parent.fork();
    right
        .apply_changes([changes[1].clone(), changes[1].clone()])
        .unwrap();
    assert_eq!(right.text(&note).unwrap(), parent.text(&note).unwrap());
    right.apply_changes([changes[0].clone()]).unwrap();
    right.absorb(&parent.save()).unwrap();
    right.apply_changes([changes[0].clone()]).unwrap();
    right.absorb(&left.save()).unwrap();
    assert_eq!(right.heads(), left.heads());
    assert_eq!(right.file(&note).unwrap(), left.file(&note).unwrap());

    let mut fresh = Replica::new();
    fresh.absorb(&left.save()).unwrap();
    fresh.absorb(&changes[0]).unwrap();
    assert_eq!(fresh.heads(), left.heads());

    let book = left.create("book.arxs", BOOK).unwrap();
    let row = left.rows(&book).unwrap()[0].id.clone();
    let mut peer = left.fork();
    left.set_cell(&book, &row, "B", "local").unwrap();
    peer.set_cell(&book, &row, "B", "remote").unwrap();
    left.merge(&mut peer).unwrap();
    let mut candidates = left.cell_values(&book, &row, "B").unwrap();
    candidates.sort();
    assert_eq!(candidates, ["local", "remote"]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn working_folder_checks_out_merged_external_edits_and_preserves_rename_identity() {
    use arx_collaboration::Checkout;
    use std::fs;

    let folder = tempfile::tempdir().unwrap();
    let note_path = folder.path().join("Заметка.arx");
    let book_path = folder.path().join("План.arxs");
    let renamed_path = folder.path().join("archive/Задачи.arxs");
    fs::write(&note_path, NOTE).unwrap();
    fs::write(&book_path, BOOK).unwrap();
    let mut checkout = Checkout::open(folder.path()).unwrap();
    assert!(Checkout::open(folder.path()).is_err());
    assert!(checkout.reconcile().unwrap().is_empty());
    let note = checkout
        .replica()
        .resolve_path("Заметка.arx")
        .unwrap()
        .unwrap()
        .id;
    let book = checkout
        .replica()
        .resolve_path("План.arxs")
        .unwrap()
        .unwrap()
        .id;
    let initial_text = checkout.replica().text(&note).unwrap();
    let row = checkout.replica().rows(&book).unwrap()[1].id.clone();

    let mut remote = checkout.replica_mut().fork();
    remote.splice_text(&note, 0, 0, "Сеть ").unwrap();
    remote.set_cell(&book, &row, "B", "8").unwrap();
    let inserted = remote.insert_row(&book, 1).unwrap();
    checkout.replica_mut().merge(&mut remote).unwrap();

    let mut external = json_file(NOTE);
    external["doc"]["content"][0]["content"][0]["text"] = json!(format!("{initial_text} извне"));
    external["doc"]["content"][1]["attrs"]["future"] = json!({"unknown": ["keep", 1]});
    fs::write(&note_path, serde_json::to_vec(&external).unwrap()).unwrap();
    fs::create_dir(renamed_path.parent().unwrap()).unwrap();
    fs::rename(&book_path, &renamed_path).unwrap();

    assert!(checkout.reconcile().unwrap().is_empty());
    assert_eq!(
        checkout.replica().object(&book).unwrap().path,
        "archive/Задачи.arxs"
    );
    assert_eq!(checkout.replica().links(&note).unwrap(), vec![book.clone()]);
    assert_eq!(
        checkout.replica().text(&note).unwrap(),
        format!("Сеть {initial_text} извне")
    );
    checkout.materialize().unwrap();
    let projection = json_file(&fs::read(&note_path).unwrap());
    assert_eq!(
        projection["doc"]["content"][1]["attrs"]["future"],
        external["doc"]["content"][1]["attrs"]["future"]
    );
    assert_eq!(
        projection["doc"]["content"][1]["attrs"]["path"],
        "archive/Задачи.arxs"
    );
    assert_eq!(
        json_file(&fs::read(&renamed_path).unwrap())["sheets"][0]["sheet"]["cells"]["B3"],
        "8"
    );

    let last = checkout.replica_mut().heads();
    assert!(checkout.reconcile().unwrap().is_empty());
    assert_eq!(checkout.replica_mut().heads(), last);
    drop(checkout);

    let mut reopened = Checkout::open(folder.path()).unwrap();
    assert!(reopened.reconcile().unwrap().is_empty());
    assert_eq!(reopened.replica_mut().heads(), last);
    assert_eq!(reopened.replica().rows(&book).unwrap()[1].id, inserted);
    assert_eq!(reopened.replica().rows(&book).unwrap()[2].id, row);
    assert_eq!(reopened.replica().object(&book).unwrap().id, book);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn ambiguous_disk_moves_do_not_overwrite_or_discard_any_version() {
    use arx_collaboration::Checkout;
    use std::fs;

    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("source.arxs"), BOOK).unwrap();
    let mut checkout = Checkout::open(folder.path()).unwrap();
    assert!(checkout.reconcile().unwrap().is_empty());
    let id = checkout
        .replica()
        .resolve_path("source.arxs")
        .unwrap()
        .unwrap()
        .id;
    fs::rename(
        folder.path().join("source.arxs"),
        folder.path().join("possible-one.arxs"),
    )
    .unwrap();
    fs::write(folder.path().join("possible-two.arxs"), BOOK).unwrap();
    assert_eq!(checkout.reconcile().unwrap().len(), 3);
    assert!(checkout.materialize().is_err());
    assert_eq!(
        fs::read(folder.path().join("possible-one.arxs")).unwrap(),
        BOOK
    );
    assert_eq!(
        fs::read(folder.path().join("possible-two.arxs")).unwrap(),
        BOOK
    );
    assert!(checkout.replica().file(&id).is_ok());
    assert!(!folder.path().join("source.arxs").exists());
    drop(checkout);

    let mut reopened = Checkout::open(folder.path()).unwrap();
    assert!(reopened.materialize().is_err());
    assert_eq!(reopened.replica().objects().unwrap().len(), 1);
    assert_eq!(reopened.replica().object(&id).unwrap().path, "source.arxs");
}

#[test]
fn selective_undo_compensates_owned_edits_without_overwriting_peer_operations() {
    let mut left = Replica::new();
    let note = left.create("note.arx", br#"{"version":1,"doc":{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"abcd"}]}]}}"#).unwrap();
    let book = left.create("book.arxs", BOOK).unwrap();
    let row = left.rows(&book).unwrap()[1].id.clone();
    let mut right = left.fork();

    left.splice_text(&note, 2, 0, "XY").unwrap();
    right.splice_text(&note, 3, 0, "Z").unwrap();
    left.merge(&mut right).unwrap();
    // Inserting into the middle of the local run after seeing it still must survive the undo.
    right.merge(&mut left).unwrap();
    right.splice_text(&note, 3, 0, "я").unwrap();
    left.merge(&mut right).unwrap();
    assert_eq!(left.text(&note).unwrap(), "abXяYcZd");
    assert!(left.undo_local().unwrap());
    assert_eq!(left.text(&note).unwrap(), "abяcZd");

    left.splice_text(&note, 0, 0, "ж").unwrap();
    left.splice_text(&note, 0, 1, "").unwrap();
    assert!(left.undo_local().unwrap());
    assert_eq!(left.text(&note).unwrap(), "жabяcZd");
    assert!(left.undo_local().unwrap());
    assert_eq!(left.text(&note).unwrap(), "abяcZd");

    right.merge(&mut left).unwrap();
    left.set_cell(&book, &row, "B", "local").unwrap();
    right.set_cell(&book, &row, "B", "peer").unwrap();
    left.merge(&mut right).unwrap();
    assert_eq!(left.cell_values(&book, &row, "B").unwrap().len(), 2);
    assert!(left.undo_local().unwrap());
    assert_eq!(left.cell_values(&book, &row, "B").unwrap(), ["peer"]);

    left.set_cell(&book, &row, "B", "one").unwrap();
    left.set_cell(&book, &row, "B", "two").unwrap();
    assert!(left.undo_local().unwrap());
    assert_eq!(left.cell_values(&book, &row, "B").unwrap(), ["one"]);
    assert!(left.undo_local().unwrap());
    assert_eq!(left.cell_values(&book, &row, "B").unwrap(), ["peer"]);

    let blank = left.insert_row(&book, 1).unwrap();
    right.merge(&mut left).unwrap();
    right.set_cell(&book, &row, "A", "peer").unwrap();
    left.merge(&mut right).unwrap();
    assert!(left.undo_local().unwrap());
    assert!(left.rows(&book).unwrap().iter().all(|row| row.id != blank));
    assert_eq!(
        left.cell(&book, &row, "A").unwrap().as_deref(),
        Some("peer")
    );

    let retained = left.insert_row(&book, 1).unwrap();
    right.merge(&mut left).unwrap();
    right
        .set_cell(&book, &retained, "A", "retain row data")
        .unwrap();
    left.merge(&mut right).unwrap();
    assert!(!left.undo_local().unwrap());
    assert_eq!(
        left.cell(&book, &retained, "A").unwrap().as_deref(),
        Some("retain row data")
    );
    assert!(!left.can_undo_local());
}

#[test]
fn cell_history_replays_repeated_local_writes_and_preserves_a_newer_peer_value() {
    let mut left = Replica::new();
    let book = left.create("План.arxs", BOOK).unwrap();
    let row = left.rows(&book).unwrap()[1].id.clone();
    left.set_cell(&book, &row, "B", "4").unwrap();
    left.set_cell(&book, &row, "B", "").unwrap();
    for (redo, expected) in [
        (false, Some("4")),
        (false, Some("3")),
        (true, Some("4")),
        (true, None),
    ] {
        let changed = if redo {
            left.redo_local_for(&book)
        } else {
            left.undo_local_for(&book)
        };
        assert!(changed.unwrap());
        assert_eq!(left.cell(&book, &row, "B").unwrap().as_deref(), expected);
    }
    assert!(left.undo_local_for(&book).unwrap());
    let mut peer = left.fork();
    peer.set_cell(&book, &row, "B", "9").unwrap();
    left.merge(&mut peer).unwrap();
    assert!(!left.redo_local_for(&book).unwrap());
    assert_eq!(left.cell_values(&book, &row, "B").unwrap(), ["9"]);
    left.set_cell(&book, &row, "B", "10").unwrap();
    assert!(left.undo_local_for(&book).unwrap());
    // The restored register belongs to the peer. An older local undo must not adopt it.
    assert!(!left.undo_local_for(&book).unwrap());
    assert_eq!(left.cell_values(&book, &row, "B").unwrap(), ["9"]);
}

#[test]
fn cell_edit_preserves_inactive_sheets_formulas_styles_and_unknown_metadata() {
    let mut expected = json_file(BOOK);
    expected["future"] = json!({"keep": "raw"});
    expected["sheets"][0]["sheet"]["cells"]["C2"] = json!("=SUM(B2:B4)");
    expected["sheets"][0]["sheet"]["formats"] = json!({
        "B2": {"kind": "number", "decimals": 2, "currency": "USD"}
    });
    expected["sheets"][0]["sheet"]["widths"] = json!({"1": 120});
    expected["sheets"][0]["sheet"]["freeze"] = json!({"rows": 1, "columns": 0});
    expected["sheets"].as_array_mut().unwrap().push(json!({
        "id": "untouched", "name": "Другое",
        "sheet": {"version": 1, "rows": 100, "columns": 10, "cells": {"A1": "42"}},
    }));
    let mut replica = Replica::new();
    let book = replica
        .create("data.arxs", &serde_json::to_vec(&expected).unwrap())
        .unwrap();
    let row = replica.rows(&book).unwrap()[1].id.clone();
    replica.set_cell(&book, &row, "B", "10").unwrap();
    expected["sheets"][0]["sheet"]["cells"]["B2"] = json!("10");
    assert_eq!(json_file(&replica.file(&book).unwrap()), expected);
    assert!(replica.insert_row(&book, 0).is_err());
    assert_eq!(json_file(&replica.file(&book).unwrap()), expected);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_completed_projection_with_a_stale_baseline_is_not_replayed_as_an_external_edit() {
    use arx_collaboration::Checkout;
    use std::fs;

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("note.arx");
    fs::write(&path, NOTE).unwrap();
    let mut checkout = Checkout::open(folder.path()).unwrap();
    assert!(checkout.reconcile().unwrap().is_empty());
    let note = checkout
        .replica()
        .resolve_path("note.arx")
        .unwrap()
        .unwrap()
        .id;
    checkout
        .replica_mut()
        .splice_text(&note, 0, 0, "One edit ")
        .unwrap();
    let after = checkout.replica_mut().heads();
    // Simulate exit after the file replacement but before committing the new baseline.
    checkout.save().unwrap();
    fs::write(&path, checkout.replica().file(&note).unwrap()).unwrap();
    drop(checkout);

    let mut reopened = Checkout::open(folder.path()).unwrap();
    assert!(reopened.reconcile().unwrap().is_empty());
    assert_eq!(reopened.replica_mut().heads(), after);
    assert_eq!(
        reopened
            .replica()
            .text(&note)
            .unwrap()
            .matches("One edit ")
            .count(),
        1
    );
    reopened.materialize().unwrap();
    assert_eq!(reopened.replica_mut().heads(), after);
}

#[test]
fn a_future_delta_waits_for_dependencies_across_a_cold_reopen() {
    let mut root = Replica::new();
    let note = root.create("note.arx", NOTE).unwrap();
    let initial = root.heads();
    let mut author = root.fork();
    author.splice_text(&note, 0, 0, "one ").unwrap();
    author.splice_text(&note, 0, 0, "two ").unwrap();
    let changes = author.changes_since(&initial);

    root.apply_changes([changes[1].clone()]).unwrap();
    let mut recovered = Replica::load(&root.save()).unwrap();
    recovered.apply_changes([changes[0].clone()]).unwrap();
    assert_eq!(author.heads(), recovered.heads());
    assert_eq!(author.file(&note).unwrap(), recovered.file(&note).unwrap());
}

#[test]
fn materializing_empty_rows_merges_independent_columns_and_follows_insertions() {
    let mut left = Replica::new();
    let note = left.create("note.arx", NOTE).unwrap();
    let book = left.create("book.arxs", BOOK).unwrap();
    left.link(&note, &book).unwrap();
    // Open a pre-overlay replica before the new cell code first writes an empty row.
    let mut right = Replica::load(&left.save()).unwrap();

    left.set_cell_position_from_note(&note, &book, Some("plan"), 70, "A", "лево")
        .unwrap();
    right
        .set_cell_position_from_note(&note, &book, None, 70, "B", "право")
        .unwrap();
    let anchor = left.rows(&book).unwrap()[69].id.clone();
    assert_eq!(right.rows(&book).unwrap()[69].id, anchor);
    right.insert_row(&book, 1).unwrap();
    left.merge(&mut right).unwrap();

    let rows = left.rows(&book).unwrap();
    assert_eq!(rows[70].id, anchor);
    assert_eq!(rows[70].cells.get("A").map(String::as_str), Some("лево"));
    assert_eq!(rows[70].cells.get("B").map(String::as_str), Some("право"));
    assert!(left.undo_local_for(&note).unwrap());
    assert_eq!(left.cell(&book, &anchor, "A").unwrap(), None);
    assert_eq!(
        left.cell(&book, &anchor, "B").unwrap().as_deref(),
        Some("право")
    );
    let reopened = Replica::load(&left.save()).unwrap();
    let projected = json_file(&reopened.file(&book).unwrap());
    assert_eq!(projected["sheets"][0]["sheet"]["rows"], 1000);
    assert_eq!(projected["sheets"][0]["sheet"]["cells"]["B71"], "право");
    assert!(
        projected["sheets"][0]["sheet"]["cells"]
            .get("A71")
            .is_none()
    );
    assert_eq!(reopened.rows(&book).unwrap()[70].id, anchor);
}

#[test]
fn named_sheet_cell_changes_preserve_metadata_and_scope_undo_to_the_linked_note() {
    let mut source = json_file(BOOK);
    source["sheets"].as_array_mut().unwrap().push(json!({
        "id": "2026:receipts",
        "name": "Чеки",
        "future": {"key": [1, null]},
        "sheet": {
            "version": 1, "rows": 200, "columns": 3,
            "cells": {"A1": "=SUM(B2:B4)"},
            "formats": {"A1": {"kind": "number", "decimals": 2}},
            "widths": {"1": 125},
        },
    }));
    let sheet = Some("2026:receipts");
    let mut left = Replica::new();
    let note = left.create("note.arx", NOTE).unwrap();
    let other = left.create("other.arx", NOTE).unwrap();
    let book = left
        .create("book.arxs", &serde_json::to_vec(&source).unwrap())
        .unwrap();
    left.link(&note, &book).unwrap();
    let base = left.heads();
    let mut right = left.fork();

    assert!(
        left.set_cell_position_from_note(&other, &book, sheet, 4, "A", "x")
            .is_err()
    );
    assert!(
        left.set_cell_position_from_note(&note, &book, sheet, 201, "A", "x")
            .is_err()
    );
    assert!(
        left.set_cell_position_from_note(&note, &book, sheet, 3, "D", "x")
            .is_err()
    );
    assert_eq!(json_file(&left.file(&book).unwrap()), source);

    left.set_cell_position_from_note(&note, &book, sheet, 88, "A", "лево")
        .unwrap();
    right
        .set_cell_position_from_note(&note, &book, sheet, 88, "B", "право")
        .unwrap();
    let changes = right.changes_since(&base);
    left.apply_changes(changes.clone()).unwrap();
    left.apply_changes(changes).unwrap();
    let anchor = left.worksheets(&book).unwrap()[1].rows[87].id.clone();
    assert_eq!(anchor, "sheet:88:2026:receipts");
    assert!(!left.undo_local_for(&other).unwrap());
    assert!(left.undo_local_for(&note).unwrap());
    assert_eq!(left.cell(&book, &anchor, "A").unwrap(), None);
    assert_eq!(
        left.cell(&book, &anchor, "B").unwrap().as_deref(),
        Some("право")
    );

    left.set_cell_position_from_note(&note, &book, sheet, 1, "A", "")
        .unwrap();
    let original_row = left.worksheets(&book).unwrap()[1].rows[0].id.clone();
    assert_eq!(left.cell(&book, &original_row, "A").unwrap(), None);
    assert!(left.undo_local_for(&note).unwrap());
    assert_eq!(
        left.cell(&book, &original_row, "A").unwrap().as_deref(),
        Some("=SUM(B2:B4)")
    );
    assert!(!left.redo_local_for(&book).unwrap());
    assert!(left.redo_local_for(&note).unwrap());
    assert_eq!(left.cell(&book, &original_row, "A").unwrap(), None);
    assert!(left.undo_local_for(&note).unwrap());
    source["sheets"][1]["sheet"]["cells"]["B88"] = json!("право");
    let reopened = Replica::load(&left.save()).unwrap();
    assert_eq!(json_file(&reopened.file(&book).unwrap()), source);
}

#[test]
fn undoing_a_conflicting_named_cell_keeps_the_other_replica_value() {
    let mut source = json_file(BOOK);
    source["sheets"].as_array_mut().unwrap().push(json!({
        "id": "data", "name": "Данные",
        "sheet": {"version": 1, "rows": 100, "columns": 10, "cells": {"A1": "original"}},
    }));
    let mut left = Replica::new();
    let note = left.create("note.arx", NOTE).unwrap();
    let book = left
        .create("book.arxs", &serde_json::to_vec(&source).unwrap())
        .unwrap();
    left.link(&note, &book).unwrap();
    let mut right = left.fork();
    left.set_cell_position_from_note(&note, &book, Some("data"), 1, "A", "")
        .unwrap();
    right
        .set_cell_position_from_note(&note, &book, Some("data"), 1, "A", "peer")
        .unwrap();
    left.merge(&mut right).unwrap();
    let mut values = left.cell_values(&book, "sheet:1:data", "A").unwrap();
    values.sort();
    assert_eq!(values, ["", "peer"]);
    assert!(left.undo_local_for(&note).unwrap());
    assert_eq!(
        left.cell_values(&book, "sheet:1:data", "A").unwrap(),
        ["peer"]
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn checkout_merges_external_named_sheet_edits_and_rejects_an_ambiguous_move() {
    use arx_collaboration::Checkout;
    use std::fs;

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("book.arxs");
    let mut source = json_file(BOOK);
    source["sheets"].as_array_mut().unwrap().push(json!({
        "id": "receipts", "name": "Чеки", "future": {"data": [null, true]},
        "sheet": {
            "version": 1, "rows": 100, "columns": 26,
            "cells": {"A2": "было", "B2": "исходное", "A3": "третья строка"},
            "widths": {"1": 125},
        },
    }));
    fs::write(&path, serde_json::to_vec(&source).unwrap()).unwrap();
    let mut checkout = Checkout::open(folder.path()).unwrap();
    assert!(checkout.reconcile().unwrap().is_empty());
    let book = checkout
        .replica()
        .resolve_path("book.arxs")
        .unwrap()
        .unwrap()
        .id;
    let mut remote = checkout.replica_mut().fork();
    remote
        .set_cell(&book, "sheet:2:receipts", "B", "удалённая правка")
        .unwrap();
    source["sheets"][1]["sheet"]["cells"]["A2"] = json!("правка на диске");
    fs::write(&path, serde_json::to_vec(&source).unwrap()).unwrap();
    assert!(checkout.reconcile().unwrap().is_empty());
    checkout.replica_mut().merge(&mut remote).unwrap();
    checkout.materialize().unwrap();

    source["sheets"][1]["sheet"]["cells"]["B2"] = json!("удалённая правка");
    assert_eq!(json_file(&fs::read(&path).unwrap()), source);
    let revision = checkout.replica_mut().heads();
    drop(checkout);

    let mut reopened = Checkout::open(folder.path()).unwrap();
    assert!(reopened.reconcile().unwrap().is_empty());
    assert_eq!(reopened.replica_mut().heads(), revision);
    assert_eq!(json_file(&reopened.replica().file(&book).unwrap()), source);

    let mut moved = source.clone();
    moved["sheets"][1]["sheet"]["cells"] = json!({
        "A2": "третья строка", "A3": "правка на диске", "B3": "удалённая правка"
    });
    let moved = serde_json::to_vec(&moved).unwrap();
    fs::write(&path, &moved).unwrap();
    assert_eq!(reopened.reconcile().unwrap().len(), 1);
    assert_eq!(fs::read(path).unwrap(), moved);
    assert_eq!(reopened.replica_mut().heads(), revision);
    assert_eq!(json_file(&reopened.replica().file(&book).unwrap()), source);
}
