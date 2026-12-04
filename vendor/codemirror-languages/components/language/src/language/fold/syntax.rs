use std::{
    ops::Range,
    sync::{Arc, LazyLock},
};

use crate::__bundled::codemirror_state::{EditorState, Extension, Facet};

use super::valid_range;

type Provider<T> = Arc<dyn Fn(&EditorState, usize, usize) -> T + Send + Sync>;
type FoldService = Provider<Option<Range<usize>>>;
type FoldAttachments = Facet<Provider<AttachedFold>, Vec<Provider<AttachedFold>>>;

static SERVICES: LazyLock<Facet<FoldService, Vec<FoldService>>> = LazyLock::new(Facet::collect);
static ATTACHMENTS: LazyLock<FoldAttachments> = LazyLock::new(Facet::collect);
static FALLBACKS: LazyLock<Facet<FoldService, Vec<FoldService>>> = LazyLock::new(Facet::collect);
static DEFAULTS: LazyLock<Facet<FoldService, Vec<FoldService>>> = LazyLock::new(Facet::collect);

/// Register a fold service. Higher-precedence services run first, before the
/// host's syntax rule. Return `None` to defer to the next service or rule.
pub fn fold_service(
    provider: impl Fn(&EditorState, usize, usize) -> Option<Range<usize>> + Send + Sync + 'static,
) -> Extension {
    SERVICES.of(Arc::new(provider))
}

/// The result of a fold query to an attached syntax provider.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AttachedFold {
    /// The provider has no current syntax for this editor.
    Defer,
    /// Current syntax has no fold. Do not ask other syntax providers.
    NoFold,
    /// Current syntax supplies a fold in the host's UTF-8 bytes.
    Fold(Range<usize>),
}

/// Register an attached syntax provider. The first provider in extension
/// precedence order that does not defer supplies the syntax result.
pub fn syntax_fold_attachment(
    provider: impl Fn(&EditorState, usize, usize) -> AttachedFold + Send + Sync + 'static,
) -> Extension {
    ATTACHMENTS.of(Arc::new(provider))
}

/// Register a syntax fallback, such as a document wrapper. Fallbacks run in
/// extension precedence order when no attached provider has current syntax.
pub fn syntax_fold_fallback(
    provider: impl Fn(&EditorState, usize, usize) -> Option<Range<usize>> + Send + Sync + 'static,
) -> Extension {
    FALLBACKS.of(Arc::new(provider))
}

/// Register a default syntax provider. Defaults run in extension precedence
/// order only after all attached providers and syntax fallbacks defer.
pub fn syntax_fold_default(
    provider: impl Fn(&EditorState, usize, usize) -> Option<Range<usize>> + Send + Sync + 'static,
) -> Extension {
    DEFAULTS.of(Arc::new(provider))
}

/// Ask configured services whether a line block is foldable. Use `syntax`
/// only when all services defer. Both block endpoints and the proposed fold
/// must be valid UTF-8 byte offsets. The first returned range takes
/// precedence. Reject an invalid range without asking other providers.
pub fn foldable(
    state: &EditorState,
    start: usize,
    end: usize,
    syntax: impl FnOnce(&EditorState, usize, usize) -> Option<Range<usize>>,
) -> Option<Range<usize>> {
    if !state.text().is_valid_range(start..end) {
        return None;
    }
    let services = state
        .context()
        .facet(&SERVICES)
        .expect("typed fold services");
    services
        .iter()
        .find_map(|service| service(state, start, end))
        .or_else(|| syntax(state, start, end))
        .filter(|range| valid_range(state.text(), range))
}

/// Ask configured services, then installed syntax providers, for a fold.
/// Bounds and the returned range use the host's original UTF-8 byte offsets.
/// Use [`foldable`] to supply an explicit syntax rule instead.
pub fn foldable_in_state(state: &EditorState, start: usize, end: usize) -> Option<Range<usize>> {
    foldable(state, start, end, syntax_fold_in_state)
}

/// Resolve only the installed syntax providers. Pass this function to
/// [`foldable`] or to a command or gutter that already calls `foldable`.
/// Those callers run configured fold services and validate the bounds.
pub fn syntax_fold_in_state(state: &EditorState, start: usize, end: usize) -> Option<Range<usize>> {
    let context = state.context();
    let attachments = context.facet(&ATTACHMENTS).expect("typed fold attachments");
    for provider in attachments.iter() {
        match provider(state, start, end) {
            AttachedFold::Defer => {}
            AttachedFold::NoFold => return None,
            AttachedFold::Fold(range) => return Some(range),
        }
    }
    for facet in [&*FALLBACKS, &*DEFAULTS] {
        let providers = context.facet(facet).expect("typed fold fallbacks");
        if let Some(range) = providers.iter().find_map(|fold| fold(state, start, end)) {
            return Some(range);
        }
    }
    None
}

/// Walk from the innermost node at the line end. A valid outer fold on the
/// same line replaces the inner one. Keep the inner fold when an ancestor
/// starts on an earlier line.
pub fn fold_on_line<N: Copy>(
    nodes: impl Iterator<Item = N>,
    line: Range<usize>,
    range: impl Fn(N) -> Range<usize>,
    mut proposal: impl FnMut(N) -> Option<Range<usize>>,
) -> Option<Range<usize>> {
    let mut found = None;
    for node in nodes {
        let span = range(node);
        if span.end <= line.end || span.start > line.end {
            continue;
        }
        if found.is_some() && span.start < line.start {
            break;
        }
        if let Some(fold) = proposal(node)
            && (line.start..=line.end).contains(&fold.start)
            && line.end < fold.end
        {
            found = Some(fold);
        }
    }
    found
}

#[cfg(test)]
#[path = "syntax/tests.rs"]
mod tests;
