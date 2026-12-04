use std::sync::LazyLock;

use crate::__bundled::codemirror_state::{AnnotationType, Transaction};

static ISOLATION: LazyLock<AnnotationType<HistoryIsolation>> = LazyLock::new(AnnotationType::new);

/// Keep an edit separate from older edits, later edits, or both.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HistoryIsolation {
    Before,
    After,
    Full,
}

impl Transaction {
    pub fn isolate_history(self, isolation: HistoryIsolation) -> Self {
        self.with_annotation(Self::history_isolation_annotation().of(isolation))
    }

    pub fn history_isolation(&self) -> Option<HistoryIsolation> {
        self.annotation(Self::history_isolation_annotation())
            .copied()
    }

    /// Return the annotation type used to isolate a transaction in history.
    pub fn history_isolation_annotation() -> &'static AnnotationType<HistoryIsolation> {
        &ISOLATION
    }
}
