use arx_collaboration::{
    BlockCommand as Command, BlockDestination as At, BlockSelection as Select, Replica,
};
use serde_json::{Value, json};

fn fixture() -> (Replica, String) {
    let source = json!({
        "version": 1,
        "future": {"keep": [3, null]},
        "doc": {"type": "doc", "content": [
            {"type": "paragraph", "attrs": {"arxId": "a"}, "content": [{"type": "text", "text": "а🙂ясно"}]},
            {"type": "blockquote", "attrs": {"arxId": "group", "future": [1]}, "content": [
                {"type": "paragraph", "attrs": {"arxId": "b"}, "content": [{"type": "text", "text": "текст"}]},
                {"type": "future_plugin", "attrs": {"arxId": "opaque", "payload": [1, null]}, "new_property": false}
            ]},
            {"type": "paragraph", "attrs": {"arxId": "last"}, "content": [{"type": "text", "text": "конец"}]}
        ]}
    });
    let mut replica = Replica::new();
    let id = replica
        .create("план.arx", &serde_json::to_vec(&source).unwrap())
        .unwrap();
    (replica, id)
}

fn block(replica: &Replica, note: &str, id: &str) -> arx_collaboration::NoteBlock {
    replica.open_note_block(note, id).unwrap().unwrap()
}

fn command(replica: &mut Replica, note: &str, command: Command) -> Option<String> {
    replica
        .execute_block(note, command)
        .unwrap()
        .selection
        .map(|selection| match selection {
            Select::Block(id) | Select::Text { block: id, .. } => id,
            Select::Range(range) => range.first,
        })
}

fn text(block: &str, start: usize, end: usize) -> Select {
    Select::Text {
        block: block.into(),
        start,
        end,
    }
}

#[test]
fn per_block_moves_merge_independent_inserts_and_text_even_after_reload() {
    let (mut local, note) = fixture();
    let mut peer = local.fork();
    let opaque = block(&local, &note, "opaque").raw;
    command(
        &mut local,
        &note,
        Command::Move {
            block: "b".into(),
            destination: At::Before("a".into()),
        },
    );
    let left = command(
        &mut local,
        &note,
        Command::Insert {
            destination: At::After("a".into()),
            block: json!({"type":"paragraph"}),
        },
    )
    .unwrap();
    let right = command(
        &mut peer,
        &note,
        Command::Insert {
            destination: At::After("a".into()),
            block: json!({"type":"paragraph"}),
        },
    )
    .unwrap();
    peer.edit_text_block_by_id(&note, "b", "текст от коллеги")
        .unwrap();
    local.merge(&mut peer).unwrap();
    peer.merge(&mut local).unwrap();
    assert_eq!(local.file(&note).unwrap(), peer.file(&note).unwrap());
    let local = Replica::load(&local.save()).unwrap();
    assert_eq!(block(&local, &note, "b").path, [0]);
    assert_eq!(block(&local, &note, "b").text, "текст от коллеги");
    assert_eq!(block(&local, &note, "opaque").raw, opaque);
    let positions = [
        block(&local, &note, &left).path[0],
        block(&local, &note, &right).path[0],
    ];
    assert_ne!(positions[0], positions[1]);
    assert!(positions.iter().all(|index| (2..4).contains(index)));
}

#[test]
fn split_merge_change_type_and_inline_links_undo_as_single_actions() {
    let (mut replica, note) = fixture();
    let link = json!({"type":"link","attrs":{"href":"arx://note/target","title":"Переход"}});
    command(
        &mut replica,
        &note,
        Command::SetMark {
            selection: text("a", 1, 4),
            mark: link.clone(),
            enabled: true,
        },
    );
    let linked = block(&replica, &note, "a").raw;
    assert_eq!(linked["content"][1]["marks"][0], link);
    let next = command(
        &mut replica,
        &note,
        Command::Split {
            selection: text("a", 2, 2),
        },
    )
    .unwrap();
    assert_eq!(block(&replica, &note, "a").text, "а🙂");
    assert_eq!(block(&replica, &note, &next).text, "ясно");
    assert_eq!(
        block(&replica, &note, &next).raw["content"][0]["marks"][0],
        link
    );
    assert!(replica.undo_local_for(&note).unwrap());
    assert_eq!(block(&replica, &note, "a").raw, linked);
    assert!(replica.open_note_block(&note, &next).unwrap().is_none());
    assert!(replica.redo_local_for(&note).unwrap());
    assert_eq!(block(&replica, &note, &next).text, "ясно");
    command(
        &mut replica,
        &note,
        Command::Merge {
            first: "a".into(),
            second: next.clone(),
        },
    );
    assert_eq!(block(&replica, &note, "a").raw, linked);
    assert!(replica.undo_local_for(&note).unwrap());
    assert_eq!(block(&replica, &note, &next).text, "ясно");
    command(
        &mut replica,
        &note,
        Command::ChangeType {
            block: "a".into(),
            kind: "heading".into(),
        },
    );
    assert_eq!(block(&replica, &note, "a").kind, "heading");
    assert_eq!(block(&replica, &note, "a").raw["attrs"]["level"], 1);
    replica
        .edit_text_block_by_id(&note, "a", "Новый а🙂")
        .unwrap();
    assert_eq!(block(&replica, &note, "a").text, "Новый а🙂");
    assert!(replica.undo_local_for(&note).unwrap());
    assert!(replica.undo_local_for(&note).unwrap());
    assert_eq!(block(&replica, &note, "a").kind, "paragraph");
    assert!(
        replica
            .execute_block(
                &note,
                Command::SetMark {
                    selection: text("a", 0, 1),
                    mark: json!({"type":"link","attrs":{"href":"javascript:bad"}}),
                    enabled: true
                }
            )
            .is_err()
    );
}

#[test]
fn duplicate_opaque_subtree_keep_sibling_identity_and_reconcile_external() {
    let (mut replica, note) = fixture();
    let original = block(&replica, &note, "group");
    let copied = command(
        &mut replica,
        &note,
        Command::Duplicate {
            block: "group".into(),
        },
    )
    .unwrap();
    let duplicate = block(&replica, &note, &copied);
    assert_eq!(
        original.raw["attrs"]["future"],
        duplicate.raw["attrs"]["future"]
    );
    assert_ne!(duplicate.raw["content"][0]["attrs"]["arxId"], "b");
    assert_eq!(
        duplicate.raw["content"][1]["attrs"]["payload"],
        json!([1, null])
    );
    assert_eq!(duplicate.raw["content"][1]["new_property"], false);
    let unchanged = replica.heads();
    assert!(
        replica
            .execute_block(
                &note,
                Command::Move {
                    block: "group".into(),
                    destination: At::End {
                        parent: Some("group".into())
                    }
                }
            )
            .is_err()
    );
    assert_eq!(replica.heads(), unchanged);
    command(
        &mut replica,
        &note,
        Command::Delete {
            block: "group".into(),
        },
    );
    assert!(replica.open_note_block(&note, "b").unwrap().is_none());
    assert!(replica.undo_local_for(&note).unwrap());
    assert_eq!(block(&replica, &note, "b").text, "текст");
    let mut source: Value = serde_json::from_slice(&replica.file(&note).unwrap()).unwrap();
    source["doc"]["content"][1]["content"][0]["content"][0]["text"] = json!("новое");
    source["doc"]["content"].as_array_mut().unwrap().swap(0, 3);
    replica
        .apply_external(&note, &serde_json::to_vec(&source).unwrap())
        .unwrap();
    assert_eq!(block(&replica, &note, "b").text, "новое");
    assert_eq!(block(&replica, &note, "last").path, [0]);
    assert_eq!(
        serde_json::from_slice::<Value>(&replica.file(&note).unwrap()).unwrap(),
        source
    );
}

#[test]
fn concurrent_cyclic_moves_keep_both_subtrees_in_every_projection() {
    let (mut local, note) = fixture();
    let external = command(&mut local, &note, Command::Insert {
        destination: At::End { parent: None },
        block: json!({"type":"blockquote", "content": [{"type":"paragraph", "content":[{"type":"text", "text":"другой"}]}]}),
    }).unwrap();
    let mut peer = local.fork();
    command(
        &mut local,
        &note,
        Command::Move {
            block: "group".into(),
            destination: At::End {
                parent: Some(external.clone()),
            },
        },
    );
    command(
        &mut peer,
        &note,
        Command::Move {
            block: external.clone(),
            destination: At::End {
                parent: Some("group".into()),
            },
        },
    );
    local.merge(&mut peer).unwrap();
    peer.merge(&mut local).unwrap();
    assert_eq!(local.file(&note).unwrap(), peer.file(&note).unwrap());
    let original = block(&local, &note, "group");
    let inserted = block(&local, &note, &external);
    assert_eq!(
        [original.path.len(), inserted.path.len()]
            .iter()
            .min()
            .copied(),
        Some(1)
    );
    assert_eq!(
        [original.path.len(), inserted.path.len()]
            .iter()
            .max()
            .copied(),
        Some(2)
    );
    assert_eq!(block(&local, &note, "b").text, "текст");
    assert!(
        local
            .note_blocks(&note)
            .unwrap()
            .iter()
            .any(|block| block.text == "другой")
    );
}

#[test]
fn a_moved_embedded_workbook_keeps_its_link_on_rename() {
    let (mut replica, note) = fixture();
    let workbook = replica
        .create(
            "plan.arxs",
            include_bytes!("../../editor/fixtures/План.arxs"),
        )
        .unwrap();
    let embed = command(&mut replica, &note, Command::Insert {
        destination: At::End { parent: None },
        block: json!({"type":"spreadsheet_embed", "attrs":{"path":"plan.arxs", "range":"A1:B4"}}),
    }).unwrap();
    replica.link(&note, &workbook).unwrap();
    command(
        &mut replica,
        &note,
        Command::Move {
            block: embed.clone(),
            destination: At::End {
                parent: Some("group".into()),
            },
        },
    );
    replica.rename(&workbook, "проект.arxs").unwrap();
    assert_eq!(block(&replica, &note, &embed).path, [1, 2]);
    assert_eq!(
        block(&replica, &note, &embed).raw["attrs"]["path"],
        "проект.arxs"
    );
    assert_eq!(
        block(&replica, &note, &embed).raw["attrs"]["range"],
        "A1:B4"
    );
}

#[test]
fn concurrent_block_attributes_merge_and_undo_only_reverts_the_local_field() {
    let (mut author, note) = fixture();
    let mut peer = author.fork();
    let set = |replica: &mut Replica, field: &str, value: serde_json::Value| {
        replica
            .execute_block(
                &note,
                Command::SetAttributes {
                    block: "last".into(),
                    attrs: [(field.into(), value)].into_iter().collect(),
                },
            )
            .unwrap();
    };
    set(&mut author, "caption", json!("На мосту"));
    set(&mut peer, "width", json!(60));
    author.merge(&mut peer).unwrap();
    let attrs = block(&author, &note, "last").raw["attrs"].clone();
    assert_eq!(attrs["caption"], "На мосту");
    assert_eq!(attrs["width"], 60);
    assert!(author.undo_local_for(&note).unwrap());
    let saved = Replica::load(&author.save()).unwrap();
    let attrs = block(&saved, &note, "last").raw["attrs"].clone();
    assert!(attrs.get("caption").is_none());
    assert_eq!(attrs["width"], 60);
}

#[test]
fn simultaneous_first_edits_share_one_page_properties_node() {
    let (mut author, note) = fixture();
    let original = author.note_blocks(&note).unwrap();
    let mut peer = author.fork();
    for replica in [&mut author, &mut peer] {
        replica
            .execute_block(&note, Command::EnsureProperties)
            .unwrap();
    }
    let id = author.note_blocks(&note).unwrap()[0].id.clone();
    for (replica, key, value) in [
        (&mut author, "tags", json!(["поход"])),
        (&mut peer, "favorite", json!(true)),
    ] {
        replica
            .execute_block(
                &note,
                Command::SetAttributes {
                    block: id.clone(),
                    attrs: [(key.into(), value)].into_iter().collect(),
                },
            )
            .unwrap();
    }
    author.merge(&mut peer).unwrap();
    author
        .execute_block(&note, Command::EnsureProperties)
        .unwrap();
    let blocks = author.note_blocks(&note).unwrap();
    assert_eq!(blocks.len(), original.len() + 1);
    assert_eq!(blocks[0].raw["attrs"]["tags"], json!(["поход"]));
    assert_eq!(blocks[0].raw["attrs"]["favorite"], true);
    assert_eq!(blocks[1].id, original[0].id);
}

#[test]
fn imported_hard_break_is_editable_and_survives_rich_text_changes() {
    let source = json!({"version":1,"doc":{"type":"doc","content":[
        {"type":"paragraph","attrs":{"arxId":"p"},"content":[
            {"type":"text","text":"А"}, {"type":"hard_break"},
            {"type":"text","text":"Б","marks":[{"type":"strong"}]}]}]}});
    let mut r = Replica::new();
    let note = r
        .create("line.arx", &serde_json::to_vec(&source).unwrap())
        .unwrap();
    assert!(block(&r, &note, "p").editable_text);
    r.edit_text_block_by_id(&note, "p", "А\nБ!").unwrap();
    let raw = block(&r, &note, "p");
    assert_eq!(raw.text, "А\nБ!");
    assert_eq!(raw.raw["content"][1], json!({"type":"hard_break"}));
    assert_eq!(raw.raw["content"][2]["marks"][0]["type"], "strong");
}

#[test]
fn table_commands_keep_existing_cell_ids_and_undo_the_whole_column() {
    use arx_collaboration::TableEdit::*;
    let (mut r, note) = fixture();
    let cell = json!({"type":"table_cell","content":[{"type":"paragraph","content":[{"type":"text","text":"12"}]}]});
    let row = json!({"type":"table_row","content":[cell]});
    let table = command(
        &mut r,
        &note,
        Command::Insert {
            destination: At::End { parent: None },
            block: json!({"type":"table","content":[row,row]}),
        },
    )
    .unwrap();
    let content = |r: &Replica| block(r, &note, &table).raw["content"].clone();
    let run = |r: &mut Replica, edit| {
        command(
            r,
            &note,
            Command::Table {
                block: table.clone(),
                edit,
            },
        );
    };
    let before = content(&r);
    run(&mut r, AppendColumn);
    assert!(
        content(&r)
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["content"].as_array().unwrap().len() == 2)
    );
    assert!(r.undo_local_for(&note).unwrap());
    assert_eq!(content(&r), before);
    run(&mut r, ToggleHeader);
    assert_eq!(content(&r)[0]["content"][0]["type"], "table_header");
    assert_eq!(
        content(&r)[0]["content"][0]["attrs"],
        before[0]["content"][0]["attrs"]
    );
    run(&mut r, AppendRow);
    run(&mut r, RemoveLastRow);
    run(&mut r, ToggleHeader);
    assert_eq!(content(&r), before);
}

#[test]
fn resolving_a_conflict_keeps_the_chosen_subtrees_and_undo_restores_both_sides() {
    use arx_collaboration::ConflictChoice;
    let local = json!({"type":"paragraph","attrs":{"arxId":"local-text"},"content":[{"type":"text","text":"А"}]});
    let remote = json!({"type":"future-block","attrs":{"arxId":"remote-block","data":[1,2]}});
    let source = json!({"version":1,"doc":{"type":"doc","content":[
        {"type":"conflict","attrs":{"arxId":"c"},"content":[
            {"type":"conflict_side","attrs":{"side":"local"},"content":[local]},
            {"type":"conflict_side","attrs":{"side":"remote"},"content":[remote]}]},
        {"type":"paragraph","attrs":{"arxId":"p"}}]}});
    let mut r = Replica::new();
    let note = r
        .create("copies.arx", &serde_json::to_vec(&source).unwrap())
        .unwrap();
    let root_ids = |r: &Replica| {
        r.note_blocks(&note)
            .unwrap()
            .into_iter()
            .filter(|b| b.path.len() == 1)
            .map(|b| b.id)
            .collect::<Vec<_>>()
    };
    for (choice, expected) in [
        (ConflictChoice::Local, vec!["local-text", "p"]),
        (ConflictChoice::Remote, vec!["remote-block", "p"]),
        (
            ConflictChoice::Both,
            vec!["local-text", "remote-block", "p"],
        ),
    ] {
        command(
            &mut r,
            &note,
            Command::ResolveConflict {
                block: "c".into(),
                choice,
            },
        );
        assert_eq!(root_ids(&r), expected);
        if expected.contains(&"remote-block") {
            assert_eq!(
                block(&r, &note, "remote-block").raw["attrs"]["data"],
                json!([1, 2])
            );
        }
        assert!(r.undo_local_for(&note).unwrap());
        assert_eq!(root_ids(&r), ["c", "p"]);
        assert_eq!(
            block(&r, &note, "c").raw["content"][0]["content"][0]["content"],
            local["content"]
        );
    }
}

#[test]
fn group_operations_normalize_subtrees_and_undo_every_root_together() {
    let (mut r, note) = fixture();
    let roots = |r: &Replica| {
        r.note_blocks(&note)
            .unwrap()
            .into_iter()
            .filter(|b| b.path.len() == 1)
            .map(|b| b.id)
            .collect::<Vec<_>>()
    };
    let ids = ["last", "opaque", "group", "group"].map(str::to_owned);
    let initial = r.note_with_block_ids(&note).unwrap();
    let fragment = r.selected_block_fragment(&note, &ids).unwrap();
    assert_eq!(fragment.len(), 2);
    assert_eq!(fragment[0]["attrs"]["arxId"], "group");
    assert_eq!(
        fragment[0]["content"][1]["attrs"]["payload"],
        json!([1, null])
    );
    assert!(
        r.move_block_group(&note, &ids, At::Before("opaque".into()))
            .is_err()
    );
    assert_eq!(r.note_with_block_ids(&note).unwrap(), initial);
    r.move_block_group(&note, &ids, At::Before("a".into()))
        .unwrap();
    assert_eq!(roots(&r), ["group", "last", "a"]);
    assert!(r.undo_local_for(&note).unwrap());
    assert_eq!(r.note_with_block_ids(&note).unwrap(), initial);
    r.delete_block_group(&note, &ids).unwrap();
    assert_eq!(roots(&r), ["a"]);
    assert!(r.undo_local_for(&note).unwrap());
    assert_eq!(r.note_with_block_ids(&note).unwrap(), initial);
    let copies = r.duplicate_block_group(&note, &ids).unwrap();
    assert_eq!(&roots(&r)[3..], &copies);
    let copied = r.selected_block_fragment(&note, &copies).unwrap();
    assert_ne!(copied[0]["content"][0]["attrs"]["arxId"], "b");
    assert_eq!(copied[0]["content"][1]["new_property"], false);
    assert!(r.undo_local_for(&note).unwrap());
    assert_eq!(r.note_with_block_ids(&note).unwrap(), initial);
    assert!(r.redo_local_for(&note).unwrap());
    assert_eq!(&roots(&r)[3..], &copies);
}

#[test]
fn pasted_links_follow_copied_targets_and_external_references_survive() {
    let mut r = Replica::new();
    let note = r
        .create(
            "source.arx",
            br#"{"version":1,"documentId":"siyuan-source","doc":{"type":"doc","content":[]}}"#,
        )
        .unwrap();
    let p = r.object(&note).unwrap().path;
    let input = vec![
        json!({"type":"paragraph","attrs":{"arxId":"first"},"content":[
            {"type":"text","text":"internal","marks":[{"type":"link","attrs":{"href":format!("/src#object={note}&block=second")}}]},
            {"type":"text","text":"imported","marks":[{"type":"link","attrs":{"href":"/src#document=siyuan-source&block=second"}}]},
        {"type":"text","text":"external","marks":[{"type":"link","attrs":{"href":"/elsewhere#object=other&block=second"}}]}
        ]}),
        json!({"type":"heading","attrs":{"arxId":"second","level":2}}),
    ];
    let dest = r
        .create(
            "copy.arx",
            br#"{"version":1,"doc":{"type":"doc","content":[]}}"#,
        )
        .unwrap();
    let copied = r
        .insert_block_fragment_from(&dest, At::End { parent: None }, input, &note, &p)
        .unwrap();
    let first = block(&r, &dest, &copied[0]);
    let href = first.raw["content"][0]["marks"][0]["attrs"]["href"]
        .as_str()
        .unwrap();
    assert!(href.ends_with(&format!("block={}", copied[1])));
    assert!(href.starts_with("/copy"));
    assert!(href.contains(&format!("object={dest}&")));
    let imported = first.raw["content"][1]["marks"][0]["attrs"]["href"]
        .as_str()
        .unwrap();
    assert!(imported.contains(&format!("object={dest}&block={}", copied[1])));
    assert_eq!(
        first.raw["content"][2]["marks"][0]["attrs"]["href"],
        "/elsewhere#object=other&block=second"
    );
    let before = r.note_with_block_ids(&dest).unwrap();
    assert!(
        r.insert_block_fragment(
            &dest,
            At::End { parent: None },
            vec![json!({"type":"paragraph"}), json!({"type":"properties"})]
        )
        .is_err()
    );
    assert_eq!(r.note_with_block_ids(&dest).unwrap(), before);
    assert!(r.undo_local_for(&dest).unwrap());
    assert!(r.note_blocks(&dest).unwrap().is_empty());
}

#[test]
fn transferring_two_notes_is_one_target_owned_edit_with_redirects_and_stable_descendants() {
    let (mut r, source) = fixture();
    let dest=r.create("target.arx",br#"{"version":1,"doc":{"type":"doc","content":[{"type":"paragraph","attrs":{"arxId":"intro"}}]}}"#).unwrap();
    let baseline = [
        r.note_with_block_ids(&source).unwrap(),
        r.note_with_block_ids(&dest).unwrap(),
    ];
    let ids = ["group".to_owned(), "last".to_owned()];
    let before = r.heads();
    assert_eq!(
        r.transfer_block_group(&source, &dest, &ids, At::After("intro".into()))
            .unwrap(),
        ids
    );
    assert_eq!(r.heads().len(), 1);
    assert_ne!(before, r.heads());
    assert_eq!(
        r.resolve_block_owner(&source, "opaque").unwrap(),
        Some(dest.clone())
    );
    assert_eq!(r.resolve_block_owner(&source, "unknown").unwrap(), None);
    assert!(r.open_note_block(&source, "group").unwrap().is_none());
    assert_eq!(
        block(&r, &dest, "opaque").raw["attrs"]["payload"],
        json!([1, null])
    );
    let saved = r.save();
    let reloaded = Replica::load(&saved).unwrap();
    assert_eq!(
        reloaded.resolve_block_owner(&source, "b").unwrap(),
        Some(dest.clone())
    );
    assert!(r.undo_local_for(&dest).unwrap());
    assert_eq!(
        r.resolve_block_owner(&source, "opaque").unwrap(),
        Some(source.clone())
    );
    assert_eq!(
        [
            r.note_with_block_ids(&source).unwrap(),
            r.note_with_block_ids(&dest).unwrap()
        ],
        baseline
    );
    assert!(r.redo_local_for(&dest).unwrap());
    assert_eq!(
        r.resolve_block_owner(&source, "opaque").unwrap(),
        Some(dest.clone())
    );
    r.transfer_block_group(&dest, &source, &ids, At::After("a".into()))
        .unwrap();
    assert_eq!(r.note_with_block_ids(&source).unwrap(), baseline[0]);
    assert!(r.undo_local_for(&source).unwrap());
    assert_eq!(
        r.resolve_block_owner(&source, "group").unwrap(),
        Some(dest.clone())
    );
    let collision=r.create("collision.arx",br#"{"version":1,"doc":{"type":"doc","content":[{"type":"paragraph","attrs":{"arxId":"opaque"}}]}}"#).unwrap();
    let heads = r.heads();
    assert!(
        r.transfer_block_group(&dest, &collision, &ids, At::End { parent: None })
            .is_err()
    );
    assert_eq!(r.heads(), heads);
}

#[test]
fn transfer_undo_preserves_a_peers_edit_and_returning_preserves_the_updated_text() {
    let (mut r, source) = fixture();
    let dest = r
        .create(
            "elsewhere.arx",
            br#"{"version":1,"doc":{"type":"doc","content":[]}}"#,
        )
        .unwrap();
    let ids = ["group".to_owned()];
    r.transfer_block_group(&source, &dest, &ids, At::End { parent: None })
        .unwrap();
    let mut peer = r.fork();
    peer.edit_paragraph_by_id(&dest, "b", "изменил коллега")
        .unwrap();
    r.merge(&mut peer).unwrap();
    let heads = r.heads();
    assert!(r.undo_local_for(&dest).is_err());
    assert_eq!(r.heads(), heads);
    assert_eq!(block(&r, &dest, "b").text, "изменил коллега");
    r.transfer_block_group(&dest, &source, &ids, At::After("a".into()))
        .unwrap();
    assert_eq!(block(&r, &source, "b").text, "изменил коллега");
    r.undo_local_for(&source).unwrap();
    assert_eq!(block(&r, &dest, "b").text, "изменил коллега");
    r.redo_local_for(&source).unwrap();
    assert_eq!(block(&r, &source, "b").text, "изменил коллега");
}

#[test]
fn pasting_and_moving_workbooks_bind_the_target_note_and_follow_renames() {
    let (mut r, target) = fixture();
    let book = r
        .create(
            "plan.arxs",
            include_bytes!("../../editor/fixtures/План.arxs"),
        )
        .unwrap();
    let src=r.create("trip.arx",br#"{"version":1,"plugins":{"arxhub.sheets.embed":1},"doc":{"type":"doc","content":[{"type":"spreadsheet_embed","attrs":{"arxId":"embed","path":"plan.arxs","sheet":"Plan","range":"A1:B4"}}]}}"#).unwrap();
    r.link(&src, &book).unwrap();
    let ids = ["embed".to_owned()];
    let fragment = r.selected_block_fragment(&src, &ids).unwrap();
    let copy = r
        .insert_block_fragment_from(&target, At::After("a".into()), fragment, &src, "trip.arx")
        .unwrap();
    assert_eq!(
        r.links(&target).unwrap().as_slice(),
        std::slice::from_ref(&book)
    );
    assert_eq!(
        r.note_contents(&target).unwrap().plugins["arxhub.sheets.embed"],
        1
    );
    r.rename(&book, "route.arxs").unwrap();
    assert_eq!(
        block(&r, &target, &copy[0]).raw["attrs"]["path"],
        "route.arxs"
    );
    r.undo_local_for(&target).unwrap();
    assert!(r.links(&target).unwrap().is_empty());
    assert!(r.note_contents(&target).unwrap().plugins["arxhub.sheets.embed"].is_null());
    r.transfer_block_group(&src, &target, &ids, At::After("a".into()))
        .unwrap();
    assert_eq!(
        r.links(&target).unwrap().as_slice(),
        std::slice::from_ref(&book)
    );
    assert_eq!(
        block(&r, &target, "embed").raw["attrs"]["path"],
        "route.arxs"
    );
    r.rename(&book, "journal.arxs").unwrap();
    r.undo_local_for(&target).unwrap();
    assert!(r.links(&target).unwrap().is_empty());
    assert_eq!(
        block(&r, &src, "embed").raw["attrs"]["path"],
        "journal.arxs"
    );
}

#[test]
fn cell_clipboard_preserves_rich_children_rewrites_copied_links_and_undoes_the_rectangle() {
    fn cell(id: &str, p: &str, text: &str, marks: Value) -> Value {
        json!({"type":"table_header","attrs":{"arxId":id,"align":"right"},"content":[
            {"type":"paragraph","attrs":{"arxId":p},"content":[{"type":"text","text":text,"marks":marks}]}]})
    }
    let raw = json!({"version":1,"doc":{"type":"doc","content":[{"type":"table","attrs":{"arxId":"t"},"content":[
        {"type":"table_row","content":[cell("a","ap","Источник",json!([{"type":"strong"}])),cell("b","bp","Ссылка",json!([{"type":"link","attrs":{"href":"#block=ap"}}]))]},
        {"type":"table_row","content":[cell("c","cp","Первая",json!([])),cell("d","dp","Вторая",json!([]))]}
    ]}]}});
    let mut r = Replica::new();
    let note = r
        .create("table.arx", &serde_json::to_vec(&raw).unwrap())
        .unwrap();
    let copied = r.table_cell_fragment(&note, "t", "b", "a").unwrap();
    let old_dest = r.table_cell_fragment(&note, "t", "c", "d").unwrap();
    let empty = vec![vec![
        json!({"type":"table_cell","content":[{"type":"paragraph"}]}),
    ]];
    r.paste_table_cells(&note, ("t", "a", "b"), &empty, ("", ""))
        .unwrap();
    assert_eq!(block(&r, &note, "ap").text, "");
    assert_eq!(block(&r, &note, "bp").text, "");
    r.paste_table_cells(&note, ("t", "c", "c"), &copied, (&note, "table.arx"))
        .unwrap();
    let pasted = r.table_cell_fragment(&note, "t", "d", "c").unwrap();
    assert_eq!(pasted[0][0]["attrs"]["arxId"], "c");
    assert_eq!(pasted[0][0]["attrs"]["align"], "right");
    let new = pasted[0][0]["content"][0]["attrs"]["arxId"]
        .as_str()
        .unwrap();
    assert_ne!(new, "ap");
    assert_eq!(
        pasted[0][0]["content"][0]["content"][0]["marks"][0]["type"],
        "strong"
    );
    assert_eq!(
        pasted[0][1]["content"][0]["content"][0]["marks"][0]["attrs"]["href"],
        format!("#object={note}&block={new}")
    );
    assert!(r.undo_local_for(&note).unwrap());
    assert_eq!(
        r.table_cell_fragment(&note, "t", "c", "d").unwrap(),
        old_dest
    );
    assert!(r.undo_local_for(&note).unwrap());
    assert_eq!(r.table_cell_fragment(&note, "t", "a", "b").unwrap(), copied);
    assert!(r.redo_local_for(&note).unwrap());
    assert!(r.redo_local_for(&note).unwrap());
    assert_eq!(r.table_cell_fragment(&note, "t", "c", "d").unwrap(), pasted);
    let unchanged = r.file(&note).unwrap();
    assert!(
        r.paste_table_cells(&note, ("t", "d", "d"), &copied, (&note, "table.arx"))
            .is_err()
    );
    assert_eq!(r.file(&note).unwrap(), unchanged);
    let mut incompatible = copied.clone();
    incompatible[0][1] = json!({"type":"table_cell","content":"bad"});
    assert!(
        r.paste_table_cells(&note, ("t", "a", "b"), &incompatible, (&note, "table.arx"))
            .is_err()
    );
    assert_eq!(r.file(&note).unwrap(), unchanged);
}
