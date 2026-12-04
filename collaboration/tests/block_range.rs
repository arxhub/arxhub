use arx_collaboration::{BlockCommand, BlockDestination, BlockSelection, BlockTextRange, Replica};
use serde_json::{Value, json};

fn note(blocks: Value) -> (Replica, String) {
    let source = json!({"version":1,"doc":{"type":"doc","content":blocks}});
    let mut replica = Replica::new();
    let id = replica
        .create("selection.arx", &serde_json::to_vec(&source).unwrap())
        .unwrap();
    (replica, id)
}

fn paragraph(id: &str, text: &str) -> Value {
    json!({"type":"paragraph","attrs":{"arxId":id},"content":[{"type":"text","text":text}]})
}

fn content(replica: &Replica, note: &str) -> Value {
    serde_json::from_slice::<Value>(&replica.file(note).unwrap()).unwrap()["doc"]["content"].clone()
}

#[test]
fn replacing_three_blocks_keeps_left_identity_suffix_marks_and_one_history_step() {
    let blocks = json!([
        {"type":"heading","attrs":{"arxId":"a","level":2,"future":"kept"},"content":[
            {"type":"text","text":"А🙂","marks":[{"type":"strong"}]},
            {"type":"text","text":"остаток"}
        ]},
        {"type":"heading","attrs":{"arxId":"b","level":3},"content":[{"type":"text","text":"середина"}]},
        {"type":"paragraph","attrs":{"arxId":"c"},"content":[
            {"type":"text","text":"é"},
            {"type":"text","text":"хвост","marks":[{"type":"link","attrs":{"href":"arx://note/target","future":[1]}}]}
        ]},
        {"type":"future_plugin","attrs":{"arxId":"future"},"extension":{"keep":[null,1]}}
    ]);
    let (mut replica, note) = note(blocks.clone());
    let result = replica
        .replace_block_range(&note, "a", 2, "c", 2, "✓")
        .unwrap();
    assert_eq!(
        result.selection,
        Some(BlockSelection::Text {
            block: "a".into(),
            start: 3,
            end: 3
        })
    );
    let changed = content(&replica, &note);
    assert_eq!(changed.as_array().unwrap().len(), 2);
    assert_eq!(changed[0]["attrs"], blocks[0]["attrs"]);
    assert_eq!(changed[0]["type"], "heading");
    assert_eq!(
        changed[0]["content"],
        json!([
            blocks[0]["content"][0],
            {"type":"text","text":"✓"},
            blocks[2]["content"][1]
        ])
    );
    assert_eq!(changed[1], blocks[3]);

    let (undone, restored) = replica.undo_local_for_with_range(&note).unwrap();
    assert!(undone);
    assert_eq!(
        restored,
        Some(BlockTextRange {
            first: "a".into(),
            start: 2,
            last: "c".into(),
            end: 2,
        })
    );
    assert_eq!(content(&replica, &note), blocks);
    assert!(!replica.can_undo_local_for(&note));
    let (redone, restored) = replica.redo_local_for_with_range(&note).unwrap();
    assert!(redone);
    assert_eq!(
        restored,
        Some(BlockTextRange {
            first: "a".into(),
            start: 3,
            last: "a".into(),
            end: 3,
        })
    );
    assert_eq!(content(&replica, &note), changed);
    assert!(!replica.can_redo_local_for(&note));

    let mut reopened = Replica::load(&replica.save()).unwrap();
    assert_eq!(content(&reopened, &note), changed);
    let history = reopened.history();
    assert_eq!(
        history
            .iter()
            .filter(|revision| revision.message == "edit note blocks")
            .count(),
        1
    );
}

#[test]
fn rejected_ranges_leave_content_heads_and_history_unchanged() {
    let blocks = json!([
        paragraph("a", "a\u{301} x"),
        paragraph("b", "👩‍💻 y"),
        {"type":"future_plugin","attrs":{"arxId":"opaque"},"payload":[1]},
        paragraph("c", "later"),
        {"type":"paragraph","attrs":{"arxId":"custom","future":[1]},"content":[{"type":"text","text":"kept"}]},
        {"type":"blockquote","attrs":{"arxId":"quote"},"content":[paragraph("nested", "text")]}
    ]);
    let (mut replica, note) = note(blocks.clone());
    let heads = replica.heads();
    for (first, start, last, end) in [
        ("a", 1, "b", 0), // combining mark
        ("a", 2, "b", 2), // ZWJ emoji
        ("b", 0, "a", 0), // reversed block order
        ("a", 4, "a", 0), // reversed same-block range
        ("a", 0, "a", 50),
        ("a", 0, "c", 0),      // crosses opaque block
        ("c", 0, "custom", 0), // would discard custom attrs
        ("c", 0, "nested", 0), // different immediate parent
    ] {
        assert!(
            replica
                .replace_block_range(&note, first, start, last, end, "x")
                .is_err()
        );
        assert_eq!(replica.heads(), heads);
        assert_eq!(content(&replica, &note), blocks);
        assert!(!replica.can_undo_local_for(&note));
    }
    let unchanged = replica
        .replace_block_range(&note, "a", 0, "a", 2, "a\u{301}")
        .unwrap();
    assert_eq!(
        unchanged.selection,
        Some(BlockSelection::Text {
            block: "a".into(),
            start: 2,
            end: 2
        })
    );
    assert_eq!(replica.heads(), heads);
    assert!(!replica.can_undo_local_for(&note));
}

#[test]
fn replacement_converges_with_peer_edits_and_undo_recovers_edited_hidden_block() {
    let (mut local, note) = note(json!([
        paragraph("a", "left selected"),
        paragraph("b", "right tail"),
        paragraph("outside", "outside")
    ]));
    let mut peer = local.fork();
    local
        .replace_block_range(&note, "a", 5, "b", 6, "x ")
        .unwrap();
    peer.replace_block_range(&note, "a", 0, "a", 0, "peer ")
        .unwrap();
    peer.replace_block_range(&note, "b", 10, "b", 10, "!")
        .unwrap();
    peer.replace_block_range(&note, "outside", 7, "outside", 7, "!")
        .unwrap();
    local.merge(&mut peer).unwrap();
    peer.merge(&mut local).unwrap();
    let changed = content(&local, &note);
    assert_eq!(changed, content(&peer, &note));
    assert_eq!(changed[0]["content"][0]["text"], "peer left x tail");
    assert_eq!(changed[1], paragraph("outside", "outside!"));

    assert_eq!(
        local.undo_local_for_with_range(&note).unwrap(),
        (true, None)
    );
    let undone = content(&local, &note);
    assert_eq!(
        undone,
        json!([
            paragraph("a", "peer left selected"),
            paragraph("b", "right tail!"),
            paragraph("outside", "outside!")
        ])
    );
    assert_eq!(
        local.redo_local_for_with_range(&note).unwrap(),
        (true, None)
    );
    assert_eq!(content(&local, &note), changed);
}

#[test]
fn caret_advances_past_a_grapheme_joined_at_the_former_block_boundary() {
    let (mut replica, note) = note(json!([paragraph("a", "e"), paragraph("b", "\u{301}x")]));
    let result = replica
        .replace_block_range(&note, "a", 1, "b", 0, "")
        .unwrap();
    assert_eq!(
        content(&replica, &note),
        json!([paragraph("a", "e\u{301}x")])
    );
    assert_eq!(
        result.selection,
        Some(BlockSelection::Text {
            block: "a".into(),
            start: 2,
            end: 2
        })
    );
}

#[test]
fn restored_selection_does_not_span_a_concurrently_inserted_block() {
    let (mut local, note) = note(json!([paragraph("a", "first"), paragraph("b", "second")]));
    let mut peer = local.fork();
    local
        .replace_block_range(&note, "a", 1, "b", 1, "")
        .unwrap();
    let inserted = peer
        .execute_block(
            &note,
            BlockCommand::Insert {
                destination: BlockDestination::After("a".into()),
                block: paragraph("unused", "peer"),
            },
        )
        .unwrap();
    let Some(BlockSelection::Block(id)) = inserted.selection else {
        panic!("expected inserted block")
    };
    local.merge(&mut peer).unwrap();
    assert_eq!(
        local.undo_local_for_with_range(&note).unwrap(),
        (true, None)
    );
    assert_eq!(
        content(&local, &note),
        json!([
            paragraph("a", "first"),
            paragraph(&id, "peer"),
            paragraph("b", "second")
        ])
    );
}

#[test]
fn split_selection_keeps_the_right_paragraph_id_metadata_and_marks() {
    let source = json!([
        paragraph("a", "left selected"),
        paragraph("middle", "middle"),
        {"type":"heading","attrs":{"arxId":"b","level":2,"future":[1]},"content":[
            {"type":"text","text":"selection "},
            {"type":"text","text":"right","marks":[{"type":"strong"}]}
        ]}
    ]);
    let (mut replica, note) = note(source.clone());
    let result = replica.split_block_range(&note, "a", 5, "b", 10).unwrap();
    assert_eq!(
        result.selection,
        Some(BlockSelection::Text {
            block: "b".into(),
            start: 0,
            end: 0
        })
    );
    let mut right = source[2].clone();
    right["content"] = json!([source[2]["content"][1]]);
    let changed = json!([paragraph("a", "left "), right]);
    assert_eq!(content(&replica, &note), changed);
    assert_eq!(
        replica.undo_local_for_with_range(&note).unwrap(),
        (
            true,
            Some(BlockTextRange {
                first: "a".into(),
                start: 5,
                last: "b".into(),
                end: 10,
            })
        )
    );
    assert_eq!(content(&replica, &note), source);
    assert!(!replica.can_undo_local_for(&note));
    assert_eq!(
        replica.redo_local_for_with_range(&note).unwrap(),
        (
            true,
            Some(BlockTextRange {
                first: "b".into(),
                start: 0,
                last: "b".into(),
                end: 0,
            })
        )
    );
    assert_eq!(content(&replica, &note), changed);
}

#[test]
fn formatting_across_paragraphs_preserves_text_and_undoes_in_one_step() {
    let source = json!([
        paragraph("a", "А🙂"),
        paragraph("b", "Днём"),
        paragraph("c", "Берег")
    ]);
    let (mut r, note) = note(source.clone());
    let range = BlockTextRange {
        first: "a".into(),
        start: 1,
        last: "c".into(),
        end: 1,
    };
    r.format_block_range(&note, range.clone(), json!({"type":"highlight"}), true)
        .unwrap();
    let updated = content(&r, &note);
    for (row, run, text) in [(0, 1, "🙂"), (1, 0, "Днём"), (2, 0, "Б")] {
        assert_eq!(updated[row]["content"][run]["text"], text);
        assert_eq!(
            updated[row]["content"][run]["marks"][0]["type"],
            "highlight"
        );
    }
    let (_, selection) = r.undo_local_for_with_range(&note).unwrap();
    assert_eq!(selection, Some(range));
    assert_eq!(content(&r, &note), source);
}
