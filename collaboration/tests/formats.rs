#![cfg(not(target_arch = "wasm32"))]

use arx_collaboration::{
    Checkout, Error, FormatContribution, FormatRead, FormatRegistry, FormatWrite, Kind,
    ObjectFormat, Result, arx_format_plugin, arxs_format_plugin, format_plugin,
    format_registry_plugin,
};
use arx_core::runtime::{Runtime, ServicePlugin};
use automerge::{ObjType, ReadDoc, transaction::Transactable};
use std::fs;

const MEMO: &[u8] = b"memo\0Written offline";
const EDIT: &[u8] = b"memo\0Changed externally";
const NOTE: &[u8] = include_bytes!("../../editor/fixtures/Заметка.arx");

struct Memo;

fn decode(bytes: &[u8]) -> Result<&str> {
    bytes
        .strip_prefix(b"memo\0")
        .and_then(|text| std::str::from_utf8(text).ok())
        .ok_or_else(|| Error::Invalid("invalid memo".into()))
}

impl ObjectFormat for Memo {
    fn extension(&self) -> &'static str {
        "memo"
    }

    fn import(&self, mut object: FormatWrite<'_>, bytes: &[u8]) -> Result<()> {
        let (doc, entry) = object.state();
        let text = doc.put_object(entry, "body", ObjType::Text)?;
        doc.splice_text(text, 0, 0, decode(bytes)?)?;
        Ok(())
    }

    fn project(&self, object: FormatRead<'_>) -> Result<Vec<u8>> {
        let (doc, entry) = object.state();
        let (_, text) = doc
            .get(entry, "body")?
            .ok_or_else(|| Error::Invalid("memo body missing".into()))?;
        Ok([b"memo\0".as_slice(), doc.text(text)?.as_bytes()].concat())
    }

    fn apply_external(&self, mut object: FormatWrite<'_>, bytes: &[u8]) -> Result<()> {
        let (doc, entry) = object.state();
        let (_, text) = doc
            .get(entry, "body")?
            .ok_or_else(|| Error::Invalid("memo body missing".into()))?;
        doc.update_text(&text, decode(bytes)?)?;
        Ok(())
    }
}

fn configured() -> FormatRegistry {
    let runtime = Runtime::launch(
        vec![
            format_registry_plugin(),
            arx_format_plugin(),
            arxs_format_plugin(),
            format_plugin("memo-format", Memo),
        ],
        &["object-formats", "memo-format"],
    )
    .unwrap();
    runtime.services().get::<FormatRegistry>().unwrap().clone()
}

#[test]
fn format_plugin_imports_reconciles_and_projects_and_disabled_handler_preserves_history() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft.memo");
    fs::write(&path, MEMO).unwrap();
    fs::write(dir.path().join("note.arx"), NOTE).unwrap();

    let mut checkout = Checkout::open_with_formats(dir.path(), configured()).unwrap();
    assert!(checkout.reconcile().unwrap().is_empty());
    let object = checkout
        .replica()
        .resolve_path("draft.memo")
        .unwrap()
        .unwrap();
    assert_eq!(object.format, "memo");
    assert_eq!(object.kind, Kind::Other);
    let initial = checkout.replica_mut().heads();
    assert_eq!(checkout.replica().file(&object.id).unwrap(), MEMO);

    fs::write(&path, EDIT).unwrap();
    checkout.materialize().unwrap();
    assert_eq!(checkout.replica().file(&object.id).unwrap(), EDIT);
    assert_eq!(
        checkout
            .replica_mut()
            .file_at(&object.id, &initial)
            .unwrap(),
        MEMO
    );
    // Failing after a tentative write never leaves a half-created object.
    assert!(
        checkout
            .replica_mut()
            .create("broken.memo", b"broken")
            .is_err()
    );
    assert!(
        checkout
            .replica()
            .resolve_path("broken.memo")
            .unwrap()
            .is_none()
    );
    let changed = checkout.replica_mut().heads();
    drop(checkout);

    let mut disabled = Checkout::open(dir.path()).unwrap();
    assert!(!disabled.replica().formats().handles("draft.memo"));
    assert_eq!(
        disabled
            .replica()
            .resolve_path("draft.memo")
            .unwrap()
            .unwrap()
            .id,
        object.id
    );
    assert!(disabled.replica().file(&object.id).is_err());
    assert!(disabled.reconcile().unwrap().is_empty());
    assert_eq!(disabled.replica_mut().heads(), changed);
    fs::write(&path, b"memo\0Updated while disabled").unwrap();
    disabled.materialize().unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"memo\0Updated while disabled");
    assert_eq!(disabled.replica_mut().heads(), changed);
    drop(disabled);

    let mut restored = Checkout::open_with_formats(dir.path(), configured()).unwrap();
    assert!(restored.reconcile().unwrap().is_empty());
    assert_eq!(
        restored.replica().file(&object.id).unwrap(),
        b"memo\0Updated while disabled"
    );
    assert_eq!(
        restored
            .replica_mut()
            .file_at(&object.id, &initial)
            .unwrap(),
        MEMO
    );
}

#[test]
fn failed_format_registration_never_enters_registry() {
    let failed = ServicePlugin::new("failed-format", |context| {
        context.contribute("memo", FormatContribution::new(Memo))?;
        Err("failed before startup finished".into())
    })
    .contributes::<FormatContribution>();
    let runtime =
        Runtime::launch(vec![format_registry_plugin(), failed], &["object-formats"]).unwrap();
    assert!(
        !runtime
            .services()
            .get::<FormatRegistry>()
            .unwrap()
            .handles("draft.memo")
    );
    assert_eq!(runtime.failures().len(), 1);
}
