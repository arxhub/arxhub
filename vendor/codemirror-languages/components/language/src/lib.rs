//! Stream language, highlighting, and parsing services for native editors.
//!
//! Positions are UTF-8 byte offsets. See `LICENSE` for the license notices.

pub mod bidi;
#[doc(hidden)]
pub mod highlight;
mod indent;
mod language_facet;
mod language_id;
pub mod parse_service;
mod stream;

pub use bidi::{BidiIsolateOptions, bidi_isolates, configured_bidi_isolates};
pub use crate::__bundled::codemirror_state::{LanguageData, language_data_provider};
pub use highlight::{
    Color, CustomTagModifier, DEFAULT_HIGHLIGHT_STYLE, HighlightContext, HighlightLayer,
    HighlightProperties, HighlightResets, HighlightRule, HighlightSelector, HighlightStyle,
    HighlightTag, HighlightTheme, TagModifier, TextDecoration, TokenTable, highlighting_for,
    highlighting_for_context, highlighting_for_language,
};
pub use indent::{IndentContext, IndentOptions};
pub use language_facet::LanguageFacet;
pub use language_id::{LanguageId, LanguageRootId};
pub use parse_service::{
    ParseJob, ParseRequest, ParseService, ParseSkip, ParseSnapshot, ParseStep, whole_document,
};
pub use stream::{
    HighlightSpan, StreamDocument, StreamLanguage, StreamSettings, StreamUpdateError,
};

pub mod lezer;
pub mod language {
    pub mod brackets;
    pub mod fold;
    pub mod indent_service;
}
pub use language::{brackets, fold, indent_service};
