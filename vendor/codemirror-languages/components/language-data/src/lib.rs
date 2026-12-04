//! CodeMirror stock language catalog and shared loaders.

pub mod language_data {
    pub use crate::__bundled::codemirror_language_data::catalog::{CatalogLanguageExt, LANGUAGES, SupportLoad};
    pub use crate::__bundled::codemirror_languages::language_data::*;
}

mod catalog;
use language_data::*;
pub use language_data::*;
