use crate::*;
use arx_core::{App, BootOptions, PluginRegistration};

fn boot(disabled: &[&str]) -> App {
    App::boot(
        [
            PluginRegistration::new(EDITOR_MANIFEST, || Ok(Box::new(EditorPlugin))),
            PluginRegistration::new(SHEETS_MANIFEST, || Ok(Box::new(SheetsPlugin))),
        ],
        BootOptions {
            disabled,
            maintenance: false,
        },
    )
    .unwrap()
}

fn json_value(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap()
}

#[test]
fn shared_sheet_range_keeps_address_limits_and_one_based_rows() {
    assert_eq!(
        sheet_range("$Z$9:aa10"),
        Some(vec![
            (9, vec!["Z".into(), "AA".into()]),
            (10, vec!["Z".into(), "AA".into()])
        ])
    );
    assert!(sheet_range("A1:A21").is_none());
    assert!(sheet_range("A1:I1").is_none());
    assert!(sheet_range("B2:A1").is_none());
}

#[test]
fn edits_note_and_companion_in_one_undo_order() {
    let app = boot(&[]);
    let editor = app.extensions().get::<EditorExtension>().unwrap();
    let sheets = app.extensions().get::<SheetsExtension>().unwrap();
    let mut document = editor.open_demo().unwrap();
    assert!(matches!(
        &editor.blocks(&document)[..],
        [
            Block::Paragraph { index: 0, .. },
            Block::Extension { index: 1, kind },
            Block::Paragraph { index: 2, .. }
        ] if kind == SHEET_BLOCK
    ));

    let spreadsheet = sheets.block(&document, 1).unwrap();
    assert_eq!(
        (&*spreadsheet.path, &*spreadsheet.sheet, &*spreadsheet.range),
        (DEMO_WORKBOOK_PATH, "План", "A1:B4")
    );
    assert_eq!(
        (
            &*spreadsheet.rows[1][1].address,
            &*spreadsheet.rows[1][1].text
        ),
        ("B2", "3")
    );
    assert!(!sheets.edit_cell(&mut document, 1, "B2", "3").unwrap());
    assert!(sheets.edit_cell(&mut document, 1, "C2", "5").is_err());
    assert!(!document.can_undo());

    assert!(
        editor
            .edit_paragraph(&mut document, 0, "План обновлён.")
            .unwrap()
    );
    assert!(sheets.edit_cell(&mut document, 1, "B2", "5").unwrap());
    let reopened = editor
        .open(&document.note_json(), &document.workbook_json())
        .unwrap();
    assert_eq!(sheets.block(&reopened, 1).unwrap().rows[1][1].text, "5");
    assert_eq!(
        editor.blocks(&reopened)[0],
        Block::Paragraph {
            index: 0,
            text: "План обновлён.".into()
        },
    );
    assert_eq!(
        json_value(&document.note_json())["doc"]["content"][1],
        json_value(DEMO_NOTE)["doc"]["content"][1]
    );

    assert!(document.undo());
    assert_eq!(
        json_value(&document.workbook_json()),
        json_value(DEMO_WORKBOOK)
    );
    assert!(sheets.edit_cell(&mut document, 1, "B2", "").unwrap());
    assert!(
        json_value(&document.workbook_json())["sheets"][0]["sheet"]["cells"]
            .get("B2")
            .is_none()
    );
    assert!(document.undo());
    assert_eq!(
        json_value(&document.workbook_json()),
        json_value(DEMO_WORKBOOK)
    );
    assert!(document.undo());
    assert_eq!(json_value(&document.note_json()), json_value(DEMO_NOTE));
    assert!(!document.undo());
}

#[test]
fn editing_with_sheets_disabled_retains_the_original_unknown_block_and_metadata() {
    let app = boot(&[SHEETS_MANIFEST.name]);
    let editor = app.extensions().get::<EditorExtension>().unwrap();
    assert!(app.extensions().get::<SheetsExtension>().is_err());

    let mut original = json_value(DEMO_NOTE);
    original["other_metadata"] = json!({ "keep": true });
    original["doc"]["content"][1]["attrs"]["custom"] = json!(["future", 2]);
    let mut document = editor.open(&original.to_string(), DEMO_WORKBOOK).unwrap();
    assert_eq!(
        editor.blocks(&document)[1],
        Block::Unknown {
            index: 1,
            kind: SHEET_BLOCK.into()
        },
    );
    assert!(
        editor
            .edit_paragraph(&mut document, 1, "Попытка правки")
            .is_err()
    );
    assert!(editor.edit_paragraph(&mut document, 2, "").unwrap());
    original["doc"]["content"][2] = json!({"type": "paragraph"});
    assert_eq!(json_value(&document.note_json()), original);
    assert_eq!(
        json_value(&document.workbook_json()),
        json_value(DEMO_WORKBOOK)
    );

    let enabled = boot(&[]);
    let editor = enabled.extensions().get::<EditorExtension>().unwrap();
    let reopened = editor
        .open(&document.note_json(), &document.workbook_json())
        .unwrap();
    let sheets = enabled.extensions().get::<SheetsExtension>().unwrap();
    assert_eq!(sheets.block(&reopened, 1).unwrap().rows[1][1].text, "3");

    original["plugins"]["arxhub.sheets.embed"] = json!(2);
    let future = editor.open(&original.to_string(), DEMO_WORKBOOK).unwrap();
    assert!(matches!(editor.blocks(&future)[1], Block::Unknown { .. }));
    assert!(sheets.block(&future, 1).is_err());
}
