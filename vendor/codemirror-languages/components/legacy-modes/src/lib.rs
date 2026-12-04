//! Legacy modes and factories for CodeMirror stream tokenization.

use crate::__bundled::codemirror_language as language;
use crate::__bundled::codemirror_state::CommentTokens;
use crate::__bundled::codemirror_stream_parser::stream_parser;

pub mod legacy_modes;
pub use legacy_modes::LegacyMode;
