//! Route indentation queries to stock syntax and installed code mounts.

use std::{ops::Range, sync::Arc};

use crate::__bundled::codemirror_language::indent_service::{self as generic, IndentSource};

use crate::__bundled::codemirror_languages::{
    ChangeSet, EditError, EditorState, Text,
    language_data::{
        NativeSyntax, SupportedDocument, attached_language_snapshot, indent_catalog_markdown_html,
    },
};

use super::{
    IndentContext, IndentOptions, lezer::indent::rust_indentation, line_projection::splits_crlf,
    markdown::markdown_snapshot,
};

mod mounted;

pub(super) use generic::syntax_indent_fallback;
pub use generic::{
    INDENT_UNIT, IndentDecision, IndentStyle, get_indent_unit, indent_service, indent_string,
};
pub(crate) use generic::{has_indent_services, style};
pub use mounted::{MarkdownCodeIndent, MarkdownWastIndent};

/// Get indentation at a byte position. Consult services in priority order,
/// then current explicit or attached syntax, including installed Markdown code
/// mounts with WAST, JSON, Lezer, or configured Rust syntax. A matching syntax projection
/// supplies logical line bounds. Ignore stale syntax.
pub fn get_indentation(
    state: &EditorState,
    position: usize,
    options: IndentOptions<'_>,
    syntax: Option<&NativeSyntax>,
) -> Result<Option<usize>, EditError> {
    generic::get_indentation(
        state,
        position,
        options,
        Some(&StockIndent::new(state, syntax)),
    )
}

/// Create changes for every logical line touched by the inclusive endpoints.
/// Later queries see the indentation computed for earlier replacements. A
/// whitespace-only line is cleared only if its query produced a column.
/// Do not apply a projected edit that joins separate line breaks.
pub fn indent_range(
    state: &EditorState,
    range: Range<usize>,
    syntax: Option<&NativeSyntax>,
) -> Result<ChangeSet, EditError> {
    generic::indent_range(state, range, Some(&StockIndent::new(state, syntax)))
}

struct StockIndent<'a> {
    explicit: Option<&'a NativeSyntax>,
    tracked: Option<Arc<SupportedDocument>>,
    markdown: Option<Arc<SupportedDocument>>,
}

impl<'a> StockIndent<'a> {
    fn new(state: &EditorState, syntax: Option<&'a NativeSyntax>) -> Self {
        let explicit = syntax.filter(|syntax| syntax.text() == state.text());
        let tracked = if let Some(explicit) = explicit {
            matches!(explicit, NativeSyntax::Rust(_))
                .then(|| attached_language_snapshot(state))
                .flatten()
                .filter(|doc| std::ptr::eq(doc.syntax(), explicit))
        } else {
            attached_language_snapshot(state)
        };
        let markdown = (explicit.is_none() && tracked.is_none())
            .then(|| markdown_snapshot(state))
            .flatten();
        Self {
            explicit,
            tracked,
            markdown,
        }
    }

    fn syntax(&self) -> Option<&NativeSyntax> {
        self.explicit
            .or_else(|| self.tracked.as_deref().map(SupportedDocument::syntax))
    }
}

impl IndentSource for StockIndent<'_> {
    fn projected_lines(&self) -> Option<&Text> {
        self.syntax()
            .and_then(NativeSyntax::projected_lines)
            .or_else(|| match self.markdown.as_ref()?.syntax() {
                NativeSyntax::Markdown(doc) => doc.projected_lines(),
                _ => None,
            })
    }

    fn indentation(
        &self,
        state: &EditorState,
        context: &IndentContext<'_>,
        options: IndentOptions<'_>,
    ) -> IndentDecision {
        let Some(syntax) = self.syntax() else {
            return IndentDecision::Defer;
        };
        let position = context.position();
        let settings = context.settings();
        let column = match syntax {
            NativeSyntax::Wast(doc) => doc.indentation_with_context(Some(state), context),
            NativeSyntax::Json(doc) => {
                doc.indentation_with_state(Some(state), position, settings, options)
            }
            NativeSyntax::LezerGrammar(doc) => {
                doc.indentation_with_state(Some(state), position, settings, options)
            }
            NativeSyntax::Rust(doc)
                if self.tracked.is_some() && !splits_crlf(doc.text().as_str(), position) =>
            {
                rust_indentation(doc, state, context)
            }
            NativeSyntax::Markdown(_) => self
                .tracked
                .as_deref()
                .and_then(|doc| indent_catalog_markdown_html(state, doc, context))
                .or_else(|| syntax.indentation(position, settings, options)),
            _ => syntax.indentation(position, settings, options),
        };
        column.map_or(IndentDecision::Inherit, IndentDecision::Column)
    }

    fn fallback_indentation(
        &self,
        state: &EditorState,
        context: &IndentContext<'_>,
    ) -> Option<usize> {
        self.markdown
            .as_ref()
            .and_then(|snapshot| snapshot.markdown_code_indentation(state, context))
    }
}
