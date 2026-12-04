//! Shared client-side protocol for native checkouts and online browser sessions.
#[cfg(target_arch = "wasm32")]
pub mod browser_lock;
#[cfg(not(target_arch = "wasm32"))]
pub mod folder;
pub mod legacy;
#[cfg(not(target_arch = "wasm32"))]
pub mod lfs;
pub mod lfs_format;
#[cfg(not(target_arch = "wasm32"))]
pub mod lfs_policy;
#[cfg(feature = "search")]
pub mod search;
#[cfg(not(target_arch = "wasm32"))]
pub mod siyuan;
#[cfg(target_arch = "wasm32")]
pub mod web;

use arx_collaboration::{FormatRegistry, Replica};
use arx_relay::{Identity, SignedRequest, Snapshot, SpaceId, SpaceKey, decrypt_change};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Apply a Budget command to the ledger owned by this replica. A retried command
/// which reports no change adds no repository revision.
#[cfg(feature = "budget")]
pub fn update_ledger(
    replica: &mut Replica,
    ledger_id: &str,
    edit: impl FnOnce(&mut arx_budget::Ledger) -> arx_budget::Result<bool>,
) -> Result<bool> {
    let mut ledger = arx_budget::Ledger::load_file(&replica.file(ledger_id)?)?;
    let changed = edit(&mut ledger)?;
    if changed {
        replica.apply_external(ledger_id, &ledger.save_file())?;
    }
    Ok(changed)
}

pub struct RemoteSpace {
    pub replica: Replica,
    key: SpaceKey,
}

impl RemoteSpace {
    pub fn open(identity: &Identity, space: SpaceId, snapshot: &Snapshot) -> Result<Self> {
        Self::open_with_formats(identity, space, snapshot, FormatRegistry::builtins())
    }

    pub fn open_with_formats(
        identity: &Identity,
        space: SpaceId,
        snapshot: &Snapshot,
        formats: FormatRegistry,
    ) -> Result<Self> {
        let mut keys = identity.open_keys(space, snapshot)?;
        let mut replica = Replica::with_formats(formats);
        for change in &snapshot.changes {
            if let Some(key) = keys.iter().find(|k| k.epoch() == change.epoch()) {
                replica.absorb(&decrypt_change(space, key, change)?)?;
            }
        }
        let key = keys.pop().ok_or("space has no current key")?;
        Ok(Self { replica, key })
    }

    /// Merge the remote replica into local first so its heads belong to this history.
    pub fn pending(
        &mut self,
        local: &mut Replica,
        identity: &Identity,
        space: SpaceId,
    ) -> Result<Vec<SignedRequest>> {
        local.merge(&mut self.replica)?;
        let changes = local.changes_since(&self.replica.heads());
        changes
            .iter()
            .map(|bytes| Ok(identity.push(space, &self.key, bytes)?))
            .collect()
    }
}
