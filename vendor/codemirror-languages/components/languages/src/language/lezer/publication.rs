use std::{
    fmt,
    ops::Range,
    sync::{Arc, OnceLock},
};

use crate::__bundled::codemirror_languages::{
    EditorState, StateContext, StatePublication,
    language::{HighlightContext, HighlightSpan, lezer::ConfiguredHighlights},
    language_data::{NativeLanguage, active_lr_viewport},
};

use super::LrParseOutput;

#[doc(hidden)]
pub struct LrPublication {
    pub(crate) output: Arc<LrParseOutput>,
    highlights: OnceLock<ConfiguredHighlights>,
}

impl fmt::Debug for LrPublication {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LrPublication")
            .field("parsed_to", &self.output.parsed_to)
            .field("complete", &self.output.complete)
            .finish_non_exhaustive()
    }
}

impl LrPublication {
    pub(crate) fn new(output: Arc<LrParseOutput>) -> Self {
        Self {
            output,
            highlights: OnceLock::new(),
        }
    }

    pub(crate) fn highlights(
        &self,
        range: Range<usize>,
    ) -> impl Iterator<Item = HighlightSpan<'_>> {
        self.highlights
            .get_or_init(|| ConfiguredHighlights::build(self.output.tree.root()))
            .clipped(range)
    }
}

impl StatePublication for LrPublication {
    fn retain(&self, start: &StateContext<'_>, next: &StateContext<'_>) -> bool {
        active_lr_viewport(start)
            .is_some_and(|old| active_lr_viewport(next).is_some_and(|new| Arc::ptr_eq(&old, &new)))
    }
}

/// Queries for the JSON and Lezer viewport publications on an editor state.
pub trait LrStateExt {
    /// Read the published JSON tree at a covered UTF-8 byte offset.
    fn json_syntax_tree(&self, upto: usize) -> Option<Arc<LrParseOutput>>;

    /// Read the published Lezer grammar tree at a covered UTF-8 byte offset.
    fn lezer_syntax_tree(&self, upto: usize) -> Option<Arc<LrParseOutput>>;

    /// Get the JSON highlight context for a nonempty published range.
    fn json_viewport_highlight_context(&self, range: &Range<usize>) -> Option<HighlightContext>;

    /// Get the Lezer highlight context for a nonempty published range.
    fn lezer_viewport_highlight_context(&self, range: &Range<usize>) -> Option<HighlightContext>;

    #[doc(hidden)]
    fn lr_syntax_tree(&self, language: NativeLanguage, upto: usize) -> Option<Arc<LrParseOutput>>;

    #[doc(hidden)]
    fn lr_viewport_highlight_context(
        &self,
        language: NativeLanguage,
        range: &Range<usize>,
    ) -> Option<HighlightContext>;

    #[doc(hidden)]
    fn lr_publication_for_range(
        &self,
        language: NativeLanguage,
        range: &Range<usize>,
    ) -> Option<&LrPublication>;
}

impl LrStateExt for EditorState {
    /// Read the published JSON viewport tree that covers the offset.
    fn json_syntax_tree(&self, upto: usize) -> Option<Arc<LrParseOutput>> {
        self.lr_syntax_tree(NativeLanguage::Json, upto)
    }

    /// Read the published Lezer grammar viewport tree that covers the offset.
    fn lezer_syntax_tree(&self, upto: usize) -> Option<Arc<LrParseOutput>> {
        self.lr_syntax_tree(NativeLanguage::LezerGrammar, upto)
    }

    /// Get the JSON root highlight scope when a valid nonempty range is covered.
    fn json_viewport_highlight_context(&self, range: &Range<usize>) -> Option<HighlightContext> {
        self.lr_viewport_highlight_context(NativeLanguage::Json, range)
    }

    /// Get the Lezer grammar root highlight scope when a valid nonempty range is covered.
    fn lezer_viewport_highlight_context(&self, range: &Range<usize>) -> Option<HighlightContext> {
        self.lr_viewport_highlight_context(NativeLanguage::LezerGrammar, range)
    }

    // Working stages and token overrun do not extend coverage. EOF requires
    // a complete parse. The language check prevents cross-grammar queries.
    fn lr_syntax_tree(&self, language: NativeLanguage, upto: usize) -> Option<Arc<LrParseOutput>> {
        let output = &self.publication::<LrPublication>()?.output;
        (output.language() == language
            && self.text().is_char_boundary(upto)
            && output.covers(upto, self.text().len()))
        .then(|| Arc::clone(output))
    }

    fn lr_viewport_highlight_context(
        &self,
        language: NativeLanguage,
        range: &Range<usize>,
    ) -> Option<HighlightContext> {
        if range.is_empty() {
            return None;
        }
        self.lr_publication_for_range(language, range)?
            .output
            .tree
            .highlight_context()
    }

    fn lr_publication_for_range(
        &self,
        language: NativeLanguage,
        range: &Range<usize>,
    ) -> Option<&LrPublication> {
        let published = self.publication::<LrPublication>()?;
        (published.output.language() == language
            && self.text().is_valid_range(range.clone())
            && published.output.covers(range.end, self.text().len()))
        .then_some(published)
    }
}
