use std::sync::Arc;

use crate::__bundled::codemirror_state::{EditorState, Extension, Facet, LanguageData, extension::FacetId};

type Entries = Facet<Arc<LanguageData>, Vec<Arc<LanguageData>>>;

/// Typed metadata for a language root. Clones refer to the same installed
/// entries. Two definitions with equal defaults still have distinct identities.
#[derive(Clone)]
pub struct LanguageFacet {
    facet: Arc<Entries>,
    base: Option<Arc<LanguageData>>,
}

impl LanguageFacet {
    /// Define a facet with optional defaults after its installed entries.
    pub fn new(base: Option<LanguageData>) -> Self {
        let base = base.map(Arc::new);
        let defaults = base.clone();
        let facet = Arc::new(Facet::new(move |entries: &[&Arc<LanguageData>]| {
            entries
                .iter()
                .copied()
                .chain(defaults.iter())
                .cloned()
                .collect()
        }));
        Self { facet, base }
    }

    /// Install a data entry at the extension's precedence.
    pub fn of(&self, data: LanguageData) -> Extension {
        self.facet.of(Arc::new(data))
    }

    /// Return the default entry, if set.
    pub fn base(&self) -> Option<&Arc<LanguageData>> {
        self.base.as_ref()
    }

    /// Return the identity shared by this facet and its clones.
    pub fn id(&self) -> FacetId {
        self.facet.id()
    }

    /// Read installed entries in precedence order, followed by the default.
    pub fn read(&self, state: &EditorState) -> Vec<Arc<LanguageData>> {
        state
            .context()
            .facet(&self.facet)
            .expect("typed language data")
            .as_ref()
            .clone()
    }
}

impl PartialEq for LanguageFacet {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.facet, &other.facet)
    }
}

impl Eq for LanguageFacet {}

impl From<&LanguageFacet> for FacetId {
    fn from(facet: &LanguageFacet) -> Self {
        facet.id()
    }
}
