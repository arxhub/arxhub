use std::sync::atomic::{AtomicUsize, Ordering};

/// A host-assigned identity for a language and its parser options.
///
/// Use a key that includes your crate name to avoid collisions with other hosts.
/// The key is not a display name. Styles compare both the key and variant.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct LanguageId {
    key: &'static str,
    variant: u32,
}

impl LanguageId {
    pub const fn new(key: &'static str) -> Self {
        Self { key, variant: 0 }
    }

    /// Distinguish configurations that share the same language key.
    #[must_use]
    pub const fn with_variant(mut self, variant: u32) -> Self {
        self.variant = variant;
        self
    }
}

/// The identity of a configured syntax root, distinct from its name or grammar term.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct LanguageRootId(usize);

impl LanguageRootId {
    /// Allocate a distinct identity for a syntax root.
    pub fn fresh() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        Self(
            NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .expect("language root identities exhausted"),
        )
    }
}
