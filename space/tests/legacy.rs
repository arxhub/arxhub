#![cfg(not(target_arch = "wasm32"))]

use arx_space::legacy::{
    LEGACY_FILE, LOCAL_FILE, LocalWorkspace, SavedNote, load_dir, migrate_dir,
};
use serde_json::{Value, json};
use std::fs;

fn saved() -> SavedNote {
    let mut note: Value =
        serde_json::from_slice(include_bytes!("../../editor/fixtures/Заметка.arx")).unwrap();
    note["doc"]["content"][0]["content"] = json!([
        {"type": "text", "text": "Первая "}, {"type": "text", "text": "строка"}
    ]);
    note["future_envelope"] = json!({"raw": [false, null, "keep"]});
    note["doc"]["content"].as_array_mut().unwrap().push(json!({
        "type": "future_block",
        "attrs": {"raw": [1, null], "arxId": "known-id"},
        "content": [{"type": "paragraph", "content": [{"type": "text", "text": "вокзал"}]}]
    }));
    let mut workbook: Value =
        serde_json::from_str(include_str!("../../editor/fixtures/План.arxs")).unwrap();
    workbook["sheets"][0]["sheet"]["cells"]["C30"] = json!("");
    SavedNote {
        object_ids: None,
        note: serde_json::to_string(&note).unwrap(),
        workbook: serde_json::to_string(&workbook).unwrap(),
        sheets_enabled: false,
    }
}

fn raw(input: &SavedNote) -> Vec<u8> {
    serde_json::to_vec(input).unwrap()
}

#[test]
fn import_is_atomic_and_a_restart_keeps_stable_ids_unknowns_and_subsequent_edits() {
    let dir = tempfile::tempdir().unwrap();
    let shared = dir.path().join("shared-space-profile.json");
    fs::write(&shared, b"existing shared enrolment").unwrap();
    let legacy = saved();
    let original = raw(&legacy);
    fs::write(dir.path().join(LEGACY_FILE), &original).unwrap();
    assert!(load_dir(dir.path()).unwrap().is_none());
    let imported = migrate_dir(dir.path()).unwrap().unwrap();
    let ids = (imported.note_id.clone(), imported.workbook_id.clone());
    assert_eq!(imported.replica.objects().unwrap().len(), 2);
    assert!(!imported.sheets_enabled);
    assert_eq!(imported.replica.links(&ids.0).unwrap(), [ids.1.as_str()]);
    assert_eq!(
        serde_json::from_slice::<Value>(&imported.replica.file(&ids.0).unwrap()).unwrap(),
        serde_json::from_str::<Value>(&legacy.note).unwrap(),
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&imported.replica.file(&ids.1).unwrap()).unwrap(),
        serde_json::from_str::<Value>(&legacy.workbook).unwrap(),
    );
    let mut decoded = load_dir(dir.path()).unwrap().unwrap();
    assert_eq!(
        (decoded.note_id.as_str(), decoded.workbook_id.as_str()),
        (ids.0.as_str(), ids.1.as_str())
    );

    decoded
        .replica
        .edit_paragraph(&ids.0, 0, "правка после переноса")
        .unwrap();
    decoded.sheets_enabled = true;
    decoded.save_dir(dir.path()).unwrap();
    let retry = migrate_dir(dir.path()).unwrap().unwrap();
    assert_eq!((retry.note_id, retry.workbook_id), ids);
    assert_eq!(retry.replica.text(&ids.0).unwrap(), "правка после переноса");
    assert!(retry.sheets_enabled);
    assert_eq!(fs::read(dir.path().join(LEGACY_FILE)).unwrap(), original);
    assert_eq!(fs::read(shared).unwrap(), b"existing shared enrolment");
}

#[test]
fn divergence_is_reported_and_neither_local_version_is_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join(LEGACY_FILE);
    let destination = dir.path().join(LOCAL_FILE);
    let mut legacy = saved();
    fs::write(&source, raw(&legacy)).unwrap();
    let mut imported = migrate_dir(dir.path()).unwrap().unwrap();
    let existing = fs::read(&destination).unwrap();
    legacy.sheets_enabled = true;
    let divergent = raw(&legacy);
    fs::write(&source, &divergent).unwrap();
    let Some(error) = migrate_dir(dir.path()).err() else {
        panic!("must refuse a divergent legacy source");
    };
    assert!(error.to_string().contains("both workspaces were retained"));
    imported.sheets_enabled = true;
    assert!(imported.save_dir(dir.path()).is_err());
    assert_eq!(fs::read(&source).unwrap(), divergent);
    assert_eq!(fs::read(&destination).unwrap(), existing);
    fs::remove_file(source).unwrap();
    imported.save_dir(dir.path()).unwrap();
    let reopened = migrate_dir(dir.path()).unwrap().unwrap();
    assert_eq!(reopened.note_id, imported.note_id);
    assert_eq!(reopened.workbook_id, imported.workbook_id);
    assert!(reopened.sheets_enabled);
}

#[test]
fn v2_conflicting_saves_are_rejected_after_a_successful_commit() {
    let dir = tempfile::tempdir().unwrap();
    let original = raw(&saved());
    let dest = dir.path().join(LOCAL_FILE);
    fs::write(dir.path().join(LEGACY_FILE), &original).unwrap();
    let mut first = migrate_dir(dir.path()).unwrap().unwrap();
    let mut stale = load_dir(dir.path()).unwrap().unwrap();
    let mut detached = LocalWorkspace::import(std::str::from_utf8(&original).unwrap()).unwrap();
    assert!(detached.save_dir(dir.path()).is_err());

    first.sheets_enabled = true;
    first.save_dir(dir.path()).unwrap();
    first
        .replica
        .edit_paragraph(&first.note_id, 0, "первая запись")
        .unwrap();
    first.save_dir(dir.path()).unwrap();
    let committed = fs::read(&dest).unwrap();
    stale
        .replica
        .edit_paragraph(&stale.note_id, 0, "устаревшая запись")
        .unwrap();
    assert!(
        stale
            .save_dir(dir.path())
            .unwrap_err()
            .to_string()
            .contains("reopen")
    );
    assert_eq!(fs::read(dest).unwrap(), committed);
    assert_eq!(fs::read(dir.path().join(LEGACY_FILE)).unwrap(), original);
    let mut latest = load_dir(dir.path()).unwrap().unwrap();
    assert_eq!(
        latest.replica.text(&latest.note_id).unwrap(),
        "первая запись"
    );
    latest.sheets_enabled = false;
    latest.save_dir(dir.path()).unwrap();
    assert!(!load_dir(dir.path()).unwrap().unwrap().sheets_enabled);
}

#[test]
fn invalid_first_attempt_keeps_source_and_can_be_retried() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join(LEGACY_FILE);
    let target = dir.path().join(LOCAL_FILE);
    assert!(migrate_dir(dir.path()).unwrap().is_none());
    let mut initial = saved();
    initial.workbook = "{invalid".into();
    let invalid = raw(&initial);
    fs::write(&source, &invalid).unwrap();
    assert!(migrate_dir(dir.path()).is_err());
    assert_eq!(fs::read(&source).unwrap(), invalid);
    assert!(!target.exists());

    fs::write(&source, raw(&saved())).unwrap();
    fs::write(&target, b"invalid existing local data").unwrap();
    assert!(migrate_dir(dir.path()).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"invalid existing local data");
    fs::remove_file(target).unwrap();
    assert!(migrate_dir(dir.path()).unwrap().is_some());
}

#[test]
fn concurrent_native_openers_migrate_once() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(LEGACY_FILE), raw(&saved())).unwrap();
    let (a, b) = std::thread::scope(|scope| {
        let migrate = || {
            let workspace = migrate_dir(dir.path()).unwrap().unwrap();
            assert_eq!(workspace.replica.objects().unwrap().len(), 2);
            (workspace.note_id, workspace.workbook_id)
        };
        let a = scope.spawn(migrate);
        let b = scope.spawn(migrate);
        (a.join().unwrap(), b.join().unwrap())
    });
    assert_eq!(a, b);
}
