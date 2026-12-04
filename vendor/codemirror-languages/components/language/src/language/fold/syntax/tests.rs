use crate::__bundled::codemirror_state::{Precedence, Text};

use super::*;

fn state(extensions: impl IntoIterator<Item = Extension>) -> EditorState {
    EditorState::create_from_text(Text::new("é\r\nx\ry"), None, Extension::group(extensions))
        .unwrap()
}

#[test]
fn current_attachment_resolves_before_wrappers_even_without_a_fold() {
    let state = state([
        syntax_fold_attachment(|_, _, _| AttachedFold::Defer).with_precedence(Precedence::Highest),
        syntax_fold_attachment(|_, _, _| AttachedFold::Fold(2..6)),
        syntax_fold_attachment(|_, _, _| AttachedFold::NoFold).with_precedence(Precedence::High),
        syntax_fold_fallback(|_, _, _| panic!("attachment resolved the query"))
            .with_precedence(Precedence::Highest),
    ]);
    assert_eq!(foldable_in_state(&state, 0, 2), None);
    assert_eq!(foldable(&state, 0, 2, |_, _, _| Some(2..7)), Some(2..7));
}

#[test]
fn wrapper_precedence_is_independent_of_defaults() {
    let state = state([
        syntax_fold_default(|_, _, _| Some(2..5)).with_precedence(Precedence::Highest),
        syntax_fold_fallback(|_, _, _| Some(2..6)).with_precedence(Precedence::Lowest),
        syntax_fold_fallback(|_, _, _| Some(2..7)),
        syntax_fold_fallback(|_, _, _| None).with_precedence(Precedence::High),
        syntax_fold_attachment(|_, _, _| AttachedFold::Defer),
    ]);
    assert_eq!(foldable_in_state(&state, 0, 2), Some(2..7));
}

#[test]
fn invalid_raw_byte_ranges_stop_without_trying_other_providers() {
    let state = state([
        fold_service(|state, start, end| {
            assert_eq!(state.text().as_str(), "é\r\nx\ry");
            assert_eq!((start, end), (0, 2));
            Some(1..7)
        }),
        syntax_fold_attachment(|_, _, _| panic!("service resolved the query")),
    ]);
    assert_eq!(foldable_in_state(&state, 0, 1), None);
    assert_eq!(foldable_in_state(&state, 0, 2), None);
}
