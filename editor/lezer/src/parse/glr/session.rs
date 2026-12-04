use std::cell::Cell;

use crate::{Tokenizer, tokenize::ReadExtent};

use super::{
    Cow, GLR_WORK_PER_BYTE, Glr, GlrMode, ParseError, Parser, Recovery, SyntaxTree, TokenCache,
};

use super::completed_prefix::CompletedPrefix;

pub struct RecoveringSession {
    live: Option<Glr<'static, 'static>>,
    prefix: Option<Box<CompletedPrefix>>,
    keep_prefix: bool,
}

pub struct Advance {
    pub rounds: usize,
    pub output_work: usize,
    pub output: Option<(SyntaxTree, bool)>,
}

impl RecoveringSession {
    pub fn new_wast(parser: &'static Parser, source: String) -> Self {
        Self::with_read_tracking(parser, source, GlrMode::WastRecovering)
    }

    #[doc(hidden)]
    pub fn new_wast_strict(parser: &'static Parser, source: String) -> Self {
        Self::with_read_tracking(parser, source, GlrMode::EditorStrict)
    }

    pub fn new_json(parser: &'static Parser, source: String) -> Self {
        Self::with_read_tracking(parser, source, GlrMode::JsonRecovering)
    }

    pub fn new_lezer(parser: &'static Parser, source: String) -> Self {
        Self::new(parser, source, GlrMode::Recovering)
    }

    #[doc(hidden)]
    pub fn new_tracked_lezer(parser: &'static Parser, source: String, strict: bool) -> Self {
        let mode = if strict {
            GlrMode::EditorStrict
        } else {
            GlrMode::Recovering
        };
        Self::with_read_tracking(parser, source, mode)
    }

    #[doc(hidden)]
    pub fn enable_completed_prefix(&mut self) {
        self.keep_prefix = self
            .live
            .as_ref()
            .is_some_and(|parse| parse.mode == GlrMode::Recovering);
    }

    pub fn new_strict_lezer(parser: &'static Parser, source: String) -> Self {
        Self::new_strict(parser, source)
    }

    #[doc(hidden)]
    pub fn new_strict(parser: &'static Parser, source: String) -> Self {
        Self::new(parser, source, GlrMode::EditorStrict)
    }

    #[doc(hidden)]
    pub fn new_json_strict(parser: &'static Parser, source: String) -> Self {
        Self::with_read_tracking(parser, source, GlrMode::EditorStrict)
    }

    fn with_read_tracking(parser: &'static Parser, source: String, mode: GlrMode) -> Self {
        Self::new(parser, source, mode).track_reads()
    }

    fn track_reads(mut self) -> Self {
        let parse = self.live.as_mut().expect("track reads at startup");
        let parser = parse.parser;
        if parser
            .specializers
            .iter()
            .all(crate::Specializer::is_context_free)
            && parser
                .context_tracker
                .as_ref()
                .is_none_or(|tracker| tracker.deterministic)
            && parser.tokenizers.iter().all(
                |tokenizer| !matches!(tokenizer, Tokenizer::External(hook) if !hook.deterministic),
            )
        {
            parse.tokens.reads = Some(Cell::new(ReadExtent::default()));
        }
        self
    }

    /// Replace only the unread tail of a tracked live parse. The caller
    /// supplies the original and new unchanged prefix boundary. No scanner
    /// may have observed the old EOF. Always compare source bytes.
    #[doc(hidden)]
    pub fn rebind_unread_tail(&mut self, source: String, prefix: usize) -> bool {
        let Some(parse) = self.live.as_mut() else {
            self.live = self
                .prefix
                .as_ref()
                .and_then(|seed| seed.resume(source, prefix));
            return self.live.is_some();
        };
        let Some(observed) = parse.tokens.reads.as_ref().map(Cell::get) else {
            return false;
        };
        let old_input = parse.tokens.source();
        if observed.eof
            || observed.end > prefix
            || prefix >= source.len()
            || prefix >= old_input.len()
            || !parse.cursor.at_boundary
            || parse.cursor.byte > prefix
            || parse.pending.iter().any(|branch| branch.stack.pos > prefix)
            || !source.is_char_boundary(prefix)
            || !old_input.is_char_boundary(prefix)
            || source[..prefix] != old_input[..prefix]
        {
            return false;
        }
        let spent = parse
            .parser
            .work_budget(old_input, GLR_WORK_PER_BYTE)
            .remaining()
            - parse.work.remaining();
        let budget = parse.parser.work_budget(&source, GLR_WORK_PER_BYTE);
        if budget.spend(parse.cursor.byte, spent).is_err() {
            return false;
        }
        parse.tokens.rebind_input(Cow::Owned(source));
        parse.work = budget;
        true
    }

    fn new(parser: &'static Parser, source: String, mode: GlrMode) -> Self {
        // Stage a fork without repeating any observable effects.
        assert!(parser.context_tracker.is_none());
        Self::with_mode(parser, source, mode)
    }

    #[doc(hidden)]
    pub fn closed() -> Self {
        Self {
            live: None,
            prefix: None,
            keep_prefix: false,
        }
    }

    #[doc(hidden)]
    pub fn completed_prefix(&self) -> Option<usize> {
        if self.live.is_some() {
            return None;
        }
        self.prefix.as_deref().map(CompletedPrefix::cutoff)
    }

    #[doc(hidden)]
    pub fn new_contextual(
        parser: &'static Parser,
        source: String,
        strict: bool,
        track_reads: bool,
    ) -> Self {
        // A deterministic reduction hook can run on a staged fork without
        // changing the live context or producing other observable effects.
        assert!(
            parser
                .context_tracker
                .as_ref()
                .is_some_and(|tracker| tracker.deterministic)
        );
        assert!(parser.tokenizers.iter().all(|tokenizer| {
            !matches!(tokenizer, crate::Tokenizer::External(hook) if !hook.deterministic)
        }));
        let mode = if strict {
            GlrMode::EditorStrict
        } else {
            GlrMode::Recovering
        };
        let session = Self::with_mode(parser, source, mode);
        if track_reads {
            session.track_reads()
        } else {
            session
        }
    }

    fn with_mode(parser: &'static Parser, source: String, mode: GlrMode) -> Self {
        assert!(
            parser
                .specializers
                .iter()
                .all(|hook| hook.is_context_free())
        );
        let parse = Glr::new(parser, Cow::Owned(source), mode);
        parse.tokens.prepare_input();
        Self {
            live: Some(parse),
            ..Self::closed()
        }
    }

    pub fn cutoff_after(&self, start: usize, units: usize) -> Option<usize> {
        self.live.as_ref()?.tokens.cutoff_after(start, units)
    }

    pub fn position(&self) -> Option<usize> {
        Some(self.live.as_ref()?.cursor.byte)
    }

    pub fn advance(&mut self, stop_at: usize, rounds: usize) -> Result<Advance, ParseError> {
        let Some(parse) = &mut self.live else {
            return Ok(Advance::pending(0));
        };
        for used in 0..=rounds {
            // Equality includes the token at the cutoff, unless it is real EOF.
            // The pinned cutoff can stop at the first UTF-16 deletion step
            // of an astral scalar. Its output range already spans that scalar.
            if parse.cursor.byte > stop_at
                && (parse.cursor.at_boundary || parse.mode != GlrMode::WastRecovering)
            {
                let (tree, output_work) = parse.stage()?;
                if self.keep_prefix && self.prefix.is_none() {
                    self.prefix = CompletedPrefix::capture(parse, stop_at).map(Box::new);
                }
                return Ok(Advance {
                    rounds: used,
                    output_work,
                    output: Some((tree, false)),
                });
            }
            if used == rounds {
                break;
            }
            match parse.round() {
                Ok(None) => {}
                Ok(Some(roots)) => {
                    let parse = self.live.take().expect("live frontier");
                    let (tree, output_work) =
                        parse.finish(roots).inspect_err(|_| self.prefix = None)?;
                    return Ok(Advance {
                        rounds: used + 1,
                        output_work,
                        output: Some((tree, true)),
                    });
                }
                Err(error) => {
                    self.live = None;
                    self.prefix = None;
                    return Err(error);
                }
            }
        }
        Ok(Advance::pending(rounds))
    }

    #[doc(hidden)]
    pub fn frontier(&self) -> Option<(usize, bool, usize)> {
        self.live.as_ref().map(|parse| {
            (
                parse.cursor.byte,
                parse.cursor.at_boundary,
                parse.work.remaining(),
            )
        })
    }
}

impl Advance {
    fn pending(rounds: usize) -> Self {
        Self {
            rounds,
            output_work: 0,
            output: None,
        }
    }
}

impl Glr<'_, '_> {
    fn stage(&mut self) -> Result<(SyntaxTree, usize), ParseError> {
        let strict = self.mode == GlrMode::EditorStrict;
        // After all stacks pass the cutoff, the pinned strict parser discards
        // stopped stacks while any stack is still ahead. No tokens are read.
        let end = if strict {
            self.pending
                .iter()
                .map(|branch| branch.position(branch.stack.pos))
                .max()
                .expect("live frontier")
        } else {
            self.cursor
        };
        let at = end.byte;
        let work = self.work.clone();
        let before = work.remaining();
        work.spend(at, self.pending.len())?;
        let mut tokens = TokenCache::new(self.tokens.source(), self.parser, !strict);
        let tree = self
            .tree
            .with_staged_output(self.parser, at, &work, |tree| {
                let mut recovery = Recovery {
                    parser: self.parser,
                    work: &work,
                    tree,
                    tokens: &mut tokens,
                    // Closing a staged copy must not affect the live parse.
                    large_reductions: None,
                };
                let at_end = |branch: &super::Branch| branch.position(branch.stack.pos) == end;
                let mut branches = self.pending.iter().filter(|branch| at_end(branch));
                let branch = if self.mode != GlrMode::WastRecovering {
                    let mut close = |branch: &mut super::Branch| {
                        if strict {
                            recovery.force_close_at_cutoff(branch)
                        } else {
                            recovery.close_at_cutoff(branch)
                        }
                    };
                    let mut best = branches.next().expect("branch at stage end").fork(&work)?;
                    let mut accepting = close(&mut best)?;
                    // When every stack stops here, prefer the best accepting stack
                    // after forced reductions. Otherwise the pin finishes the first
                    // stopped recovery stack without comparing scores.
                    if strict || self.pending.iter().all(at_end) {
                        for branch in branches {
                            let mut candidate = branch.fork(&work)?;
                            if close(&mut candidate)?
                                && (!accepting || candidate.score > best.score)
                            {
                                best = candidate;
                                accepting = true;
                            }
                        }
                    }
                    if strict && !accepting {
                        return Err(best.stack.unexpected_token(None));
                    }
                    best
                } else {
                    // Preserve WAST's highest-score selection, first on a tie.
                    let mut best = branches
                        .rev()
                        .max_by_key(|branch| branch.score)
                        .expect("branch at cursor")
                        .fork(&work)?;
                    recovery.close_at_cutoff(&mut best)?;
                    best
                };
                Ok(branch.stack.roots)
            })?;
        Ok((tree, before - work.remaining()))
    }
}
