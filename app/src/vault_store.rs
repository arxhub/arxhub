use crate::{Result, storage::Store};
use arx_collaboration::{ChangeHash, FormatRegistry, Replica};
use arx_relay::{Identity, SpaceId};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const PREFIX: &str = "arxhub.vault.v1.";

#[derive(Serialize, Deserialize)]
struct Record {
    space: SpaceId,
    name: String,
    replica: String,
    #[serde(default)]
    assets: BTreeMap<String, String>,
}

pub struct LocalVault {
    space: SpaceId,
    pub name: String,
    pub replica: Replica,
    pub assets: BTreeMap<String, String>,
    version: Option<[u8; 32]>,
    saved_heads: Vec<ChangeHash>,
    pub dirty: bool,
    pub dirty_objects: std::collections::BTreeSet<String>,
}

impl LocalVault {
    pub fn new(name: &str, formats: FormatRegistry) -> Result<Self> {
        let name = name.trim();
        if name.is_empty() {
            return Err(arx_i18n::tr!("Enter a vault name").into());
        }
        Ok(Self {
            space: SpaceId::generate(Identity::generate()?.member())?,
            name: name.into(),
            replica: Replica::with_formats(formats),
            assets: BTreeMap::new(),
            version: None,
            saved_heads: vec![],
            dirty: true,
            dirty_objects: Default::default(),
        })
    }

    pub fn id(&self) -> String {
        self.space.address()
    }

    pub fn load_all(store: &Store, formats: &FormatRegistry) -> Result<BTreeMap<String, Self>> {
        let mut vaults = BTreeMap::new();
        for key in keys(store)? {
            let Some(bytes) = read(store, &key)? else {
                continue;
            };
            let record: Record = serde_json::from_slice(&bytes)?;
            let id = record.space.address();
            if record
                .assets
                .values()
                .any(|digest| digest.len() != 64 || !digest.bytes().all(|c| c.is_ascii_hexdigit()))
            {
                return Err(arx_i18n::tr!("Invalid attachment address").into());
            }
            if key != format!("{PREFIX}{id}") {
                return Err(
                    arx_i18n::tr!("Vault identifier does not match the device record").into(),
                );
            }
            let mut replica =
                Replica::load_with_formats(&STANDARD.decode(record.replica)?, formats.clone())?;
            vaults.insert(
                id,
                Self {
                    space: record.space,
                    name: record.name,
                    saved_heads: replica.heads(),
                    replica,
                    assets: record.assets,
                    version: Some(Sha256::digest(bytes).into()),
                    dirty: false,
                    dirty_objects: Default::default(),
                },
            );
        }
        Ok(vaults)
    }

    pub fn save(&mut self, store: &Store) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        let bytes = self.replica.save();
        self.persist(store, bytes)?;
        self.saved_heads = self.replica.heads();
        self.dirty_objects.clear();
        self.dirty = false;
        Ok(())
    }

    pub fn commit_action<T>(
        &mut self,
        store: &Store,
        edit: impl FnOnce(&mut Replica) -> Result<T>,
    ) -> Result<T> {
        let mut branch = self.replica.fork_at(&self.saved_heads)?;
        let result = edit(&mut branch)?;
        self.persist(store, branch.save())?;
        self.saved_heads = branch.heads();
        self.replica.merge_local_edit(&mut branch)?;
        Ok(result)
    }

    fn persist(&mut self, store: &Store, replica: Vec<u8>) -> Result<()> {
        let key = format!("{PREFIX}{}", self.id());
        let record = Record {
            space: self.space,
            name: self.name.clone(),
            assets: self.assets.clone(),
            replica: STANDARD.encode(replica),
        };
        let bytes = serde_json::to_vec(&record)?;
        #[cfg(not(target_arch = "wasm32"))]
        let _lock = {
            let dir = store.dir.join("vaults");
            std::fs::create_dir_all(&dir)?;
            let file = std::fs::File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .open(dir.join("catalog.lock"))?;
            crate::storage::lock_file(&file, true)?;
            file
        };
        let current = read(store, &key)?.map(|current| <[u8; 32]>::from(Sha256::digest(current)));
        if current != self.version {
            return Err(arx_i18n::tr!("Vault changed in another window. Reopen it.").into());
        }
        write(store, &key, &bytes)?;
        self.version = Some(Sha256::digest(bytes).into());
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn keys(store: &Store) -> Result<Vec<String>> {
    let dir = match std::fs::read_dir(store.dir.join("vaults")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        other => other?,
    };
    let mut keys = vec![];
    for entry in dir {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(PREFIX) && entry.file_type()?.is_file() {
            keys.push(name);
        }
    }
    Ok(keys)
}

#[cfg(not(target_arch = "wasm32"))]
fn read(store: &Store, key: &str) -> Result<Option<Vec<u8>>> {
    match std::fs::read(store.dir.join("vaults").join(key)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        result => Ok(Some(result?)),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn write(store: &Store, key: &str, bytes: &[u8]) -> Result<()> {
    crate::storage::write_atomic(&store.dir.join("vaults"), key, bytes)?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn keys(store: &Store) -> Result<Vec<String>> {
    let storage = store.browser()?;
    let mut keys = vec![];
    for i in 0..storage
        .length()
        .map_err(|_| arx_i18n::tr!("Browser storage unavailable"))?
    {
        if let Some(key) = storage
            .key(i)
            .map_err(|_| arx_i18n::tr!("Could not get record name"))?
            && key.starts_with(PREFIX)
        {
            keys.push(key);
        }
    }
    Ok(keys)
}
#[cfg(target_arch = "wasm32")]
fn read(store: &Store, key: &str) -> Result<Option<Vec<u8>>> {
    Ok(store
        .browser()?
        .get_item(key)
        .map_err(|_| arx_i18n::tr!("Could not open vault"))?
        .map(String::into_bytes))
}
#[cfg(target_arch = "wasm32")]
fn write(store: &Store, key: &str, bytes: &[u8]) -> Result<()> {
    store
        .browser()?
        .set_item(key, std::str::from_utf8(bytes)?)
        .map_err(|_| arx_i18n::tr!("Could not write vault. Check free space.").into())
}

impl LocalVault {
    pub fn import(
        &mut self,
        store: &Store,
        plan: &arx_siyuan::ImportPlan,
    ) -> Result<arx_siyuan::ApplyReport> {
        let mut next = LocalVault {
            space: self.space,
            name: self.name.clone(),
            replica: self.replica.fork(),
            assets: self.assets.clone(),
            version: self.version,
            saved_heads: self.saved_heads.clone(),
            dirty: true,
            dirty_objects: Default::default(),
        };
        let report = plan.apply(&mut next.replica)?;
        for asset in &plan.assets {
            next.assets.insert(asset.path.clone(), asset.sha256.clone());
        }
        next.save(store)?;
        self.replica.merge(&mut next.replica)?;
        self.assets = next.assets;
        self.version = next.version;
        self.saved_heads = next.saved_heads;
        self.dirty_objects.clear();
        self.dirty = false;
        Ok(report)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    #[test]
    fn separate_vaults_roundtrip_and_reject_a_stale_writer() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let store = Store {
            dir: temp.path().into(),
        };
        let formats = FormatRegistry::builtins();
        let mut first = LocalVault::new("Личное", formats.clone())?;
        let mut second = LocalVault::new("Работа", formats.clone())?;
        let raw = include_bytes!("../../editor/fixtures/Заметка.arx");
        let a = first.replica.create("Inbox/Заметка.arx", raw)?;
        let b = second.replica.create("Inbox/Заметка.arx", raw)?;
        first.save(&store)?;
        second.save(&store)?;
        let mut loaded = LocalVault::load_all(&store, &formats)?;
        assert_eq!(loaded.len(), 2);
        let mut other = loaded.remove(&first.id()).unwrap();
        other.replica.rename(&a, "Личное.arx")?;
        other.dirty = true;
        other.save(&store)?;
        first.replica.rename(&a, "Устаревший файл.arx")?;
        first.dirty = true;
        assert!(first.save(&store).is_err());
        assert_eq!(
            LocalVault::load_all(&store, &formats)?[&first.id()]
                .replica
                .object(&a)?
                .path,
            "Личное.arx"
        );
        assert_eq!(
            loaded[&second.id()].replica.object(&b)?.path,
            "Inbox/Заметка.arx"
        );
        Ok(())
    }
}
