//! Native CodeMirror language catalog used by ArxSource.
#[rustfmt::skip]
#[allow(dead_code, unused_imports)]
#[path = "components/mod.rs"]
mod __bundled;
pub use __bundled::codemirror_language::TagModifier;
pub use __bundled::codemirror_language::highlight::parent_tag;
pub use __bundled::codemirror_language_data::language_data::{
    LANGUAGES, LanguageDescription, NativeLanguage,
};
pub use __bundled::codemirror_state::Text;
