use arx_collaboration::{BlockCommand, BlockResult, BlockSelection, Replica, StructuralAction};

pub(super) fn run(
    replica: &mut Replica,
    note: &str,
    block: &str,
    action: &str,
    start: usize,
    end: usize,
) -> crate::Result<Option<BlockResult>> {
    let action = match action {
        "enter" => StructuralAction::Enter,
        "indent" => StructuralAction::Indent,
        "outdent" => StructuralAction::Outdent,
        "after" => StructuralAction::After,
        _ => return Ok(None),
    };
    let result = replica.execute_block(
        note,
        BlockCommand::Context {
            selection: BlockSelection::Text {
                block: block.to_owned(),
                start,
                end,
            },
            action,
        },
    )?;
    Ok(result.selection.is_some().then_some(result))
}
