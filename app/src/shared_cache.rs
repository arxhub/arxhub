use crate::{Result, storage::Store};
use arx_collaboration::{FormatRegistry, Replica};
use arx_relay::{Identity, SpaceId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub struct SharedCache {
    store: Store,
    id: String,
    #[cfg(not(target_arch = "wasm32"))]
    _lock: std::fs::File,
    #[cfg(target_arch = "wasm32")]
    _lock: arx_space::browser_lock::BrowserLock,
}

#[derive(Serialize, Deserialize)]
struct SavedReplica {
    replica: Vec<u8>,
    delivered: BTreeSet<String>,
}

impl SharedCache {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(store: Store, relay: &str, space: SpaceId, identity: &Identity) -> Result<Self> {
        let id = cache_id(relay, space, identity)?;
        let _lock = {
            use std::fs;
            fs::create_dir_all(&store.dir)?;
            let lock = fs::File::options()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(store.dir.join(format!("{id}.lock")))?;
            crate::storage::lock_file(&lock, false)?;
            lock
        };
        Ok(Self { store, id, _lock })
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn new(
        store: Store,
        relay: &str,
        space: SpaceId,
        identity: &Identity,
    ) -> Result<Self> {
        let id = cache_id(relay, space, identity)?;
        let lock = arx_space::browser_lock::try_exclusive_lock(&id).await?;
        Ok(Self {
            store,
            id,
            _lock: lock,
        })
    }

    pub fn load(&self, formats: FormatRegistry) -> Result<Option<(Replica, BTreeSet<String>)>> {
        self.read()?
            .map(|raw| -> Result<_> {
                let saved: SavedReplica = serde_json::from_slice(&raw)?;
                Ok((
                    Replica::load_with_formats(&saved.replica, formats)?,
                    saved.delivered,
                ))
            })
            .transpose()
    }

    pub fn save(&self, replica: &mut Replica, delivered: &BTreeSet<String>) -> Result<()> {
        let data = serde_json::to_vec(&SavedReplica {
            replica: replica.save(),
            delivered: delivered.clone(),
        })?;
        self.write(&data)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read(&self) -> Result<Option<Vec<u8>>> {
        match std::fs::read(self.store.dir.join(&self.id)) {
            Ok(data) => Ok(Some(data)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn write(&self, data: &[u8]) -> Result<()> {
        use std::{fs, io::Write};
        fs::create_dir_all(&self.store.dir)?;
        let mut pending = tempfile::NamedTempFile::new_in(&self.store.dir)?;
        pending.write_all(data)?;
        pending.as_file().sync_all()?;
        pending.persist(self.store.dir.join(&self.id))?;
        #[cfg(unix)]
        fs::File::open(&self.store.dir)?.sync_all()?;
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    fn read(&self) -> Result<Option<Vec<u8>>> {
        Ok(self
            .store
            .browser()?
            .get_item(&self.id)
            .map_err(|_| arx_i18n::tr!("Could not read local copies of shared documents"))?
            .map(String::into_bytes))
    }

    #[cfg(target_arch = "wasm32")]
    fn write(&self, data: &[u8]) -> Result<()> {
        self.store
            .browser()?
            .set_item(&self.id, std::str::from_utf8(data)?)
            .map_err(|_| arx_i18n::tr!("Could not save a local copy of shared documents"))?;
        Ok(())
    }
}

fn cache_id(relay: &str, space: SpaceId, identity: &Identity) -> Result<String> {
    let public = serde_json::to_vec(&(relay, space, identity.member()))?;
    Ok(format!("arxhub.shared-v1-{:x}", Sha256::digest(public)))
}

#[cfg(target_arch = "wasm32")]
pub fn guard_browser_exit(undelivered: bool) {
    use wasm_bindgen::{JsCast, closure::Closure};
    thread_local! {
        static GUARD: Closure<dyn FnMut(web_sys::BeforeUnloadEvent)> =
            Closure::new(|event: web_sys::BeforeUnloadEvent| {
                event.prevent_default();
                event.set_return_value("");
            });
    }
    if let Some(window) = web_sys::window() {
        GUARD.with(|guard| {
            window.set_onbeforeunload(undelivered.then(|| guard.as_ref().unchecked_ref()));
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn guard_browser_exit(_: bool) {}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn pending_change_reopens_and_another_profile_has_its_own_cache() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store {
            dir: dir.path().into(),
        };
        let owner = Identity::generate()?;
        let peer = Identity::generate()?;
        let space = SpaceId::generate(owner.member())?;
        let relay = "http://127.0.0.1:4178/commands";
        let cache = SharedCache::new(store.clone(), relay, space, &owner)?;
        assert!(SharedCache::new(store.clone(), relay, space, &owner).is_err());
        let mut replica = Replica::new();
        let id = replica.create(
            "Заметка.arx",
            include_bytes!("../../editor/fixtures/Заметка.arx"),
        )?;
        let delivered = BTreeSet::from([replica.history()[0].id.to_string()]);
        replica.edit_paragraph(&id, 0, "Офлайн")?;
        cache.save(&mut replica, &delivered)?;
        drop(cache);

        let (mut saved, saved_delivered) = SharedCache::new(store.clone(), relay, space, &owner)?
            .load(FormatRegistry::builtins())?
            .expect("saved replica");
        assert_eq!(saved.paragraphs(&id)?[0].1, "Офлайн");
        assert_eq!(saved_delivered, delivered);
        assert_eq!(saved.history().len() - delivered.len(), 1);
        assert!(
            SharedCache::new(store, relay, space, &peer)?
                .load(FormatRegistry::builtins())?
                .is_none()
        );
        Ok(())
    }
}
