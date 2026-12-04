use std::{
    ops::Range as ByteRange,
    sync::{Arc, LazyLock},
};

use crate::__bundled::codemirror_state::{
    ConfigurationError, EditError, EditorState, Extension, Facet, Range, RangeSet, StateField,
    Text,
    line_projection::{configured_editor_lines, editor_line_extension, uses_default_editor_lines},
};
use crate::__bundled::codemirror_view::MarkDecoration;

use super::{
    BracketConfig, BracketDirection, BracketMatch, bracket_near_with_units, editor_scan_units,
    match_in,
};

/// Native renderer for a single match in the current immutable editor state.
/// The host draws the resulting marks. The ranges must use document bytes.
pub type BracketMatchRender =
    Arc<dyn Fn(&BracketMatch, &EditorState) -> Vec<Range<MarkDecoration>> + Send + Sync>;

/// Optional inputs to [`bracket_matching`]. Explicit values for the same
/// option must agree. Callbacks agree only when they share an `Arc`.
#[derive(Clone, Default)]
pub struct BracketMatchingOptions {
    pub after_cursor: Option<bool>,
    pub brackets: Option<Arc<str>>,
    /// Maximum scan distance in UTF-16 units at logical chunk boundaries.
    /// Zero means the stock limit.
    pub max_scan_distance: Option<usize>,
    pub render_match: Option<BracketMatchRender>,
}

impl BracketMatchingOptions {
    /// Options for the match itself, without the renderer.
    pub fn config(&self) -> BracketConfig<'_> {
        BracketConfig {
            brackets: self.brackets.as_deref().unwrap_or(""),
            after_cursor: self.after_cursor.unwrap_or(true),
            max_scan_distance: self.max_scan_distance.unwrap_or(0),
        }
    }
}

type CombinedOptions = Result<BracketMatchingOptions, ConfigurationError>;
static OPTIONS: LazyLock<Facet<BracketMatchingOptions, CombinedOptions>> = LazyLock::new(|| {
    Facet::new(|inputs: &[&BracketMatchingOptions]| {
        let mut options = BracketMatchingOptions::default();
        for input in inputs {
            combine(
                &mut options.after_cursor,
                &input.after_cursor,
                PartialEq::eq,
            )?;
            combine(&mut options.brackets, &input.brackets, PartialEq::eq)?;
            combine(
                &mut options.max_scan_distance,
                &input.max_scan_distance,
                PartialEq::eq,
            )?;
            combine(&mut options.render_match, &input.render_match, Arc::ptr_eq)?;
        }
        Ok(options)
    })
});
static INSTALLED: LazyLock<StateField<BracketMatchingOptions>> = LazyLock::new(|| {
    StateField::new(
        |state| state.facet(&OPTIONS)?.as_ref().clone(),
        |_, update| update.state().facet(&OPTIONS)?.as_ref().clone(),
    )
});

/// The result of consulting a provider at one caret.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BracketMatchDecision {
    /// Consult the next provider, or use a plain scan if there is none.
    Defer,
    /// Use this result, even when there is no match.
    Handled(Option<BracketMatch>),
}

/// The installed options and projected text for one bracket matching query.
pub struct BracketMatchContext<'a> {
    config: BracketConfig<'a>,
    source: &'a Text,
    projection: Arc<Option<Text>>,
    logical_lines: bool,
}

impl<'a> BracketMatchContext<'a> {
    fn new(state: &'a EditorState, config: BracketConfig<'a>) -> Result<Self, ConfigurationError> {
        let context = state.context();
        Ok(Self {
            config,
            source: state.text(),
            projection: configured_editor_lines(&context)?,
            logical_lines: uses_default_editor_lines(&context)?,
        })
    }

    /// The combined options for this match query.
    pub fn config(&self) -> BracketConfig<'a> {
        self.config
    }

    fn lines(&self) -> &Text {
        self.projection.as_ref().as_ref().unwrap_or(self.source)
    }

    /// Scan in one direction using the configured line view and distance limit.
    /// `same_syntax` tests each bracket, including the starting bracket, at its
    /// original byte offset.
    pub fn scan(
        &self,
        pos: usize,
        direction: BracketDirection,
        same_syntax: impl Fn(usize) -> bool,
    ) -> Option<BracketMatch> {
        let lines = self.lines();
        match_in(
            lines,
            0..lines.len(),
            pos,
            direction,
            self.config,
            |_, at| same_syntax(at),
            |chunk| editor_scan_units(self.logical_lines, chunk),
        )
    }
}

type Provider = Arc<
    dyn Fn(&EditorState, &BracketMatchContext<'_>, usize) -> BracketMatchDecision + Send + Sync,
>;
static PROVIDERS: LazyLock<Facet<Provider, Vec<Provider>>> = LazyLock::new(Facet::collect);

/// Register a provider for state bracket matching. For each caret, providers
/// run in extension precedence order until one handles it. Match ranges must
/// use original document byte offsets. This does not install [`bracket_matching`].
pub fn bracket_match_provider(
    provider: impl Fn(&EditorState, &BracketMatchContext<'_>, usize) -> BracketMatchDecision
    + Send
    + Sync
    + 'static,
) -> Extension {
    PROVIDERS.of(Arc::new(provider))
}

fn combine<T: Clone>(
    target: &mut Option<T>,
    value: &Option<T>,
    equal: impl FnOnce(&T, &T) -> bool,
) -> Result<(), ConfigurationError> {
    if let Some(value) = value {
        if target
            .as_ref()
            .is_some_and(|previous| !equal(previous, value))
        {
            return Err(ConfigurationError::InvalidFieldData);
        }
        *target = Some(value.clone());
    }
    Ok(())
}

/// Install bracket matching for headless view hosts. Keep custom marks, scan
/// policy and matching separate from drawing, focus and IME lifecycle.
pub fn bracket_matching(options: BracketMatchingOptions) -> Extension {
    Extension::group([
        OPTIONS.of(options),
        INSTALLED.extension(),
        editor_line_extension(),
    ])
}

/// Return the combined options when bracket matching is installed.
pub fn bracket_matching_options(
    state: &EditorState,
) -> Result<Option<Arc<BracketMatchingOptions>>, ConfigurationError> {
    state.context().field(&INSTALLED)
}

/// Compute one result per qualifying caret in the installed configuration.
/// `same_syntax` compares the raw byte offsets of two bracket tokens.
pub fn configured_bracket_matches(
    state: &EditorState,
    same_syntax: impl Fn(usize, usize) -> bool,
) -> Result<Vec<BracketMatch>, EditError> {
    configured_bracket_matches_in(state, 0..state.text().len(), same_syntax)
}

/// Like [`configured_bracket_matches`], but skip carets outside the scope and
/// do not scan outside it. The scope and results use original document bytes.
pub fn configured_bracket_matches_in(
    state: &EditorState,
    scope: ByteRange<usize>,
    same_syntax: impl Fn(usize, usize) -> bool,
) -> Result<Vec<BracketMatch>, EditError> {
    if !state.text().is_valid_range(scope.clone()) {
        return Err(EditError::InvalidRange);
    }
    let Some(options) = bracket_matching_options(state)? else {
        return Ok(Vec::new());
    };
    matches(state, &options, scope, same_syntax)
}

fn matches(
    state: &EditorState,
    options: &BracketMatchingOptions,
    scope: ByteRange<usize>,
    same_syntax: impl Fn(usize, usize) -> bool,
) -> Result<Vec<BracketMatch>, EditError> {
    let context = BracketMatchContext::new(state, options.config())?;
    Ok(match_carets(state, &scope, |head| {
        plain_near(&context, scope.clone(), head, &same_syntax)
    }))
}

/// Compute one result per qualifying caret, consulting registered providers
/// before the plain scan.
pub fn state_bracket_matches(state: &EditorState) -> Result<Vec<BracketMatch>, EditError> {
    let Some(options) = bracket_matching_options(state)? else {
        return Ok(Vec::new());
    };
    state_matches(state, &options)
}

fn state_matches(
    state: &EditorState,
    options: &BracketMatchingOptions,
) -> Result<Vec<BracketMatch>, EditError> {
    let context = BracketMatchContext::new(state, options.config())?;
    let providers = state.context().facet(&PROVIDERS)?;
    let scope = 0..state.text().len();
    Ok(match_carets(state, &scope, |head| {
        for provider in providers.iter() {
            if let BracketMatchDecision::Handled(result) = provider(state, &context, head) {
                return result;
            }
        }
        plain_near(&context, scope.clone(), head, |_, _| true)
    }))
}

fn plain_near(
    context: &BracketMatchContext<'_>,
    scope: ByteRange<usize>,
    head: usize,
    same_syntax: impl Fn(usize, usize) -> bool,
) -> Option<BracketMatch> {
    bracket_near_with_units(
        context.lines(),
        scope,
        head,
        context.config(),
        same_syntax,
        |chunk| editor_scan_units(context.logical_lines, chunk),
    )
}

fn match_carets(
    state: &EditorState,
    scope: &ByteRange<usize>,
    near: impl Fn(usize) -> Option<BracketMatch>,
) -> Vec<BracketMatch> {
    state
        .selection()
        .ranges()
        .iter()
        .filter(|range| range.is_empty() && (scope.start..=scope.end).contains(&range.head()))
        .filter_map(|range| near(range.head()))
        .collect()
}

/// Build stock matching or nonmatching marks, or call the configured renderer
/// once per match. Use the supplied plain scan policy even with attached
/// syntax. Reject invalid callback ranges. Does not change the state.
pub fn bracket_match_decorations(
    state: &EditorState,
    same_syntax: impl Fn(usize, usize) -> bool,
) -> Result<RangeSet<MarkDecoration>, EditError> {
    let Some(options) = bracket_matching_options(state)? else {
        return Ok(RangeSet::empty());
    };
    let found = matches(state, &options, 0..state.text().len(), same_syntax)?;
    render_matches(state, &options, found)
}

/// Render state matches using the installed providers and renderer.
pub fn state_bracket_match_decorations(
    state: &EditorState,
) -> Result<RangeSet<MarkDecoration>, EditError> {
    let Some(options) = bracket_matching_options(state)? else {
        return Ok(RangeSet::empty());
    };
    let found = state_matches(state, &options)?;
    render_matches(state, &options, found)
}

fn render_matches(
    state: &EditorState,
    options: &BracketMatchingOptions,
    hits: Vec<BracketMatch>,
) -> Result<RangeSet<MarkDecoration>, EditError> {
    let mut marks = Vec::new();
    for found in hits {
        if let Some(render) = &options.render_match {
            marks.extend(render(&found, state));
        } else {
            let label = if found.matched {
                "cm-matchingBracket"
            } else {
                "cm-nonmatchingBracket"
            };
            let mark = MarkDecoration::new(label);
            marks.push(mark.clone().range(found.start)?);
            if let Some(end) = found.end {
                marks.push(mark.range(end)?);
            }
        }
    }
    if marks
        .iter()
        .any(|mark| mark.from >= mark.to || !state.text().is_valid_range(mark.from..mark.to))
    {
        return Err(EditError::InvalidRange);
    }
    RangeSet::of(marks, true).map_err(|_| EditError::InvalidRange)
}

#[cfg(test)]
mod tests {
    use crate::__bundled::codemirror_state::{
        ALLOW_MULTIPLE_SELECTIONS, EditorSelection, LINE_SEPARATOR, SelectionRange, Transaction,
    };

    use super::*;

    #[test]
    fn providers_claim_carets_independently_and_can_stop_without_a_match() {
        let mut state = EditorState::with_extensions(
            "(x) [y]",
            Extension::group([
                ALLOW_MULTIPLE_SELECTIONS.of(true),
                bracket_matching(BracketMatchingOptions::default()),
                bracket_match_provider(|_, _, head| {
                    if head == 0 {
                        BracketMatchDecision::Handled(None)
                    } else {
                        BracketMatchDecision::Defer
                    }
                }),
                bracket_match_provider(|_, _, head| {
                    assert_eq!(head, 4);
                    BracketMatchDecision::Defer
                }),
            ]),
        )
        .unwrap();
        let selection = EditorSelection::new(
            vec![SelectionRange::new(0, 0), SelectionRange::new(4, 4)],
            0,
        )
        .unwrap();
        state
            .update(Transaction::default().with_selection(selection))
            .unwrap();
        assert_eq!(
            state_bracket_matches(&state).unwrap(),
            [BracketMatch {
                start: 4..5,
                end: Some(6..7),
                matched: true,
            }]
        );
        assert_eq!(
            configured_bracket_matches(&state, |_, _| true)
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn provider_scan_uses_the_configured_line_view_and_distance() {
        for (source, limit, explicit_separator, expected) in [
            ("(\r)", 1, false, false),
            ("(\r)", 1, true, true),
            ("(\r\n)", 2, false, true),
            ("(\r\n)", 2, true, false),
        ] {
            let mut extensions = vec![
                bracket_matching(BracketMatchingOptions {
                    max_scan_distance: Some(limit),
                    ..BracketMatchingOptions::default()
                }),
                bracket_match_provider(|_, context, head| {
                    BracketMatchDecision::Handled(context.scan(
                        head,
                        BracketDirection::Forward,
                        |_| true,
                    ))
                }),
            ];
            if explicit_separator {
                extensions.push(LINE_SEPARATOR.of("\n".into()));
            }
            let state = EditorState::with_extensions(source, Extension::group(extensions)).unwrap();
            let hits = state_bracket_matches(&state).unwrap();
            assert_eq!(
                hits,
                configured_bracket_matches(&state, |_, _| true).unwrap()
            );
            assert_eq!(hits.len(), usize::from(expected));
            if expected {
                assert_eq!(
                    hits[0],
                    BracketMatch {
                        start: 0..1,
                        end: Some(source.len() - 1..source.len()),
                        matched: true,
                    }
                );
            }
        }
    }
}
