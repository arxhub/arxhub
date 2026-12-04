//! Undo and redo for accepted editor transactions.

use crate::__bundled::codemirror_state::*;

pub mod history;
pub use crate::__bundled::codemirror_state::HistoryIsolation;
pub use history::*;
