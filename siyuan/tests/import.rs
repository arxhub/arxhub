use arx_collaboration::Replica;
use arx_siyuan::read_zip;
use serde_json::{Value, json};
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn doc(id: &str, title: &str, children: &[Value]) -> Vec<u8> {
    serde_json::to_vec(
        &json!({"Type":"NodeDocument","ID":id,"Properties":{"title":title},"Children":children}),
    )
    .unwrap()
}

fn p(id: &str, text: &str) -> Value {
    json!({"Type":"NodeParagraph","ID":id,"Children":[{"Type":"NodeText","Data":text}]})
}

#[test]
fn equations_keep_latex_and_inline_marks_through_import_edit_undo_and_reopen() {
    let source = r"v=\frac{s}{t}";
    let data = doc(
        "math",
        "Путь",
        &[
            json!({"Type":"NodeMathBlock","ID":"speed","Children":[
                {"Type":"NodeMathBlockOpenMarker","Data":"$$"},
                {"Type":"NodeMathBlockContent","Data":source},
                {"Type":"NodeMathBlockCloseMarker","Data":"$$"}
            ]}),
            json!({"Type":"NodeParagraph","ID":"units","Children":[
                {"Type":"NodeText","Data":"Где "},
                {"Type":"NodeTextMark","TextMarkType":"inline-math","TextMarkInlineMathContent":"t^2"},
                {"Type":"NodeText","Data":" — время."}
            ]}),
        ],
    );
    let archive = read_zip(Cursor::new(zip(&[("data/book/math.sy", &data)]))).unwrap();
    let mut replica = Replica::new();
    let report = archive.plan.apply(&mut replica).unwrap();
    let note = &report.objects["math"];
    let rows = replica.note_blocks(note).unwrap();
    assert_eq!(rows[0].kind, "math_block");
    assert_eq!(rows[0].text, source);
    assert!(rows[0].editable_text);
    assert_eq!(
        rows[1].raw["content"][1]["marks"],
        json!([{"type":"inline_math"}])
    );
    let replacement = r"v=\frac{2s}{t}";
    replica
        .edit_text_block_by_id(note, "speed", replacement)
        .unwrap();
    assert!(replica.undo_local_for(note).unwrap());
    assert_eq!(replica.note_blocks(note).unwrap()[0].text, source);
    replica
        .edit_text_block_by_id(note, "speed", replacement)
        .unwrap();
    let reopened = Replica::load(&replica.save()).unwrap();
    assert_eq!(reopened.note_blocks(note).unwrap()[0].text, replacement);
    assert_eq!(reopened.note_blocks(note).unwrap()[1].raw, rows[1].raw);
}

#[test]
fn imported_code_is_an_editable_arx_block_and_survives_reimport() {
    use arx_collaboration::{BlockCommand, BlockDestination, TextSource};
    let data = doc(
        "sample",
        "Заметка",
        &[
            p("intro", "Введение"),
            json!({"Type":"NodeCodeBlock","ID":"snippet","Children":[{"Type":"NodeCodeBlockFenceInfoMarker","CodeBlockInfo":"cnVzdA=="},{"Type":"NodeCodeBlockCode","Data":"let x = 1;"}]}),
            json!({"Type":"NodeIFrame","ID":"opaque","Data":"opaque data"}),
        ],
    );
    let archive = read_zip(Cursor::new(zip(&[("data/book/sample.sy", &data)]))).unwrap();
    let mut replica = Replica::new();
    let report = archive.plan.apply(&mut replica).unwrap();
    let note = &report.objects["sample"];
    assert!(replica.object(note).unwrap().path.ends_with(".arx"));
    let original = replica
        .open_note_block(note, "opaque")
        .unwrap()
        .unwrap()
        .raw;
    assert_eq!(
        replica
            .open_note_block(note, "snippet")
            .unwrap()
            .unwrap()
            .raw["attrs"]["language"],
        "rust"
    );
    let target = TextSource::CodeBlock {
        note,
        block: "snippet",
    };
    replica.splice_source(target, 8..9, "42").unwrap();
    replica
        .execute_block(
            note,
            BlockCommand::Move {
                block: "snippet".into(),
                destination: BlockDestination::Before("intro".into()),
            },
        )
        .unwrap();
    let mut reopened = Replica::load(&replica.save()).unwrap();
    assert_eq!(
        archive.plan.apply(&mut reopened).unwrap().already_imported,
        1
    );
    assert_eq!(reopened.note_blocks(note).unwrap()[0].id, "snippet");
    assert_eq!(reopened.read_source(target).unwrap(), "let x = 42;");
    assert_eq!(
        reopened
            .open_note_block(note, "opaque")
            .unwrap()
            .unwrap()
            .raw,
        original
    );
}

#[test]
fn plans_real_deflated_zip_converts_structure_and_links_then_reimports_idempotently() {
    let a = doc(
        "note-a",
        "Title",
        &[
            p("content-a", "original"),
            json!({"Type":"NodeParagraph","ID":"links","Children":[
                {"Type":"NodeTextMark","TextMarkType":"block-ref","TextMarkTextContent":"peer","TextMarkBlockRefID":"content-b"},
                {"Type":"NodeImage","Children":[{"Type":"NodeLinkText","Data":"image"},{"Type":"NodeLinkDest","Data":"assets/photo%20one.jpeg"}]},
                {"Type":"NodeTextMark","TextMarkType":"a","TextMarkTextContent":"untrusted","TextMarkAHref":"javascript:alert(1)"},
                {"Type":"NodeTextMark","TextMarkType":"block-ref","TextMarkTextContent":"absent","TextMarkBlockRefID":"no-such-id"}
            ]}),
            json!({"Type":"NodeList","ID":"checklist","ListData":{"Typ":3},"Children":[
                {"Type":"NodeListItem","ID":"checked","Children":[{"Type":"NodeTaskListItemMarker","TaskListItemChecked":true}, p("task-text","done")]}
            ]}),
            json!({"Type":"NodeTable","ID":"table","Children":[{"Type":"NodeTableHead","Children":[
                {"Type":"NodeTableCell","Children":[{"Type":"NodeText","Data":"column"}]}
            ]}]}),
            json!({"Type":"NodeIFrame","ID":"opaque","Data":"<iframe src='https://invalid.test'>"}),
        ],
    );
    let b = doc("note-b", "Другой", &[p("content-b", "target")]);
    let input = zip(&[
        ("data/book/a.sy", &a),
        ("data/book/b.sy", &b),
        ("data/assets/photo one.jpeg", b"sample attachment"),
        ("damaged.sy", b"not-json"),
        (".siyuan/settings.json", b"{}"),
    ]);
    let mut archive = read_zip(Cursor::new(input)).unwrap();
    assert_eq!(archive.plan.notes.len(), 2);
    assert_eq!(archive.plan.assets.len(), 1);
    let asset = archive.plan.assets[0].clone();
    assert!(asset.path.starts_with("Siyuan/assets/"));
    assert!(asset.path.ends_with("/photo one.jpeg.arxlfs"));
    let mut bytes = vec![];
    assert_eq!(archive.copy_asset(&asset, &mut bytes).unwrap(), 17);
    assert_eq!(bytes, b"sample attachment");
    for expected in [
        "unresolved_block",
        "unsupported_link",
        "unsupported_block",
        "unreadable_document",
        "unsupported_entry",
    ] {
        assert!(
            archive
                .plan
                .report
                .issues
                .iter()
                .any(|issue| issue.kind == expected),
            "{expected}"
        );
    }

    let mut replica = Replica::new();
    let applied = archive.plan.apply(&mut replica).unwrap();
    assert_eq!(applied.created, 2);
    let (a_id, b_id) = (&applied.objects["note-a"], &applied.objects["note-b"]);
    assert_eq!(replica.links(a_id).unwrap(), [b_id.as_str()]);
    assert_eq!(
        replica
            .open_note_block(b_id, "content-b")
            .unwrap()
            .unwrap()
            .text,
        "target"
    );
    let a_json: Value = serde_json::from_slice(&replica.file(a_id).unwrap()).unwrap();
    let body = &a_json["doc"]["content"];
    assert_eq!(body[2]["type"], "task_list");
    assert_eq!(body[2]["content"][0]["attrs"]["checked"], true);
    assert_eq!(body[3]["type"], "table");
    assert_eq!(body[4]["attrs"]["raw"]["source"]["Type"], "NodeIFrame");
    let href = |index: usize| body[1]["content"][index]["marks"][0]["attrs"]["href"].as_str();
    assert!(
        href(0)
            .unwrap()
            .contains("#text=&block=content%2Db&document=")
    );
    assert!(href(1).unwrap().contains("/photo%20one%2Ejpeg%2Earxlfs"));
    assert!(href(2).is_none());
    assert!(href(3).is_none());
    assert_eq!(a_json["siyuan"]["sourceId"], "note-a");

    replica.rename(a_id, "renamed.arx").unwrap();
    replica
        .edit_paragraph_by_id(a_id, "content-a", "local edit")
        .unwrap();
    let mut replica = Replica::load(&replica.save()).unwrap();
    let heads = replica.heads();
    let again = archive.plan.apply(&mut replica).unwrap();
    assert_eq!(again.created, 0);
    assert_eq!(again.already_imported, 2);
    assert_eq!(again.objects, applied.objects);
    assert_eq!(replica.heads(), heads);
    assert_eq!(replica.text(a_id).unwrap(), "local edit");
}

#[test]
fn newer_source_and_destination_conflicts_keep_local_data() {
    let source = doc("same", "Title", &[p("p", "original")]);
    let newer = doc("same", "Title changed", &[p("p", "incoming")]);
    let source = read_zip(Cursor::new(zip(&[("a.sy", &source)]))).unwrap();
    let newer = read_zip(Cursor::new(zip(&[("a.sy", &newer)]))).unwrap();
    let mut replica = Replica::new();
    let id = source.plan.apply(&mut replica).unwrap().objects["same"].clone();
    replica
        .edit_paragraph_by_id(&id, "p", "local only")
        .unwrap();
    let heads = replica.heads();
    assert_eq!(newer.plan.apply(&mut replica).unwrap().conflicts.len(), 1);
    assert_eq!(replica.heads(), heads);
    assert_eq!(replica.text(&id).unwrap(), "local only");

    let mut replica = Replica::new();
    let id = replica
        .create(
            &source.plan.notes[0].path,
            br#"{"version":1,"doc":{"type":"doc","content":[]}}"#,
        )
        .unwrap();
    let report = source.plan.apply(&mut replica).unwrap();
    assert_eq!(report.created, 0);
    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(replica.objects().unwrap()[0].id, id);
}

#[test]
fn rejects_traversal_absolute_symlink_and_duplicate_source_identity() {
    let document = doc("note", "name", &[p("block", "text")]);
    for path in [
        "../escape.sy",
        "/root.sy",
        "C:/file.sy",
        "assets/../bad",
        "a\\escape.sy",
        ".arxhub/data",
    ] {
        assert!(
            read_zip(Cursor::new(zip(&[(path, &document)]))).is_err(),
            "{path}"
        );
    }

    let mut input = ZipWriter::new(Cursor::new(Vec::new()));
    input
        .add_symlink("assets/link", "../source", SimpleFileOptions::default())
        .unwrap();
    input
        .start_file("a.sy", SimpleFileOptions::default())
        .unwrap();
    input.write_all(&document).unwrap();
    assert!(read_zip(Cursor::new(input.finish().unwrap().into_inner())).is_err());
    assert!(
        read_zip(Cursor::new(zip(&[
            ("a.sy", &document),
            ("b.sy", &document)
        ])))
        .is_err()
    );
}

#[test]
fn rejects_duplicate_zip_paths_and_excessive_declared_member_count() {
    let a = doc("a", "One", &[p("first", "text")]);
    let b = doc("b", "Two", &[p("second", "text")]);
    let mut input = zip(&[("a.sy", &a), ("b.sy", &b)]);
    for offset in (0..input.len() - 3)
        .filter(|offset| input[*offset..].starts_with(b"b.sy"))
        .collect::<Vec<_>>()
    {
        input[offset] = b'a';
    }
    assert!(read_zip(Cursor::new(input)).is_err());

    let mut input = zip(&[("a.sy", &a)]);
    let eocd = input.len() - 22;
    input[eocd + 8..eocd + 12].copy_from_slice(&[0x01, 0x40, 0x01, 0x40]);
    assert!(read_zip(Cursor::new(input)).is_err());
}

#[test]
fn export_data_preserves_notebook_names_and_parent_pages() {
    let a = doc("parent", "План", &[p("one", "первая")]);
    let b = doc("child", "Встреча", &[p("two", "вторая")]);
    let raw = zip(&[
        (
            "data-20261201/notebook/.siyuan/conf.json",
            br#"{"name":"Work"}"#,
        ),
        ("data-20261201/notebook/parent.sy", &a),
        ("data-20261201/notebook/parent/child.sy", &b),
    ]);
    let result = read_zip(Cursor::new(raw)).unwrap();
    let paths = result
        .plan
        .notes
        .iter()
        .map(|n| n.path.as_str())
        .collect::<Vec<_>>();
    assert!(paths.contains(&"Work/План.arx"));
    assert!(paths.contains(&"Work/План/Встреча.arx"));
}

#[test]
fn superblock_columns_remain_addressable_and_editable_after_reload() {
    let source =
        include_bytes!("../fixtures/columns/data/20261203090000-refbook/20261203090000-route02.sy");
    let archive = read_zip(Cursor::new(zip(&[("data/book/route.sy", source)]))).unwrap();
    let mut replica = Replica::new();
    let applied = archive.plan.apply(&mut replica).unwrap();
    let note = &applied.objects["route-plan"];
    let plan = replica.open_note_block(note, "plan").unwrap().unwrap().raw;
    assert_eq!(plan["type"], "columns");
    assert_eq!(plan["attrs"]["widths"], json!([58.9, 40.1]));
    assert_eq!(plan["content"][0]["type"], "column");
    assert_eq!(plan["content"][1]["attrs"]["arxId"], "timing");
    replica
        .edit_paragraph_by_id(note, "path", "Новый маршрут")
        .unwrap();
    let mut restored = Replica::load(&replica.save()).unwrap();
    assert_eq!(
        restored
            .open_note_block(note, "path")
            .unwrap()
            .unwrap()
            .text,
        "Новый маршрут"
    );
    assert_eq!(
        restored
            .open_note_block(note, "pace")
            .unwrap()
            .unwrap()
            .path,
        [1, 1, 1]
    );
    let previous = restored.file(note).unwrap();
    restored
        .execute_block(
            note,
            arx_collaboration::BlockCommand::UnwrapColumns {
                block: "plan".into(),
            },
        )
        .unwrap();
    let flat = restored.note_blocks(note).unwrap();
    let order: Vec<_> = flat
        .iter()
        .filter(|b| b.path.len() == 1)
        .map(|b| b.id.as_str())
        .collect();
    assert_eq!(
        order,
        [
            "intro",
            "path-heading",
            "path",
            "lunch",
            "pace-heading",
            "pace",
            "speed",
            "meeting"
        ]
    );
    assert!(restored.undo_local_for(note).unwrap());
    assert_eq!(restored.file(note).unwrap(), previous);
}

#[test]
fn reference_page_keeps_image_caption_and_the_real_table_header_and_alignment() {
    let source = include_bytes!(
        "../fixtures/reference/data/20261202090000-refbook/20261202090000-route01.sy"
    );
    let picture =
        include_bytes!("../fixtures/reference/data/assets/route-20261202090100-map0001.png");
    let archive = read_zip(Cursor::new(zip(&[
        ("data/book/route.sy", source),
        ("data/assets/route-20261202090100-map0001.png", picture),
    ])))
    .unwrap();
    let mut r = Replica::new();
    let applied = archive.plan.apply(&mut r).unwrap();
    let note = &applied.objects["20261202090000-route01"];
    let rows = r.note_blocks(note).unwrap();
    let img = rows.iter().find(|b| b.kind == "image_block").unwrap();
    assert_eq!(
        img.raw["attrs"]["path"],
        format!("attachments/{}", archive.plan.assets[0].sha256)
    );
    assert_eq!(
        img.raw["attrs"]["caption"],
        "От станции до пристани вдоль левого берега"
    );
    let table = &rows.iter().find(|b| b.kind == "table").unwrap().raw["content"];
    assert_eq!(table.as_array().unwrap().len(), 3);
    assert_eq!(table[0]["content"][0]["type"], "table_header");
    assert_eq!(table[1]["content"][1]["attrs"]["align"], "right");
}

#[test]
fn media_uses_only_archived_sources_and_keeps_unavailable_embeds() {
    let foreign = json!({"Type":"NodeVideo","ID":"remote","Data":"<video src='https://invalid.test/video.mp4'></video>"});
    let source = doc(
        "media",
        "Запись",
        &[
            json!({"Type":"NodeAudio","ID":"sound","Data":"<audio controls src='assets/one%20A.WAV' data-src='assets/other.mp4'></audio>"}),
            json!({"Type":"NodeVideo","ID":"movie","Data":"<video src='assets/missing' data-src='assets/other.mp4'></video>"}),
            foreign.clone(),
        ],
    );
    let archive = read_zip(Cursor::new(zip(&[
        ("data/book/media.sy", &source),
        ("data/assets/one A.WAV", b"audio"),
        ("data/assets/other.mp4", b"video"),
    ])))
    .unwrap();
    let mut r = Replica::new();
    let note = archive.plan.apply(&mut r).unwrap().objects["media"].clone();
    let blocks = r.note_blocks(&note).unwrap();
    assert_eq!(blocks[0].kind, "audio_block");
    assert_eq!(blocks[0].raw["attrs"]["name"], "one A.WAV");
    assert_eq!(blocks[0].raw["attrs"]["mime"], "audio/wav");
    assert!(
        blocks[0].raw["attrs"]["path"]
            .as_str()
            .unwrap()
            .starts_with("attachments/")
    );
    assert_eq!(blocks[1].kind, "video_block");
    assert_eq!(blocks[1].raw["attrs"]["name"], "other.mp4");
    assert_eq!(blocks[1].raw["attrs"]["mime"], "video/mp4");
    assert_eq!(blocks[2].raw["attrs"]["raw"]["source"], foreign);
}
