use super::{
    Branch, Cow, GLR_WORK_PER_BYTE, Glr, GlrMode, Parser, Position, TokenCache, TreeBuilder,
};

const MAX_SOURCE_BYTES: usize = 8 * 1024;
const MAX_OUTPUT_RECORDS: usize = 16 * 1024;
const MAX_FRAMES: usize = 64;

/// One private prefix of an editor parse. No published tree owns this state.
/// The input buffer contains only the bytes observed by this checkpoint.
pub(super) struct CompletedPrefix {
    cutoff: usize,
    parser: &'static Parser,
    cursor: Position,
    branch: Branch,
    tokens: TokenCache<'static>,
    tree: TreeBuilder,
    spent: usize,
}

impl CompletedPrefix {
    pub(super) fn capture(parse: &Glr<'static, 'static>, cutoff: usize) -> Option<Self> {
        let reads = parse.tokens.reads.as_ref()?.get();
        let branch = parse.pending.front()?;
        let frontier = parse.cursor;
        if reads.eof
            || reads.end > MAX_SOURCE_BYTES
            || reads.end < frontier.byte
            || !frontier.at_boundary
            || branch.stack.pos != frontier.byte
            || branch.delete_tail
            || branch.stack.frames.len() > MAX_FRAMES
            || branch.stack.trial_frames.is_some()
            || cutoff >= frontier.byte
            || parse.pending.len() != 1
            || !parse.advanced.is_empty()
            || parse.split
            || parse.failure.is_some()
            || parse.recovery_distance != 0
            || parse.mode != GlrMode::Recovering
        {
            return None;
        }
        let source = parse.tokens.source();
        let prefix = source.get(..reads.end)?;
        let tree = parse.tree.copy_within_budget(MAX_OUTPUT_RECORDS)?;
        let budget = parse.parser.work_budget(source, GLR_WORK_PER_BYTE);
        Some(Self {
            cutoff,
            parser: parse.parser,
            cursor: frontier,
            branch: branch.clone(),
            tokens: parse.tokens.copy_for_input(prefix.to_owned()),
            tree,
            spent: budget.remaining() - parse.work.remaining(),
        })
    }

    pub(super) fn cutoff(&self) -> usize {
        self.cutoff
    }

    pub(super) fn resume(
        &self,
        source: String,
        unchanged_through: usize,
    ) -> Option<Glr<'static, 'static>> {
        let prefix = self.tokens.source();
        if unchanged_through < prefix.len() || !source.starts_with(prefix) {
            return None;
        }
        let mut parse = Glr::new(self.parser, Cow::Borrowed(""), GlrMode::Recovering);
        parse.work = self.parser.work_budget(&source, GLR_WORK_PER_BYTE);
        parse.work.spend(self.cursor.byte, self.spent).ok()?;
        parse.tokens = self.tokens.copy_for_input(source);
        parse.tokens.prepare_input();
        parse.cursor = self.cursor;
        parse.pending = [self.branch.clone()].into();
        parse.tree = self.tree.clone();
        Some(parse)
    }
}
