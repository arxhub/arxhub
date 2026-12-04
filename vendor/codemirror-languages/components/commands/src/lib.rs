//! Editing commands and key bindings.

use crate::__bundled::codemirror_state::*;
use crate::__bundled::codemirror_view::view;

mod language {
    pub use crate::__bundled::codemirror_language::indent_service::{IndentStyle, style as indent_style};
    pub use crate::__bundled::codemirror_language::*;
    pub use crate::__bundled::codemirror_state::line_projection;
}

pub mod commands;
pub use commands::*;
