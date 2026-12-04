//! Built-in languages and native language services.
//!
//! The generic services are also available from [`codemirror_language`].

pub mod angular;
pub mod brackets {
    pub(crate) use super::stock_brackets::node_delimiter;
    pub use crate::__bundled::codemirror_language::brackets::*;
}
pub mod cpp;
pub mod css;
pub mod fold;
pub mod go;
pub mod html;
mod indent_service;
pub mod java;
pub mod javascript;
pub mod jinja;
pub mod json;
pub mod less;
pub mod lezer;
pub mod lezer_grammar;
pub mod liquid;
pub mod markdown;
pub mod php;
pub mod python;
pub mod rust;
pub mod sass;
pub mod sql;
pub(crate) mod stock_brackets;
#[doc(hidden)]
pub mod stock_folds;
pub mod vue;
pub mod wast;
pub mod xml;
pub mod yaml;

pub(crate) use crate::__bundled::codemirror_language::bidi;
pub use crate::__bundled::codemirror_language::{
    BidiIsolateOptions, Color, CustomTagModifier, DEFAULT_HIGHLIGHT_STYLE, HighlightContext,
    HighlightLayer, HighlightProperties, HighlightResets, HighlightRule, HighlightSelector,
    HighlightSpan, HighlightStyle, HighlightTag, HighlightTheme, IndentContext, IndentOptions,
    LanguageData, LanguageId, LanguageRootId, ParseJob, ParseRequest, ParseService, ParseSkip,
    ParseSnapshot, ParseStep, StreamDocument, StreamLanguage, StreamSettings, StreamUpdateError,
    TagModifier, TextDecoration, TokenTable, bidi_isolates, configured_bidi_isolates,
    highlighting_for, highlighting_for_context, highlighting_for_language, language_data_provider,
    parse_service, whole_document,
};
#[doc(hidden)]
pub use crate::__bundled::codemirror_state::line_projection;
pub(crate) use indent_service::has_indent_services;
pub use indent_service::{
    INDENT_UNIT, IndentDecision, IndentStyle, MarkdownCodeIndent, MarkdownWastIndent,
    get_indent_unit, get_indentation, indent_range, indent_service, indent_string,
};

use crate::__bundled::codemirror_languages::language_data::NativeLanguage;

/// Resolve layers using a bundled language and its parser options. `None`
/// matches only unscoped styles. See [`highlighting_for_language`].
#[must_use]
pub fn highlighting_for_native(
    layers: &[HighlightLayer<'_>],
    tags: &[HighlightTag],
    language: Option<NativeLanguage>,
    theme: HighlightTheme,
) -> HighlightProperties {
    highlighting_for_language(
        layers,
        tags,
        language.map(NativeLanguage::highlight_id),
        theme,
    )
}

pub(crate) fn root_highlight_context(
    language: NativeLanguage,
    row: &lezer::NodeType,
) -> Option<HighlightContext> {
    row.is_top().then(|| {
        HighlightContext::new(language.highlight_id())
            .with_root(row.id(), row.data_facet().map(lezer::LanguageFacet::id))
    })
}
