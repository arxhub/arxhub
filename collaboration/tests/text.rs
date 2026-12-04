use arx_collaboration::{Replica, TextBuffer, TextSource, changed_range, text_file_extensions};
use serde_json::{Value, json};

#[test]
fn a_contributed_utf8_extension_uses_the_same_text_editor() {
    use arx_collaboration::{FormatRegistry, TextFile};
    let mut formats = FormatRegistry::default();
    formats.register(TextFile("wgsl")).unwrap();
    assert!(formats.is_source_extension("wgsl"));
    let mut replica = Replica::with_formats(formats);
    let id = replica.create("shader.wgsl", b"").unwrap();
    replica
        .replace_source(TextSource::File(&id), "fn main() {}")
        .unwrap();
    assert_eq!(replica.file(&id).unwrap(), b"fn main() {}");
}

#[test]
fn named_source_files_and_uppercase_suffixes_roundtrip_through_the_vault() {
    let mut replica = Replica::new();
    for (path, format) in [
        ("ci/Dockerfile", "dockerfile"),
        ("ci/Jenkinsfile", "groovy"),
        (".bashrc", "sh"),
        ("ui/View.TSX", "tsx"),
    ] {
        let id = replica.create(path, "ёж🙂\r\n".as_bytes()).unwrap();
        assert_eq!(replica.object(&id).unwrap().format, format);
        assert_eq!(
            replica.read_source(TextSource::File(&id)).unwrap(),
            "ёж🙂\r\n"
        );
    }
    assert!(replica.create("unmanaged", b"text").is_err());
}

#[test]
fn text_formats_roundtrip_utf8_and_reject_invalid_bytes() {
    let source = "\u{feff}тест\r\n";
    let mut replica = Replica::new();
    for extension in text_file_extensions() {
        let path = format!("source.{extension}");
        let id = replica.create(&path, source.as_bytes()).unwrap();
        assert_eq!(replica.file(&id).unwrap(), source.as_bytes());
        assert_eq!(replica.read_source(TextSource::File(&id)).unwrap(), source);
        let heads = replica.heads();
        assert!(replica.apply_external(&id, b"\xff").is_err());
        assert_eq!(replica.heads(), heads);
        replica.apply_external(&id, b"changed\r\n").unwrap();
        assert_eq!(replica.file(&id).unwrap(), b"changed\r\n");
    }
    assert!(replica.create("invalid.txt", b"\xff").is_err());
    assert!(replica.resolve_path("invalid.txt").unwrap().is_none());
    let saved = replica.save();
    let reopened = Replica::load(&saved).unwrap();
    let id = reopened.resolve_path("source.rs").unwrap().unwrap().id;
    assert_eq!(
        reopened.read_source(TextSource::File(&id)).unwrap(),
        "changed\r\n"
    );
}

#[test]
fn byte_splices_and_diffs_keep_graphemes_and_crlf_whole() {
    let before = "aé👩‍💻\r\ne\u{301}";
    let after = "aé👩‍🔬\r\ne\u{301}";
    let (range, insert) = changed_range(before, after);
    assert_eq!(&before[range.clone()], "👩‍💻");
    assert_eq!(insert, "👩‍🔬");
    let buffer = TextBuffer::new(before);
    assert_eq!(buffer.next_boundary(1), Some(3));
    assert_eq!(buffer.previous_boundary(3), Some(1));
    assert_eq!(buffer.splice(range, insert).unwrap(), after);
    let mut replica = Replica::new();
    let id = replica.create("notes.markdown", before.as_bytes()).unwrap();
    let source = TextSource::File(&id);
    let crlf = before.find("\r\n").unwrap();
    let heads = replica.heads();
    for invalid in [2, crlf + 1, before.len() - 2, before.len() + 1] {
        assert!(
            replica
                .splice_source(source, invalid..invalid, "x")
                .is_err()
        );
    }
    assert_eq!(replica.heads(), heads);
    assert!(replica.replace_source(source, after).unwrap());
    assert!(!replica.replace_source(source, after).unwrap());
    assert!(replica.undo_local_for(&id).unwrap());
    assert_eq!(replica.read_source(source).unwrap(), before);
    assert!(replica.redo_local_for(&id).unwrap());
    assert_eq!(replica.read_source(source).unwrap(), after);
    assert!(replica.undo_local_for(&id).unwrap());
    assert_eq!(replica.read_source(source).unwrap(), before);
}

#[test]
fn undo_redo_keeps_peer_text_between_inserted_runs_and_other_object_history() {
    let mut first = Replica::new();
    let id = first.create("source.txt", b"ab").unwrap();
    let another = first.create("second.md", b"# x").unwrap();
    let text = TextSource::File(&id);
    let second = TextSource::File(&another);
    first.splice_source(text, 1..1, "XY").unwrap();
    let mut peer = first.fork();
    peer.splice_source(text, 2..2, "!").unwrap();
    first.merge(&mut peer).unwrap();
    assert_eq!(first.read_source(text).unwrap(), "aX!Yb");
    first.replace_source(second, "# y").unwrap();
    assert!(first.undo_local_for(&another).unwrap());
    assert!(first.undo_local_for(&id).unwrap());
    assert_eq!(first.read_source(text).unwrap(), "a!b");
    peer.merge(&mut first).unwrap();
    peer.splice_source(text, 3..3, ".").unwrap();
    first.merge(&mut peer).unwrap();
    assert!(first.redo_local_for(&id).unwrap());
    assert_eq!(first.read_source(text).unwrap(), "aX!Yb.");
    assert!(first.can_redo_local_for(&another));
    assert!(first.undo_local_for(&id).unwrap());
    first.replace_source(text, "remote!").unwrap();
    assert!(!first.can_redo_local_for(&id));
    assert!(first.redo_local_for(&another).unwrap());
    assert_eq!(first.read_source(second).unwrap(), "# y");
}

#[test]
fn code_block_uses_same_source_buffer_and_keeps_opaque_neighbours() {
    let opaque = json!({"type":"vendor_widget","attrs":{"custom":[1,2],"arxId":"opaque"}});
    let note = json!({"version":1,"doc":{"type":"doc","content":[
        {"type":"code_block","attrs":{"language":"rust","arxId":"code"},"content":[{"type":"text","text":"fn main() {}\r\n"}]},
        opaque.clone()
    ]},"plugins":{"vendor":"retained"}});
    let mut local = Replica::new();
    let id = local
        .create("code.arx", &serde_json::to_vec(&note).unwrap())
        .unwrap();
    let block = local.note_blocks(&id).unwrap()[0].id.clone();
    let text = TextSource::CodeBlock {
        note: &id,
        block: &block,
    };
    assert_eq!(local.read_source(text).unwrap(), "fn main() {}\r\n");
    let mut remote = local.fork();
    local.splice_source(text, 3..7, "demo").unwrap();
    remote.splice_source(text, 14..14, "// peer").unwrap();
    local.merge(&mut remote).unwrap();
    assert!(local.undo_local_for(&id).unwrap());
    assert_eq!(local.read_source(text).unwrap(), "fn main() {}\r\n// peer");
    assert!(local.redo_local_for(&id).unwrap());
    assert_eq!(local.read_source(text).unwrap(), "fn demo() {}\r\n// peer");
    let reopened = Replica::load(&local.save()).unwrap();
    assert_eq!(
        reopened.read_source(text).unwrap(),
        "fn demo() {}\r\n// peer"
    );
    let projected: Value = serde_json::from_slice(&reopened.file(&id).unwrap()).unwrap();
    assert_eq!(projected["plugins"], note["plugins"]);
    assert_eq!(
        projected["doc"]["content"][0]["attrs"],
        note["doc"]["content"][0]["attrs"]
    );
    assert_eq!(projected["doc"]["content"][1], opaque);
}

#[test]
fn shared_undo_restores_removed_inline_marks() {
    let source = json!({"version":1,"doc":{"type":"doc","content":[
        {"type":"heading","attrs":{"level":2,"arxId":"heading"},"content":[
            {"type":"text","text":"a"},
            {"type":"text","text":"é","marks":[{"type":"strong"}]},
            {"type":"text","text":"z"}
        ]}
    ]}});
    let mut replica = Replica::new();
    let id = replica
        .create("marked.arx", &serde_json::to_vec(&source).unwrap())
        .unwrap();
    let block = replica.note_blocks(&id).unwrap()[0].id.clone();
    replica.edit_text_block_by_id(&id, &block, "az").unwrap();
    assert!(replica.undo_local_for(&id).unwrap());
    assert_eq!(
        replica.open_note_block(&id, &block).unwrap().unwrap().raw["content"],
        source["doc"]["content"][0]["content"]
    );
    assert!(replica.redo_local_for(&id).unwrap());
    assert_eq!(
        replica.open_note_block(&id, &block).unwrap().unwrap().text,
        "az"
    );
}
