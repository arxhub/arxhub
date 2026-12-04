//! Bundled CodeMirror grammars and their native editor services.

use crate::__bundled::codemirror_autocomplete::autocomplete;
use crate::__bundled::codemirror_commands::commands;
use crate::__bundled::codemirror_legacy_modes::legacy_modes;
use crate::__bundled::codemirror_lint::lint;
use crate::__bundled::codemirror_state::*;
use crate::__bundled::codemirror_stream_parser::stream_parser;
use crate::__bundled::codemirror_view::view;

pub mod language;
pub mod language_data;
