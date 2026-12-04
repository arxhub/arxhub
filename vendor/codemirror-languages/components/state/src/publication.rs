use std::{any::Any, fmt, sync::Arc};

use crate::__bundled::codemirror_state::{ChangeDesc, EditError, EditorState, StateContext};

/// An immutable extension result published without a text transaction.
///
/// Text edits invalidate publications. On configuration changes, each
/// publication decides whether it still belongs to the active extension.
pub trait StatePublication: Any + fmt::Debug + Send + Sync {
    fn retain(&self, start: &StateContext<'_>, next: &StateContext<'_>) -> bool;
}

impl EditorState {
    /// Read the result stored for a publication type in this snapshot.
    pub fn publication<P: StatePublication>(&self) -> Option<&P> {
        self.publications
            .iter()
            .find_map(|value| (value.as_ref() as &dyn Any).downcast_ref())
    }

    /// Bootstrap a result without another field evaluation or notification.
    /// Use this on a new consumer or after an accepted transaction.
    pub fn seed_publication<P: StatePublication>(&mut self, publication: P) {
        if let Some(old) = self
            .publications
            .iter_mut()
            .find(|value| (value.as_ref() as &dyn Any).is::<P>())
        {
            *old = Arc::new(publication);
        } else {
            self.publications.push(Arc::new(publication));
        }
    }

    /// Commit a result after fields accept an empty, non-history update.
    /// A rejected update leaves both the fields and the old publication intact.
    pub fn publish<P: StatePublication>(
        &mut self,
        publication: P,
    ) -> Result<ChangeDesc, EditError> {
        let changes = self.refresh_publication_fields()?;
        self.seed_publication(publication);
        Ok(changes)
    }

    /// Whether this snapshot has any published extension result.
    pub fn has_publications(&self) -> bool {
        !self.publications.is_empty()
    }
}
