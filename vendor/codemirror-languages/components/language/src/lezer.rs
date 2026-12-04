//! Configured syntax rows and trees for native language services.

mod language_facet;
mod node_props;
mod style_tags;
mod tree;

pub use language_facet::{LANGUAGE_DATA, LanguageFacet};
pub use node_props::*;
pub use style_tags::*;
pub use tree::{SyntaxNode, SyntaxTree};
