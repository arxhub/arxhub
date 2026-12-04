use std::sync::LazyLock;

pub use crate::__bundled::codemirror_language::LanguageFacet;

use super::{NodeProp, NodeType};

/// Select the language data facet on a root node type. `None` disables the
/// root's data. Changing this property does not change the language handle's
/// own facet identity.
pub static LANGUAGE_DATA: LazyLock<NodeProp<Option<LanguageFacet>>> = LazyLock::new(NodeProp::new);

impl NodeType {
    pub fn data_facet(&self) -> Option<&LanguageFacet> {
        self.prop(&LANGUAGE_DATA).and_then(Option::as_ref)
    }
}
