//! Caller-driven JSON and Lezer grammar viewport parsing.

use std::{ops::Range, sync::Arc};

use crate::__bundled::codemirror_languages::{
    Text,
    language::{
        HighlightSpan,
        lezer::{LrParseJob, LrParseOutput, LrPublication, LrStateExt, ParseError},
    },
    language_data::{LrConfig, NativeLanguage},
    view::{
        EditorView, ParseViewportError, ViewportConfig, ViewportJob, ViewportOutput, ViewportWorker,
    },
};

pub use crate::__bundled::codemirror_languages::view::{
    ParseIdleStep as JsonIdleStep, ParseIdleStep as LezerIdleStep, ParseIdleWork as JsonIdleWork,
    ParseIdleWork as LezerIdleWork,
};

pub type JsonViewportError = ParseViewportError<ParseError>;
pub type LezerViewportError = ParseViewportError<ParseError>;

impl ViewportConfig for LrConfig {
    type Job = LrParseJob;
    type Publication = LrPublication;

    fn viewport_job(&self, text: Text) -> Self::Job {
        LrConfig::viewport_job(self, text)
    }

    fn publication_output(publication: &LrPublication) -> &Arc<LrParseOutput> {
        &publication.output
    }

    fn publication(output: Arc<LrParseOutput>) -> LrPublication {
        LrPublication::new(output)
    }
}

impl ViewportJob for LrParseJob {
    type Output = LrParseOutput;
    type Error = ParseError;

    fn cutoff_after(&self, start: usize, units: usize) -> Option<usize> {
        LrParseJob::cutoff_after(self, start, units)
    }

    fn in_flight_progress(&self) -> Option<usize> {
        LrParseJob::in_flight_progress(self)
    }

    fn advance(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<(usize, Option<Self::Output>), ParseError> {
        let step = self.advance_viewport(upto, rounds)?;
        Ok((step.rounds, step.output))
    }
}

impl ViewportOutput for LrParseOutput {
    fn parsed_to(&self) -> usize {
        self.parsed_to
    }

    fn complete(&self) -> bool {
        self.complete
    }
}

/// Access the JSON or Lezer grammar viewport worker on an [`EditorView`].
/// Positions are raw UTF-8 byte offsets. Only one grammar is active at a time.
pub trait LrViewportExt {
    /// Read the state's published JSON tree through `upto`.
    fn json_syntax_tree(&self, upto: usize) -> Option<Arc<LrParseOutput>>;

    /// Highlight the requested bytes if the published JSON prefix covers them.
    fn json_viewport_highlights(
        &self,
        range: Range<usize>,
    ) -> Option<impl Iterator<Item = HighlightSpan<'_>>>;

    /// Check staged or published JSON coverage without parse work.
    fn json_syntax_tree_available(&self, upto: usize) -> bool;

    /// Stage JSON coverage through `upto` without publishing it.
    fn ensure_json_syntax_tree(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<Option<Arc<LrParseOutput>>, ParseError>;

    /// Ensure and publish JSON coverage. A zero quota can publish a ready stage.
    fn force_json_parsing(&mut self, upto: usize, rounds: usize)
    -> Result<bool, JsonViewportError>;

    /// Get an idle ticket for measured JSON viewport work.
    fn json_idle_work(&self) -> Option<JsonIdleWork>;

    /// Work toward the current JSON viewport. Return `None` for a stale ticket
    /// or when no work remains. The quota does not include staging work.
    fn run_json_idle(
        &mut self,
        work: &JsonIdleWork,
        rounds: usize,
    ) -> Result<Option<JsonIdleStep>, JsonViewportError>;

    /// Return the error that stopped the current JSON job.
    fn json_parse_error(&self) -> Option<ParseError>;

    /// Read the state's published Lezer grammar tree through `upto`.
    fn lezer_syntax_tree(&self, upto: usize) -> Option<Arc<LrParseOutput>>;

    /// Highlight the requested bytes if the published Lezer grammar prefix covers them.
    fn lezer_viewport_highlights(
        &self,
        range: Range<usize>,
    ) -> Option<impl Iterator<Item = HighlightSpan<'_>>>;

    /// Check staged or published Lezer grammar coverage without parse work.
    fn lezer_syntax_tree_available(&self, upto: usize) -> bool;

    /// Stage Lezer grammar coverage through `upto` without publishing it.
    fn ensure_lezer_syntax_tree(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<Option<Arc<LrParseOutput>>, ParseError>;

    /// Ensure and publish Lezer grammar coverage. A zero quota can publish a ready stage.
    fn force_lezer_parsing(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<bool, LezerViewportError>;

    /// Get an idle ticket for measured Lezer grammar viewport work.
    fn lezer_idle_work(&self) -> Option<LezerIdleWork>;

    /// Work toward the current Lezer grammar viewport. Return `None` for a stale ticket
    /// or when no work remains. The quota does not include staging work.
    fn run_lezer_idle(
        &mut self,
        work: &LezerIdleWork,
        rounds: usize,
    ) -> Result<Option<LezerIdleStep>, LezerViewportError>;

    /// Return the error that stopped the current Lezer grammar job.
    fn lezer_parse_error(&self) -> Option<ParseError>;
}

impl<M: Clone> LrViewportExt for EditorView<M> {
    fn json_syntax_tree(&self, upto: usize) -> Option<Arc<LrParseOutput>> {
        self.state().json_syntax_tree(upto)
    }

    fn json_viewport_highlights(
        &self,
        range: Range<usize>,
    ) -> Option<impl Iterator<Item = HighlightSpan<'_>>> {
        highlights(self, NativeLanguage::Json, range)
    }

    fn json_syntax_tree_available(&self, upto: usize) -> bool {
        available(self, NativeLanguage::Json, upto)
    }

    fn ensure_json_syntax_tree(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<Option<Arc<LrParseOutput>>, ParseError> {
        ensure(self, NativeLanguage::Json, upto, rounds)
    }

    fn force_json_parsing(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<bool, JsonViewportError> {
        if worker(self, NativeLanguage::Json).is_none() {
            return Ok(false);
        }
        self.force_viewport::<LrConfig>(upto, rounds)
    }

    fn json_idle_work(&self) -> Option<JsonIdleWork> {
        worker(self, NativeLanguage::Json)?;
        self.viewport_idle_work::<LrConfig>()
    }

    fn run_json_idle(
        &mut self,
        work: &JsonIdleWork,
        rounds: usize,
    ) -> Result<Option<JsonIdleStep>, JsonViewportError> {
        if worker(self, NativeLanguage::Json).is_none() {
            return Ok(None);
        }
        self.run_viewport_idle::<LrConfig>(work, rounds)
    }

    fn json_parse_error(&self) -> Option<ParseError> {
        worker(self, NativeLanguage::Json)?.error()
    }

    fn lezer_syntax_tree(&self, upto: usize) -> Option<Arc<LrParseOutput>> {
        self.state().lezer_syntax_tree(upto)
    }

    fn lezer_viewport_highlights(
        &self,
        range: Range<usize>,
    ) -> Option<impl Iterator<Item = HighlightSpan<'_>>> {
        highlights(self, NativeLanguage::LezerGrammar, range)
    }

    fn lezer_syntax_tree_available(&self, upto: usize) -> bool {
        available(self, NativeLanguage::LezerGrammar, upto)
    }

    fn ensure_lezer_syntax_tree(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<Option<Arc<LrParseOutput>>, ParseError> {
        ensure(self, NativeLanguage::LezerGrammar, upto, rounds)
    }

    fn force_lezer_parsing(
        &mut self,
        upto: usize,
        rounds: usize,
    ) -> Result<bool, LezerViewportError> {
        if worker(self, NativeLanguage::LezerGrammar).is_none() {
            return Ok(false);
        }
        self.force_viewport::<LrConfig>(upto, rounds)
    }

    fn lezer_idle_work(&self) -> Option<LezerIdleWork> {
        worker(self, NativeLanguage::LezerGrammar)?;
        self.viewport_idle_work::<LrConfig>()
    }

    fn run_lezer_idle(
        &mut self,
        work: &LezerIdleWork,
        rounds: usize,
    ) -> Result<Option<LezerIdleStep>, LezerViewportError> {
        if worker(self, NativeLanguage::LezerGrammar).is_none() {
            return Ok(None);
        }
        self.run_viewport_idle::<LrConfig>(work, rounds)
    }

    fn lezer_parse_error(&self) -> Option<ParseError> {
        worker(self, NativeLanguage::LezerGrammar)?.error()
    }
}

fn worker<M: Clone>(
    view: &EditorView<M>,
    language: NativeLanguage,
) -> Option<&ViewportWorker<LrConfig>> {
    view.viewport_worker::<LrConfig>()
        .filter(|worker| worker.config().language() == language)
}

fn highlights<M: Clone>(
    view: &EditorView<M>,
    language: NativeLanguage,
    range: Range<usize>,
) -> Option<impl Iterator<Item = HighlightSpan<'_>>> {
    Some(
        view.state()
            .lr_publication_for_range(language, &range)?
            .highlights(range),
    )
}

fn available<M: Clone>(view: &EditorView<M>, language: NativeLanguage, upto: usize) -> bool {
    let Some(worker) = worker(view, language) else {
        return false;
    };
    view.state().text().is_char_boundary(upto)
        && (worker.ready(upto).is_some() || view.state().lr_syntax_tree(language, upto).is_some())
}

fn ensure<M: Clone>(
    view: &mut EditorView<M>,
    language: NativeLanguage,
    upto: usize,
    rounds: usize,
) -> Result<Option<Arc<LrParseOutput>>, ParseError> {
    if worker(view, language).is_none() {
        return Ok(None);
    }
    view.ensure_viewport::<LrConfig>(upto, rounds)
}

#[cfg(test)]
mod tests;
