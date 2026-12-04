#[path = "autocomplete/src/lib.rs"]
pub(crate) mod codemirror_autocomplete;
#[path = "commands/src/lib.rs"]
pub(crate) mod codemirror_commands;
#[path = "history/src/lib.rs"]
pub(crate) mod codemirror_history;
#[path = "language/src/lib.rs"]
pub(crate) mod codemirror_language;
#[path = "language-data/src/lib.rs"]
pub(crate) mod codemirror_language_data;
#[path = "languages/src/lib.rs"]
pub(crate) mod codemirror_languages;
#[path = "legacy-modes/src/lib.rs"]
pub(crate) mod codemirror_legacy_modes;
#[path = "lint/src/lib.rs"]
pub(crate) mod codemirror_lint;
#[path = "state/src/lib.rs"]
pub(crate) mod codemirror_state;
#[path = "stream-parser/src/lib.rs"]
pub(crate) mod codemirror_stream_parser;
#[path = "view/src/lib.rs"]
pub(crate) mod codemirror_view;
pub(crate) mod codemirror_syntax {
    pub use arx_lezer::*;
    pub use super::javascript;
}
pub mod javascript;
