//! Headless completion, snippets, and bracket pairs for CodeMirror editors.

use crate::__bundled::codemirror_state::*;
use crate::__bundled::codemirror_view::view;

pub mod autocomplete;
pub use autocomplete::*;
