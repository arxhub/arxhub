use arx_collaboration::{BlockCommand, BlockSelection, Replica, Result, StructuralAction};
use serde_json::{Value, json};

fn para(text: &str) -> Value {
    json!({"type":"paragraph","content":[{"type":"text","text":text}]})
}

fn fixture(content: Vec<Value>) -> Result<(Replica, String)> {
    let mut replica = Replica::new();
    let doc = json!({"version":1,"doc":{"type":"doc","content":content}});
    let note = replica.create("Test.arx", &serde_json::to_vec(&doc)?)?;
    Ok((replica, note))
}

fn at(replica: &Replica, note: &str, path: &[usize]) -> arx_collaboration::NoteBlock {
    replica
        .note_blocks(note)
        .unwrap()
        .into_iter()
        .find(|block| block.path == path)
        .unwrap()
}

fn run(
    replica: &mut Replica,
    note: &str,
    block: &str,
    start: usize,
    end: usize,
    action: StructuralAction,
) -> Result<Option<BlockSelection>> {
    Ok(replica
        .execute_block(
            note,
            BlockCommand::Context {
                selection: BlockSelection::Text {
                    block: block.to_owned(),
                    start,
                    end,
                },
                action,
            },
        )?
        .selection)
}

fn selected(result: Option<BlockSelection>) -> String {
    match result.unwrap() {
        BlockSelection::Text { block, .. } => block,
        _ => panic!("expected text selection"),
    }
}

#[test]
fn heading_ends_in_plain_paragraph_and_code_indent_unindents_with_one_undo() -> Result<()> {
    let (mut r, n) = fixture(vec![
        json!({"type":"heading","attrs":{"level":2},"content":[{"type":"text","text":"Привет"}]}),
        json!({"type":"code_block","attrs":{"language":"rs"},"content":[{"type":"text","text":"a\r\n\tb"}]}),
    ])?;
    let heading = at(&r, &n, &[0]);
    let right = selected(run(&mut r, &n, &heading.id, 6, 6, StructuralAction::Enter)?);
    assert_eq!(at(&r, &n, &[0]).id, heading.id);
    assert_eq!(at(&r, &n, &[1]).id, right);
    assert_eq!(at(&r, &n, &[1]).kind, "paragraph");
    run(&mut r, &n, &right, 0, 0, StructuralAction::Indent)?;
    assert_eq!(at(&r, &n, &[1]).text, "\t");
    let code = at(&r, &n, &[2]);
    assert!(run(&mut r, &n, &code.id, 1, 1, StructuralAction::Enter)?.is_none());
    run(&mut r, &n, &code.id, 0, 5, StructuralAction::Indent)?;
    assert_eq!(at(&r, &n, &[2]).text, "\ta\r\n\t\tb");
    assert!(r.undo_local_for(&n)?);
    assert_eq!(at(&r, &n, &[2]).text, "a\r\n\tb");
    run(&mut r, &n, &code.id, 3, 3, StructuralAction::Outdent)?;
    assert_eq!(at(&r, &n, &[2]).text, "a\r\nb");
    let right = selected(run(&mut r, &n, &code.id, 0, 0, StructuralAction::After)?);
    assert_eq!(at(&r, &n, &[3]).id, right);
    assert_eq!(at(&r, &n, &[2]).raw["attrs"]["language"], "rs");
    Ok(())
}

#[test]
fn task_split_transfers_marks_and_nested_descendants_then_sinks_and_lifts_ids() -> Result<()> {
    let (mut r, n) = fixture(vec![json!({"type":"task_list","content":[
        {"type":"task_item","attrs":{"checked":true},"content":[
            {"type":"paragraph","content":[{"type":"text","text":"abc","marks":[{"type":"strong"}]}]},
            {"type":"task_list","content":[{"type":"task_item","attrs":{"checked":false},"content":[para("inside")]}]}
        ]},
        {"type":"task_item","attrs":{"checked":false},"content":[para("third")]}
    ]})])?;
    let source = at(&r, &n, &[0, 0, 0]);
    let sub = at(&r, &n, &[0, 0, 1, 0, 0]);
    let result = selected(run(&mut r, &n, &source.id, 1, 1, StructuralAction::Enter)?);
    assert_eq!(at(&r, &n, &[0, 0, 0]).text, "a");
    let right = at(&r, &n, &[0, 1, 0]);
    assert_eq!(
        (right.id.as_str(), right.text.as_str()),
        (result.as_str(), "bc")
    );
    assert_eq!(right.raw["content"][0]["marks"][0]["type"], "strong");
    assert_eq!(at(&r, &n, &[0, 1]).raw["attrs"]["checked"], false);
    assert_eq!(at(&r, &n, &[0, 1, 1, 0, 0]).id, sub.id);

    run(&mut r, &n, &right.id, 0, 0, StructuralAction::Indent)?;
    assert_eq!(at(&r, &n, &[0, 0, 1, 0, 0]).id, right.id);
    assert_eq!(at(&r, &n, &[0, 0, 1, 0, 1, 0, 0]).id, sub.id);
    run(&mut r, &n, &right.id, 0, 0, StructuralAction::Outdent)?;
    assert_eq!(at(&r, &n, &[0, 1, 0]).id, right.id);
    assert_eq!(at(&r, &n, &[0, 1, 1, 0, 0]).id, sub.id);
    run(&mut r, &n, &right.id, 0, 0, StructuralAction::ToggleTask)?;
    assert_eq!(at(&r, &n, &[0, 1]).raw["attrs"]["checked"], true);
    Ok(())
}

#[test]
fn empty_middle_ordered_item_exits_between_lists_without_renumbering_suffix() -> Result<()> {
    let (mut r, n) = fixture(vec![
        json!({"type":"ordered_list","attrs":{"order":7},"content":[
            {"type":"list_item","content":[para("a")]},
            {"type":"list_item","content":[{"type":"paragraph"}]},
            {"type":"list_item","content":[para("c")]}
        ]}),
        para("following"),
    ])?;
    let empty = at(&r, &n, &[0, 1, 0]).id;
    let suffix = at(&r, &n, &[0, 2, 0]).id;
    assert_eq!(
        selected(run(&mut r, &n, &empty, 0, 0, StructuralAction::Enter)?),
        empty
    );
    assert_eq!(at(&r, &n, &[1]).id, empty);
    assert_eq!(at(&r, &n, &[2]).raw["attrs"]["order"], 9);
    assert_eq!(at(&r, &n, &[2, 0, 0]).id, suffix);
    assert_eq!(at(&r, &n, &[3]).text, "following");
    assert!(r.undo_local_for(&n)?);
    assert_eq!(at(&r, &n, &[0, 1, 0]).id, empty);
    Ok(())
}

#[test]
fn table_tab_selects_text_stays_at_start_and_appends_one_undoable_row() -> Result<()> {
    let table = json!({"type":"table","content":[{"type":"table_row","content":[
        {"type":"table_header","content":[para("A")]},
        {"type":"table_header","content":[para("B")]}
    ]}]});
    let (mut r, n) = fixture(vec![table, para("end")])?;
    let a = at(&r, &n, &[0, 0, 0, 0]).id;
    let b = at(&r, &n, &[0, 0, 1, 0]).id;
    let a_second = selected(run(&mut r, &n, &a, 1, 1, StructuralAction::Enter)?);
    assert_eq!(at(&r, &n, &[0, 0, 0, 0]).id, a);
    assert_eq!(at(&r, &n, &[0, 0, 0, 1]).id, a_second);
    assert_eq!(
        selected(run(&mut r, &n, &a_second, 0, 0, StructuralAction::Indent)?),
        b
    );
    assert_eq!(
        selected(run(&mut r, &n, &a, 0, 0, StructuralAction::Indent)?),
        b
    );
    assert_eq!(
        run(&mut r, &n, &b, 0, 0, StructuralAction::Outdent)?,
        Some(BlockSelection::Range(arx_collaboration::BlockTextRange {
            first: a.clone(),
            start: 0,
            last: a_second.clone(),
            end: 0
        }))
    );
    let before = r.heads();
    let bytes = r.file(&n)?;
    assert_eq!(
        run(&mut r, &n, &a, 0, 0, StructuralAction::Indent)?,
        Some(BlockSelection::Text {
            block: b.clone(),
            start: 0,
            end: 1
        })
    );
    assert_eq!(
        selected(run(&mut r, &n, &a, 0, 0, StructuralAction::Outdent)?),
        a
    );
    assert_eq!(r.heads(), before);
    assert_eq!(r.file(&n)?, bytes);
    let after = at(&r, &n, &[1]).id;
    assert_eq!(
        selected(run(&mut r, &n, &b, 0, 0, StructuralAction::After)?),
        after
    );
    assert_eq!(r.heads(), before);
    assert_eq!(at(&r, &n, &[1]).text, "end");
    let added = selected(run(&mut r, &n, &b, 0, 0, StructuralAction::Indent)?);
    assert_eq!(added, at(&r, &n, &[0, 1, 0, 0]).id);
    assert!(r.undo_local_for(&n)?);
    assert_eq!(r.file(&n)?, bytes);
    assert!(r.undo_local_for(&n)?);
    assert!(r.open_note_block(&n, &a_second)?.is_none());
    assert!(!r.undo_local_for(&n)?);
    Ok(())
}

#[test]
fn cell_range_preserves_content_ids_and_undo_across_merges_and_moves() -> Result<()> {
    use arx_collaboration::{CellEdit, NoteTableLayout};
    let grid = ["A", "B", "C", "D"].map(|v| json!({"type":"table_cell","content":[para(v)]}));
    let (mut r, n) = fixture(vec![
        json!({"type":"table","content":[{"type":"table_row","content":[grid[0],grid[1]]},{"type":"table_row","content":[grid[2],grid[3]]}]}),
    ])?;
    let table = at(&r, &n, &[0]).id;
    let a = at(&r, &n, &[0, 0, 0]).id;
    let d = at(&r, &n, &[0, 1, 1]).id;
    let nested = at(&r, &n, &[0, 1, 1, 0]).id;
    let before = r.note_with_block_ids(&n)?;
    r.edit_table_cells(&n, &table, &a, &d, CellEdit::Merge)?;
    let merged = at(&r, &n, &[0, 0, 0]).raw;
    assert_eq!(merged["attrs"]["rowspan"], 2);
    assert_eq!(merged["attrs"]["colspan"], 2);
    assert_eq!(at(&r, &n, &[0, 0, 0, 3]).id, nested);
    let reopened = serde_json::from_slice::<Value>(&r.file(&n)?)?;
    assert_eq!(
        NoteTableLayout::from_rows(reopened["doc"]["content"][0]["content"].as_array().unwrap())?
            .width,
        2
    );
    r.edit_table_cells(&n, &table, &a, &a, CellEdit::Split)?;
    assert_eq!(at(&r, &n, &[0, 0, 0, 3]).id, nested);
    assert_ne!(at(&r, &n, &[0, 1, 1]).id, d);
    assert!(r.undo_local_for(&n)? && r.undo_local_for(&n)?);
    assert_eq!(r.note_with_block_ids(&n)?, before);
    for action in [
        CellEdit::RowUp,
        CellEdit::ColumnLeft,
        CellEdit::RowBefore,
        CellEdit::ColumnBefore,
        CellEdit::RowAfter,
        CellEdit::ColumnAfter,
        CellEdit::DeleteColumn,
        CellEdit::DeleteRow,
    ] {
        r.edit_table_cells(&n, &table, &d, &d, action)?;
        assert!(r.undo_local_for(&n)?);
        assert_eq!(r.note_with_block_ids(&n)?, before, "{action:?}");
    }
    let mut peer = r.fork();
    r.edit_table_cells(&n, &table, &a, &d, CellEdit::Merge)?;
    peer.edit_text_block_by_id(&n, &nested, "D от соавтора")?;
    r.merge(&mut peer)?;
    assert_eq!(at(&r, &n, &[0, 0, 0, 3]).text, "D от соавтора");
    assert!(r.undo_local_for(&n)?);
    let restored = at(&r, &n, &[0, 1, 1, 0]);
    assert_eq!(restored.id, nested);
    assert_eq!(restored.text, "D от соавтора");
    Ok(())
}

#[test]
fn adjacent_items_indent_and_lift_together() -> Result<()> {
    let items = ["a", "b", "c", "d"].map(|s| json!({"type":"list_item","content":[para(s)]}));
    let list = json!({"type":"bullet_list","content":items});
    let (mut r, n) = fixture(vec![list])?;
    let ids = vec![at(&r, &n, &[0, 1, 0]).id, at(&r, &n, &[0, 2, 0]).id];
    let original = r.note_with_block_ids(&n)?;
    assert_eq!(r.indent_list_items(&n, &ids, false)?, ids);
    assert_eq!(at(&r, &n, &[0, 0, 1, 0, 0]).id, ids[0]);
    assert_eq!(at(&r, &n, &[0, 0, 1, 1, 0]).id, ids[1]);
    r.indent_list_items(&n, &ids, true)?;
    assert_eq!(r.note_with_block_ids(&n)?, original);
    assert!(r.undo_local_for(&n)?);
    assert_eq!(at(&r, &n, &[0, 0, 1, 1, 0]).id, ids[1]);
    Ok(())
}
