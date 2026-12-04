//! Caller-driven WAST viewport parsing.

use std::{ops::Range, sync::Arc};

use crate::__bundled::codemirror_languages::{
    Assoc, Text,
    language::{
        HighlightSpan, LanguageData,
        lezer::ParseError,
        wast::{WastParseJob, WastParseOutput, WastPublication, WastStateExt},
    },
    language_data::WastConfig,
    view::{EditorView, ParseViewportError, ViewportConfig, ViewportJob, ViewportOutput},
};

pub use crate::__bundled::codemirror_languages::view::{ParseIdleStep as WastIdleStep, ParseIdleWork as WastIdleWork};

pub type WastViewportError = ParseViewportError<ParseError>;

impl ViewportConfig for WastConfig {
    type Job = WastParseJob;
    type Publication = WastPublication;

    fn viewport_job(&self, text: Text) -> Self::Job {
        WastConfig::viewport_job(self, text)
    }

    fn publication_output(publication: &WastPublication) -> &Arc<WastParseOutput> {
        &publication.output
    }

    fn publication(output: Arc<WastParseOutput>) -> WastPublication {
        WastPublication::new(output)
    }
}

impl ViewportJob for WastParseJob {
    type Output = WastParseOutput;
    type Error = ParseError;

    fn cutoff_after(&self, start: usize, units: usize) -> Option<usize> {
        WastParseJob::cutoff_after(self, start, units)
    }

    fn in_flight_progress(&self) -> Option<usize> {
        WastParseJob::in_flight_progress(self)
    }

    fn advance(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<(usize, Option<Self::Output>), ParseError> {
        let step = WastParseJob::advance(self, upto, rounds)?;
        Ok((step.rounds, step.output))
    }
}

impl ViewportOutput for WastParseOutput {
    fn parsed_to(&self) -> usize {
        self.parsed_to
    }

    fn complete(&self) -> bool {
        self.complete
    }
}

/// Access the WAST viewport worker on an [`EditorView`].
/// Positions are raw UTF-8 byte offsets. Published trees are separate from
/// synchronous syntax and from the worker's ready stage.
pub trait WastViewportExt {
    /// Read the state's published WAST viewport tree through `upto`.
    fn wast_syntax_tree(&self, upto: usize) -> Option<Arc<WastParseOutput>>;

    /// Highlight bytes in the published viewport tree. Return `None` for
    /// invalid boundaries or if the published prefix does not cover the range.
    /// Staged trees and token overrun do not extend coverage.
    fn wast_viewport_highlights(
        &self,
        range: Range<usize>,
    ) -> Option<impl Iterator<Item = HighlightSpan<'_>>>;

    /// WAST language data in facet order at an original UTF-8 byte boundary.
    /// Positional rules read only the published tree, not staged output. A
    /// token in that tree can extend past its reported coverage. Beyond its
    /// end, predicates receive the root node. Invalid offsets, including CRLF
    /// interiors, or inactive viewport parsers return an empty list. It does not
    /// include independently installed language-data providers.
    fn wast_viewport_data_at(&self, position: usize, side: Assoc) -> Vec<Arc<LanguageData>>;

    /// Check staged or published coverage without parsing or publishing.
    /// Coverage at the end of the document requires a complete parse.
    fn wast_syntax_tree_available(&self, upto: usize) -> bool;

    /// Stage coverage or return a ready tree without publishing. Return `None`
    /// if no viewport parser is installed or coverage is not ready. The round
    /// quota is not a time limit.
    fn ensure_wast_syntax_tree(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<Option<Arc<WastParseOutput>>, ParseError>;

    /// Ensure coverage and commit a newer ready snapshot, if any. A zero quota
    /// can commit an existing stage. Return whether the requested prefix is
    /// published. A commit error keeps both the old state and stage.
    fn force_wast_parsing(&mut self, upto: usize, rounds: usize)
    -> Result<bool, WastViewportError>;

    /// Get an idle ticket only when reported geometry leaves work to do.
    /// The caller schedules work and paints new output.
    fn wast_idle_work(&self) -> Option<WastIdleWork>;

    /// Work toward the measured viewport, then ahead of it in a later call.
    /// Run at most `rounds` live rounds, plus staging or end-of-document work.
    /// Retry a rejected stage before advancing the parser. Return `None` for
    /// stale work or when no work is due.
    fn run_wast_idle(
        &mut self,
        work: &WastIdleWork,
        rounds: usize,
    ) -> Result<Option<WastIdleStep>, WastViewportError>;

    /// The error that stopped the current job, if any. The last published
    /// prefix stays available. There is no fallback parse.
    fn wast_parse_error(&self) -> Option<ParseError>;
}

impl<M: Clone> WastViewportExt for EditorView<M> {
    fn wast_syntax_tree(&self, upto: usize) -> Option<Arc<WastParseOutput>> {
        self.state().wast_syntax_tree(upto)
    }

    fn wast_viewport_highlights(
        &self,
        range: Range<usize>,
    ) -> Option<impl Iterator<Item = HighlightSpan<'_>>> {
        Some(
            self.state()
                .wast_publication_for_range(&range)?
                .highlights(range),
        )
    }

    fn wast_viewport_data_at(&self, position: usize, side: Assoc) -> Vec<Arc<LanguageData>> {
        self.state().wast_viewport_data(position, side)
    }

    fn wast_syntax_tree_available(&self, upto: usize) -> bool {
        self.state().text().is_char_boundary(upto)
            && (self
                .viewport_worker::<WastConfig>()
                .is_some_and(|worker| worker.ready(upto).is_some())
                || self.wast_syntax_tree(upto).is_some())
    }

    fn ensure_wast_syntax_tree(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<Option<Arc<WastParseOutput>>, ParseError> {
        self.ensure_viewport::<WastConfig>(upto, rounds)
    }

    fn force_wast_parsing(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<bool, WastViewportError> {
        self.force_viewport::<WastConfig>(upto, rounds)
    }

    fn wast_idle_work(&self) -> Option<WastIdleWork> {
        self.viewport_idle_work::<WastConfig>()
    }

    fn run_wast_idle(
        &mut self,
        work: &WastIdleWork,
        rounds: usize,
    ) -> Result<Option<WastIdleStep>, WastViewportError> {
        self.run_viewport_idle::<WastConfig>(work, rounds)
    }

    fn wast_parse_error(&self) -> Option<ParseError> {
        self.viewport_worker::<WastConfig>()?.error()
    }
}

#[cfg(test)]
mod tests;
