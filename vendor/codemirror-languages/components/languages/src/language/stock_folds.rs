use std::{ops::Range, sync::LazyLock};

use crate::__bundled::codemirror_languages::{
    EditorState, Extension,
    language::{
        fold::{AttachedFold, syntax_fold_attachment, syntax_fold_default, syntax_fold_in_state},
        markdown::markdown_snapshot,
    },
    language_data::{NativeSyntax, attached_language_snapshot, fold_catalog_markdown_html},
};

pub(crate) fn attached_fold_extension() -> Extension {
    static EXTENSION: LazyLock<Extension> = LazyLock::new(|| {
        syntax_fold_attachment(|state, start, end| {
            let Some(snapshot) = attached_language_snapshot(state) else {
                return AttachedFold::Defer;
            };
            let range = match snapshot.syntax() {
                NativeSyntax::Markdown(host) => host
                    .foldable(start, end)
                    .or_else(|| fold_catalog_markdown_html(state, &snapshot, start, end)),
                syntax => fold_native(state, syntax, start..end),
            };
            range.map_or(AttachedFold::NoFold, AttachedFold::Fold)
        })
    });
    EXTENSION.clone()
}

pub(crate) fn markdown_fold_extension() -> Extension {
    static EXTENSION: LazyLock<Extension> = LazyLock::new(|| {
        syntax_fold_default(|state, start, end| {
            markdown_snapshot(state)?.markdown_code_fold(state, start, end)
        })
    });
    EXTENSION.clone()
}

// The host checks that explicit syntax matches the editor text. If it is
// current, its no-fold result takes precedence over installed syntax, too.
pub fn syntax_fallback(
    explicit: Option<&NativeSyntax>,
) -> impl Fn(&EditorState, usize, usize) -> Option<Range<usize>> + '_ {
    move |state, start, end| match explicit {
        Some(syntax) => fold_native(state, syntax, start..end),
        None => syntax_fold_in_state(state, start, end),
    }
}

fn fold_native(
    state: &EditorState,
    syntax: &NativeSyntax,
    line: Range<usize>,
) -> Option<Range<usize>> {
    if let NativeSyntax::Cpp(doc) = syntax {
        doc.foldable_in_state(state, line)
    } else if syntax.has_configured_folds() {
        syntax.foldable_in_scope(state, 0..state.text().len(), line)
    } else {
        syntax.foldable(line.start, line.end)
    }
}
