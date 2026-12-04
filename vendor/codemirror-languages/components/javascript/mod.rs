//! Shared runtime for the pinned `@lezer/javascript` 1.5.7 grammar.

use std::{borrow::Cow, sync::LazyLock};

use crate::__bundled::codemirror_syntax::{GrammarSpec, Parser, SerializedTables, Specialization, Specializer};

mod specialize;
mod tables;
mod tokens;

#[doc(hidden)]
pub use specialize::identifier;
#[doc(hidden)]
pub use tables::{STATEMENTS, TS_TERMS};

static NAMES: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| tables::NODE_NAMES.split(' ').collect());

/// Get the visible node name for a term in this grammar.
pub fn node_name(term: u16) -> Option<&'static str> {
    NAMES.get(usize::from(term)).copied()
}

/// Build the parser with independent TypeScript and JSX switches.
/// Set `expression` to parse a single expression instead of a script.
pub fn parser(typescript: bool, jsx: bool, expression: bool) -> Parser {
    let top_rule = if expression {
        tables::SINGLE_EXPRESSION
    } else {
        tables::TOP_RULE
    };
    let token_data = if typescript {
        Cow::Borrowed(tables::TS_TOKEN_DATA)
    } else {
        let mut patched = tables::TS_TOKEN_DATA.to_owned();
        patched.replace_range(tables::JS_DFA_PATCH_RANGE, tables::JS_DFA_PATCH);
        Cow::Owned(patched)
    };
    let specializer = |term, table: &[(&str, u16)]| {
        let entries: Vec<_> = table
            .iter()
            .filter_map(|&(text, entry)| {
                let term = entry >> 1;
                (typescript || !tables::TS_TERMS.contains(&term)).then_some((
                    text,
                    if entry & 1 == 0 {
                        Specialization::Replace(term)
                    } else {
                        Specialization::Extend(term)
                    },
                ))
            })
            .collect();
        Specializer::context_free(term, &entries)
    };
    Parser::deserialize_with_hooks(
        GrammarSpec {
            tables: SerializedTables {
                version: 14,
                states: tables::STATES,
                state_data: tables::STATE_DATA,
                goto: tables::GOTO,
                token_data: &token_data,
            },
            node_names: tables::NODE_NAMES,
            max_term: tables::MAX_TERM,
            repeat_node_count: tables::REPEAT_NODE_COUNT,
            tokenizers: &tokens::tokenizers(jsx),
            top_rule,
            token_prec: tables::TOKEN_PREC,
        },
        &[
            specializer(328, specialize::IDENTIFIER),
            specializer(344, specialize::WORD),
            specializer(95, specialize::LESS_THAN),
        ],
    )
    .and_then(|parser| parser.with_dynamic_precedence(tables::DYNAMIC_PRECEDENCE))
    .expect("valid tables for the pinned JavaScript grammar")
    .with_deterministic_context_tracker(tokens::track_newline())
}
