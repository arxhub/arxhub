//! Imports the original local demo envelope without touching enrolled spaces.
use crate::Result;
use arx_collaboration::{Kind, Replica};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const LEGACY_STORAGE_KEY: &str = "arxhub.slint-demo.v1";
pub const LOCAL_STORAGE_KEY: &str = "arxhub.local-workspace.v1";
pub const LOCAL_WORKSPACE_LOCK: &str = LOCAL_STORAGE_KEY;
pub const LEGACY_FILE: &str = "workspace.json";
pub const LOCAL_FILE: &str = "workspace-replica.v1.json";

const NOTE_PATH: &str = "Заметка.arx";
const WORKBOOK_PATH: &str = "План.arxs";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedNote {
    /// The original envelope stored only the file bytes. Preserve identities on subsequent saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_ids: Option<(String, String)>,
    pub note: String,
    pub workbook: String,
    pub sheets_enabled: bool,
}

pub struct LocalWorkspace {
    pub replica: Replica,
    pub note_id: String,
    pub workbook_id: String,
    pub sheets_enabled: bool,
    legacy_digest: [u8; 32],
    persisted: Option<[u8; 32]>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    version: u8,
    note_id: String,
    workbook_id: String,
    sheets_enabled: bool,
    legacy_digest: [u8; 32],
    replica: Vec<u8>,
}

impl LocalWorkspace {
    pub fn import(raw: &str) -> Result<Self> {
        let saved: SavedNote = serde_json::from_str(raw)?;
        let mut replica = Replica::new();
        let (note_id, workbook_id) = match &saved.object_ids {
            Some((note, book)) => (
                replica.restore_object(note, NOTE_PATH, saved.note.as_bytes())?,
                replica.restore_object(book, WORKBOOK_PATH, saved.workbook.as_bytes())?,
            ),
            None => (
                replica.create(NOTE_PATH, saved.note.as_bytes())?,
                replica.create(WORKBOOK_PATH, saved.workbook.as_bytes())?,
            ),
        };
        replica.link(&note_id, &workbook_id)?;
        let mut pending = Self {
            replica,
            note_id,
            workbook_id,
            sheets_enabled: saved.sheets_enabled,
            legacy_digest: digest(raw.as_bytes()),
            persisted: None,
        };
        let mut reloaded = Self::decode(&pending.encode()?)?;
        reloaded.verify_import(&saved)?;
        reloaded.persisted = None;
        Ok(reloaded)
    }

    pub fn encode(&mut self) -> Result<Vec<u8>> {
        self.validate()?;
        Ok(serde_json::to_vec(&Snapshot {
            version: 1,
            note_id: self.note_id.clone(),
            workbook_id: self.workbook_id.clone(),
            sheets_enabled: self.sheets_enabled,
            legacy_digest: self.legacy_digest,
            replica: self.replica.save(),
        })?)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let snapshot: Snapshot = serde_json::from_slice(bytes)?;
        if snapshot.version != 1 {
            return Err("unsupported local workspace snapshot version".into());
        }
        let workspace = Self {
            replica: Replica::load(&snapshot.replica)?,
            note_id: snapshot.note_id,
            workbook_id: snapshot.workbook_id,
            sheets_enabled: snapshot.sheets_enabled,
            legacy_digest: snapshot.legacy_digest,
            persisted: Some(digest(bytes)),
        };
        workspace.validate()?;
        Ok(workspace)
    }

    fn validate(&self) -> Result<()> {
        if self.replica.open_note(&self.note_id)?.is_none()
            || self.replica.object(&self.workbook_id)?.kind != Kind::Arxs
            || !self
                .replica
                .links(&self.note_id)?
                .contains(&self.workbook_id)
        {
            return Err("local snapshot is missing the imported objects or their link".into());
        }
        self.replica.file(&self.note_id)?;
        self.replica.file(&self.workbook_id)?;
        Ok(())
    }

    fn verify_import(&self, saved: &SavedNote) -> Result<()> {
        for (id, original) in [
            (&self.note_id, &saved.note),
            (&self.workbook_id, &saved.workbook),
        ] {
            let input: Value = serde_json::from_str(original)?;
            let projected: Value = serde_json::from_slice(&self.replica.file(id)?)?;
            if input != projected {
                return Err(
                    "legacy file projection changed during import; original retained".into(),
                );
            }
        }
        if self.sheets_enabled != saved.sheets_enabled {
            return Err("the Sheets setting changed during import".into());
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn save_dir(&mut self, dir: impl AsRef<std::path::Path>) -> Result<()> {
        let bytes = self.encode()?;
        let expected = self
            .persisted
            .ok_or("local workspace is not open from committed storage")?;
        let (dir, _lock) = locked_dir(dir.as_ref())?;
        let destination = dir.join(LOCAL_FILE);
        let source = dir.join(LEGACY_FILE);
        let verify_expected = || {
            validate_save(
                expected,
                self.legacy_digest,
                optional_bytes(&destination)?.as_deref(),
                optional_bytes(&source)?.as_deref(),
            )
        };
        verify_expected()?;
        let (pending, verified) = stage(&dir, &bytes)?;
        verify_expected()?;
        pending.persist(destination)?;
        sync_directory(&dir)?;
        self.persisted = verified.persisted;
        Ok(())
    }

    /// The caller holds `LOCAL_WORKSPACE_LOCK` and completes this write synchronously.
    #[cfg(target_arch = "wasm32")]
    pub fn save_browser_locked(&mut self) -> Result<()> {
        let bytes = self.encode()?;
        let expected = self
            .persisted
            .ok_or("local workspace is not open from committed storage")?;
        self.persisted = Some(write_browser_snapshot(bytes, expected, self.legacy_digest)?);
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn save_browser(&mut self) -> Result<()> {
        let bytes = self.encode()?;
        let expected = self
            .persisted
            .ok_or("local workspace is not open from committed storage")?;
        let legacy = self.legacy_digest;
        let stored = crate::browser_lock::with_exclusive_lock(LOCAL_WORKSPACE_LOCK, move || {
            write_browser_snapshot(bytes, expected, legacy)
        })
        .await??;
        self.persisted = Some(stored);
        Ok(())
    }

    fn check_legacy(&self, bytes: Option<&[u8]>) -> Result<()> {
        validate_source(self.legacy_digest, bytes)
    }
}

fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn validate_source(original: [u8; 32], bytes: Option<&[u8]>) -> Result<()> {
    if bytes.is_some_and(|bytes| digest(bytes) != original) {
        return Err("legacy source changed after migration; both workspaces were retained".into());
    }
    Ok(())
}

fn validate_save(
    expected: [u8; 32],
    legacy: [u8; 32],
    snapshot: Option<&[u8]>,
    source: Option<&[u8]>,
) -> Result<()> {
    if snapshot.map(digest) != Some(expected) {
        return Err("local workspace changed since opening; reopen before saving".into());
    }
    validate_source(legacy, source)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_dir(dir: impl AsRef<std::path::Path>) -> Result<Option<LocalWorkspace>> {
    let (dir, _lock) = locked_dir(dir.as_ref())?;
    read_committed_dir(&dir)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn migrate_dir(dir: impl AsRef<std::path::Path>) -> Result<Option<LocalWorkspace>> {
    let (dir, _lock) = locked_dir(dir.as_ref())?;
    if let Some(workspace) = read_committed_dir(&dir)? {
        return Ok(Some(workspace));
    }
    let source = dir.join(LEGACY_FILE);
    let Some(legacy) = optional_bytes(&source)? else {
        return Ok(None);
    };
    let mut workspace = LocalWorkspace::import(std::str::from_utf8(&legacy)?)?;
    let (pending, verified) = stage(&dir, &workspace.encode()?)?;
    verified.verify_import(&serde_json::from_slice(&legacy)?)?;
    if optional_bytes(&source)?.as_deref() != Some(legacy.as_slice()) {
        return Err("legacy source changed during migration; retry with the current source".into());
    }
    pending.persist_noclobber(dir.join(LOCAL_FILE))?;
    sync_directory(&dir)?;
    Ok(Some(verified))
}

#[cfg(not(target_arch = "wasm32"))]
fn read_committed_dir(dir: &std::path::Path) -> Result<Option<LocalWorkspace>> {
    let Some(bytes) = optional_bytes(&dir.join(LOCAL_FILE))? else {
        return Ok(None);
    };
    let workspace = LocalWorkspace::decode(&bytes)?;
    workspace.check_legacy(optional_bytes(&dir.join(LEGACY_FILE))?.as_deref())?;
    Ok(Some(workspace))
}

#[cfg(not(target_arch = "wasm32"))]
fn locked_dir(path: &std::path::Path) -> Result<(std::path::PathBuf, std::fs::File)> {
    use fs4::fs_std::FileExt;
    use std::fs;
    fs::create_dir_all(path)?;
    let dir = path.canonicalize()?;
    let lock_path = dir.join("workspace.lock");
    regular_or_missing(&lock_path)?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock_path)?;
    FileExt::lock_exclusive(&lock)?;
    Ok((dir, lock))
}

#[cfg(not(target_arch = "wasm32"))]
fn stage(dir: &std::path::Path, bytes: &[u8]) -> Result<(tempfile::NamedTempFile, LocalWorkspace)> {
    use std::io::{Read, Seek, Write};
    let mut pending = tempfile::NamedTempFile::new_in(dir)?;
    pending.write_all(bytes)?;
    pending.as_file().sync_all()?;
    pending.rewind()?;
    let mut verified = Vec::new();
    pending.read_to_end(&mut verified)?;
    if verified != bytes {
        return Err("local workspace staging digest mismatch".into());
    }
    Ok((pending, LocalWorkspace::decode(&verified)?))
}

#[cfg(not(target_arch = "wasm32"))]
fn sync_directory(dir: &std::path::Path) -> Result<()> {
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Imports once under an origin-wide lock, re-reading both keys inside the critical section.
#[cfg(target_arch = "wasm32")]
pub async fn migrate_browser() -> Result<Option<LocalWorkspace>> {
    crate::browser_lock::with_exclusive_lock(LOCAL_WORKSPACE_LOCK, || {
        let storage = browser_storage()?;
        let read = |key| storage.get_item(key).map_err(browser_storage_error);
        let destination = read(LOCAL_STORAGE_KEY)?;
        let legacy = read(LEGACY_STORAGE_KEY)?;
        if let Some(bytes) = destination {
            let workspace = LocalWorkspace::decode(bytes.as_bytes())?;
            workspace.check_legacy(legacy.as_deref().map(str::as_bytes))?;
            return Ok(Some(workspace));
        }
        let Some(raw) = legacy else { return Ok(None) };
        let mut workspace = LocalWorkspace::import(&raw)?;
        let encoded = String::from_utf8(workspace.encode()?)?;
        let verified = LocalWorkspace::decode(encoded.as_bytes())?;
        verified.verify_import(&serde_json::from_str(&raw)?)?;
        if read(LEGACY_STORAGE_KEY)?.as_deref() != Some(raw.as_str())
            || read(LOCAL_STORAGE_KEY)?.is_some()
        {
            return Err(
                "local workspace changed during migration; retry with the current source".into(),
            );
        }
        storage
            .set_item(LOCAL_STORAGE_KEY, &encoded)
            .map_err(browser_storage_error)?;
        Ok(Some(verified))
    })
    .await?
}

/// Reopens a committed browser workspace without importing legacy data.
#[cfg(target_arch = "wasm32")]
pub fn load_browser() -> Result<Option<LocalWorkspace>> {
    let storage = browser_storage()?;
    let Some(bytes) = storage
        .get_item(LOCAL_STORAGE_KEY)
        .map_err(browser_storage_error)?
    else {
        return Ok(None);
    };
    let workspace = LocalWorkspace::decode(bytes.as_bytes())?;
    let original = storage
        .get_item(LEGACY_STORAGE_KEY)
        .map_err(browser_storage_error)?;
    workspace.check_legacy(original.as_deref().map(str::as_bytes))?;
    Ok(Some(workspace))
}

#[cfg(target_arch = "wasm32")]
fn write_browser_snapshot(
    bytes: Vec<u8>,
    expected: [u8; 32],
    legacy: [u8; 32],
) -> Result<[u8; 32]> {
    let storage = browser_storage()?;
    let current = storage
        .get_item(LOCAL_STORAGE_KEY)
        .map_err(browser_storage_error)?;
    let source = storage
        .get_item(LEGACY_STORAGE_KEY)
        .map_err(browser_storage_error)?;
    validate_save(
        expected,
        legacy,
        current.as_deref().map(str::as_bytes),
        source.as_deref().map(str::as_bytes),
    )?;
    LocalWorkspace::decode(&bytes)?;
    let stored = digest(&bytes);
    storage
        .set_item(LOCAL_STORAGE_KEY, &String::from_utf8(bytes)?)
        .map_err(browser_storage_error)?;
    Ok(stored)
}

#[cfg(target_arch = "wasm32")]
fn browser_storage() -> Result<web_sys::Storage> {
    Ok(web_sys::window()
        .ok_or("browser window is unavailable")?
        .local_storage()
        .map_err(browser_storage_error)?
        .ok_or("browser local storage is unavailable")?)
}

#[cfg(target_arch = "wasm32")]
fn browser_storage_error(error: wasm_bindgen::JsValue) -> std::io::Error {
    std::io::Error::other(format!("browser local storage: {error:?}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn optional_bytes(path: &std::path::Path) -> Result<Option<Vec<u8>>> {
    use std::{fs, io::ErrorKind};
    regular_or_missing(path)?;
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn regular_or_missing(path: &std::path::Path) -> Result<()> {
    use std::{fs, io::ErrorKind};
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(()),
        Ok(_) => Err(format!(
            "expected a regular local workspace file at {}",
            path.display()
        )
        .into()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}
