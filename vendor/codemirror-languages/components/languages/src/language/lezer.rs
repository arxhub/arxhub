//! Lezer parser runtime and its CodeMirror language services.
//!
//! The parser uses strict LR, bounded GLR, or bounded recovery with version 14
//! Lezer tables. See [`codemirror_syntax`] for runtime behavior and limits.

mod bracket_handle;
mod fold;
mod fragments;
pub(super) mod indent;
mod job;
mod parser;
mod publication;
pub(super) mod service_node;

pub(in crate::__bundled::codemirror_languages::language) use bracket_handle::match_lr_marked;
pub use bracket_handle::{BRACKET_MATCHING_HANDLE, LrBracketHandle};
pub use crate::__bundled::codemirror_language::lezer::{
    CLOSED_BY, GROUP, ISOLATE, Isolation, LANGUAGE_DATA, LanguageFacet, NodeProp, NodePropSource,
    NodeType, OPENED_BY, StyleSelectorError, StyleTags, SyntaxNode, SyntaxTree, style_tags,
};
pub(crate) use crate::__bundled::codemirror_language::lezer::{
    ConfiguredHighlights, NodeTypes, STYLE_RULES, StyleRules, StyledNode, select_tags,
};
pub(in crate::__bundled::codemirror_languages::language) use crate::__bundled::codemirror_syntax::session;
pub use crate::__bundled::codemirror_syntax::{
    Action, ActionKind, ContextTracker, DecodeError, ExternalOptions, ExternalToken,
    ExternalTokenizer, GrammarError, GrammarSpec, LocalTokenGroup, ParseError, ReuseStats,
    SERIALIZED_VERSION, SerializedTables, Specialization, Specializer, StackView, State,
    TableError, Tables, TokenInput, Tokenizer,
};
pub use fold::{FOLD, LrFoldCallback, LrFoldNode};
pub(in crate::__bundled::codemirror_languages::language) use fold::{FoldRowComparison, stock_fold};
pub(crate) use fragments::NormalizedEdges;
pub use indent::{INDENT, LrIndentContext, LrIndentStrategy};
pub(crate) use job::LrParseJob;
pub use job::{LrParseOutput, LrParseStep};
pub use parser::{Parser, TreeFragment};
pub(crate) use publication::LrPublication;
pub use publication::LrStateExt;
pub use service_node::LrSyntaxNode;
