//! Indentation services and edits independent of any parser.

use std::{
    borrow::Cow,
    collections::HashMap,
    num::NonZeroUsize,
    ops::Range,
    sync::{Arc, LazyLock},
};

use crate::__bundled::codemirror_state::{
    Change, ChangeSet, EditError, EditorState, Extension, Facet, Text,
    line_projection::{command_line_projection, keeps_separate_breaks},
};

use crate::__bundled::codemirror_language::{IndentContext, IndentOptions, StreamSettings};

/// The repeated whitespace character that forms one indentation unit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IndentStyle {
    character: char,
    count: NonZeroUsize,
}

impl Default for IndentStyle {
    fn default() -> Self {
        Self {
            character: ' ',
            count: NonZeroUsize::new(2).unwrap(),
        }
    }
}

impl IndentStyle {
    /// Accept a nonempty string that repeats one ECMAScript whitespace character.
    pub fn parse(unit: &str) -> Result<Self, EditError> {
        let mut chars = unit.chars();
        let character = chars
            .next()
            .filter(|&ch| is_space(ch))
            .ok_or(EditError::InvalidRange)?;
        let count = unit.len() / character.len_utf8();
        if !chars.all(|ch| ch == character) {
            return Err(EditError::InvalidRange);
        }
        Ok(Self {
            character,
            count: NonZeroUsize::new(count).unwrap(),
        })
    }

    /// The width of one indentation unit. Tabs use the editor's tab stop width.
    pub fn width(self, tab_size: NonZeroUsize) -> usize {
        if self.character == '\t' {
            self.count.get().saturating_mul(tab_size.get())
        } else {
            self.count.get()
        }
    }

    /// Build text from column zero. A tab style uses spaces for a final partial tab.
    pub fn at_column(self, tab_size: NonZeroUsize, column: usize) -> String {
        if self.character == '\t' {
            let tabs = tab_size.get();
            ["\t".repeat(column / tabs), " ".repeat(column % tabs)].concat()
        } else {
            self.character.to_string().repeat(column)
        }
    }
}

/// The first indentation style in extension precedence order wins.
pub static INDENT_UNIT: LazyLock<Facet<IndentStyle, IndentStyle>> = LazyLock::new(|| {
    Facet::define(
        |inputs: &[&IndentStyle]| {
            inputs
                .first()
                .map_or_else(IndentStyle::default, |style| **style)
        },
        |options| options.compare(PartialEq::eq),
    )
});

/// A service can defer, supply a column, or stop without a column. In the
/// last case, a command can inherit indentation from the previous line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IndentDecision {
    Defer,
    Inherit,
    Column(usize),
}

type Provider = Arc<dyn Fn(&EditorState, &IndentContext<'_>) -> IndentDecision + Send + Sync>;
static SERVICES: LazyLock<Facet<Provider, Vec<Provider>>> = LazyLock::new(Facet::collect);
static SYNTAX_FALLBACKS: LazyLock<Facet<Provider, Vec<Provider>>> = LazyLock::new(Facet::collect);

/// Register an indentation service. Services run before the current syntax rule.
pub fn indent_service(
    provider: impl Fn(&EditorState, &IndentContext<'_>) -> IndentDecision + Send + Sync + 'static,
) -> Extension {
    SERVICES.of(Arc::new(provider))
}

/// Register a service to run only when no current syntax rule applies.
pub fn syntax_indent_fallback(
    provider: impl Fn(&EditorState, &IndentContext<'_>) -> IndentDecision + Send + Sync + 'static,
) -> Extension {
    SYNTAX_FALLBACKS.of(Arc::new(provider))
}

/// Check for regular services. Do not count syntax fallback services.
pub fn has_indent_services(state: &EditorState) -> Result<bool, EditError> {
    Ok(!state.context().facet(&SERVICES)?.is_empty())
}

pub fn get_indent_unit(state: &EditorState) -> usize {
    style(state).width(state.tab_size())
}

pub fn indent_string(state: &EditorState, columns: usize) -> String {
    style(state).at_column(state.tab_size(), columns)
}

pub fn style(state: &EditorState) -> IndentStyle {
    *state
        .context()
        .facet(&INDENT_UNIT)
        .expect("typed indentation facet")
}

/// Supplies syntax rules for the current editor document.
pub trait IndentSource {
    /// Optional logical line view. It must retain source byte offsets and
    /// replace only lone CR with LF, as in `codemirror_state::line_projection`.
    fn projected_lines(&self) -> Option<&Text> {
        None
    }

    /// Return `Defer` if no current syntax applies. A rule that applies but
    /// gives no column returns `Inherit`. `options` are the original query
    /// options, before the context checks the simulated break position.
    fn indentation(
        &self,
        state: &EditorState,
        context: &IndentContext<'_>,
        options: IndentOptions<'_>,
    ) -> IndentDecision;

    /// Supply a column if neither current syntax nor fallback services apply.
    fn fallback_indentation(
        &self,
        _state: &EditorState,
        _context: &IndentContext<'_>,
    ) -> Option<usize> {
        None
    }
}

/// The regular services of one state, for callers that build their own context.
pub struct IndentServices<'a> {
    state: &'a EditorState,
    providers: Arc<Vec<Provider>>,
}

impl<'a> IndentServices<'a> {
    pub fn new(state: &'a EditorState) -> Result<Self, EditError> {
        Ok(Self {
            state,
            providers: state.context().facet(&SERVICES)?,
        })
    }

    /// Run the services in precedence order. Call syntax only if all defer.
    pub fn with_syntax(
        &self,
        context: &IndentContext<'_>,
        syntax: impl FnOnce() -> Option<usize>,
    ) -> Option<usize> {
        indent_with_services(self.state, &self.providers, context, syntax)
    }
}

/// Get indentation at a byte position. Use the command line view if present,
/// then the source's line view, then the editor text.
pub fn get_indentation(
    state: &EditorState,
    position: usize,
    options: IndentOptions<'_>,
    source: Option<&dyn IndentSource>,
) -> Result<Option<usize>, EditError> {
    Indenter::new(state, source)?.at(position, options)
}

/// Create changes for every logical line touched by the inclusive endpoints.
/// Later queries see the indentation computed for earlier replacements. A
/// whitespace-only line is cleared only if its query produced a column.
/// Do not apply a projected edit that joins separate line breaks.
pub fn indent_range(
    state: &EditorState,
    range: Range<usize>,
    source: Option<&dyn IndentSource>,
) -> Result<ChangeSet, EditError> {
    if !state.text().is_valid_range(range.clone()) {
        return Err(EditError::InvalidRange);
    }
    let indenter = Indenter::new(state, source)?;
    let text = indenter.lines.as_ref();
    let first = text.line_at(range.start).unwrap().number;
    let last = text.line_at(range.end).unwrap().number;
    let style = style(state);
    let mut updated = HashMap::new();
    let mut changes = Vec::new();
    for number in first..=last {
        let line = text.line(number).unwrap();
        let start = line.range.start;
        let lookup = |start| updated.get(&start).copied();
        let options = IndentOptions {
            override_indentation: Some(&lookup),
            ..IndentOptions::default()
        };
        let Some(column) = indenter.at(start, options)? else {
            continue;
        };
        let current = line.text.len() - line.text.trim_start_matches(is_space).len();
        let column = if current == line.text.len() {
            0
        } else {
            column
        };
        let desired = style.at_column(indenter.settings.tab_size, column);
        if line.text[..current] != desired {
            changes.push(Change::new(start..start + current, desired));
            updated.insert(start, column);
        }
    }
    let changes = ChangeSet::new(changes)?;
    if !std::ptr::eq(text, state.text()) && !keeps_separate_breaks(state.text().as_str(), &changes)
    {
        return Ok(ChangeSet::default());
    }
    Ok(changes)
}

struct Indenter<'a> {
    state: &'a EditorState,
    lines: Cow<'a, Text>,
    source: Option<&'a dyn IndentSource>,
    settings: StreamSettings,
    services: IndentServices<'a>,
    syntax_fallbacks: Arc<Vec<Provider>>,
}

impl<'a> Indenter<'a> {
    fn new(
        state: &'a EditorState,
        source: Option<&'a dyn IndentSource>,
    ) -> Result<Self, EditError> {
        let lines = match command_line_projection(state) {
            Some(lines) => Cow::Owned(lines),
            None => Cow::Borrowed(
                source
                    .and_then(IndentSource::projected_lines)
                    .unwrap_or(state.text()),
            ),
        };
        Ok(Self {
            state,
            lines,
            source,
            settings: StreamSettings {
                tab_size: state.tab_size(),
                indent_unit: get_indent_unit(state),
            },
            services: IndentServices::new(state)?,
            syntax_fallbacks: state.context().facet(&SYNTAX_FALLBACKS)?,
        })
    }

    fn at(&self, position: usize, options: IndentOptions<'_>) -> Result<Option<usize>, EditError> {
        let context = IndentContext::new(&self.lines, position, self.settings, options)
            .ok_or(EditError::InvalidRange)?;
        Ok(self.services.with_syntax(&context, || {
            match self.source.map_or(IndentDecision::Defer, |source| {
                source.indentation(self.state, &context, options)
            }) {
                IndentDecision::Column(column) => Some(column),
                IndentDecision::Inherit => None,
                IndentDecision::Defer => {
                    indent_with_services(self.state, &self.syntax_fallbacks, &context, || {
                        self.source
                            .and_then(|source| source.fallback_indentation(self.state, &context))
                            .or_else(|| (position == 0).then_some(0))
                    })
                }
            }
        }))
    }
}

fn indent_with_services(
    state: &EditorState,
    services: &[Provider],
    context: &IndentContext<'_>,
    syntax: impl FnOnce() -> Option<usize>,
) -> Option<usize> {
    for service in services {
        match service(state, context) {
            IndentDecision::Defer => {}
            IndentDecision::Inherit => return None,
            IndentDecision::Column(column) => return Some(column),
        }
    }
    syntax()
}

fn is_space(ch: char) -> bool {
    ch == '\u{feff}' || ch.is_whitespace() && ch != '\u{85}'
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Source(IndentDecision);

    impl IndentSource for Source {
        fn indentation(
            &self,
            _state: &EditorState,
            _context: &IndentContext<'_>,
            _options: IndentOptions<'_>,
        ) -> IndentDecision {
            self.0
        }

        fn fallback_indentation(
            &self,
            _state: &EditorState,
            _context: &IndentContext<'_>,
        ) -> Option<usize> {
            Some(6)
        }
    }

    #[test]
    fn only_absent_syntax_runs_fallbacks() {
        let state = EditorState::with_extensions(
            "x",
            syntax_indent_fallback(|_, _| IndentDecision::Column(4)),
        )
        .unwrap();
        let options = IndentOptions::default();
        for (decision, expected) in [
            (IndentDecision::Column(2), Some(2)),
            (IndentDecision::Inherit, None),
            (IndentDecision::Defer, Some(4)),
        ] {
            assert_eq!(
                get_indentation(&state, 0, options, Some(&Source(decision))),
                Ok(expected)
            );
        }
        let state = EditorState::new("x");
        assert_eq!(
            get_indentation(&state, 0, options, Some(&Source(IndentDecision::Defer))),
            Ok(Some(6))
        );
        assert_eq!(get_indentation(&state, 0, options, None), Ok(Some(0)));
    }

    #[test]
    fn range_uses_command_lines_without_syntax() {
        use crate::__bundled::codemirror_state::line_projection::editor_line_extension;

        let state = EditorState::with_extensions(
            "first\rsecond",
            Extension::group([
                editor_line_extension(),
                indent_service(|_, context| {
                    if context.position() == 0 {
                        IndentDecision::Inherit
                    } else {
                        IndentDecision::Column(context.unit())
                    }
                }),
            ]),
        )
        .unwrap();
        let changes = indent_range(&state, 0..state.text().len(), None).unwrap();
        assert_eq!(changes.changes().collect::<Vec<_>>(), [(&(6..6), "  ")]);
    }
}
