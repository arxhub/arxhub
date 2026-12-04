//! Device-local hydration of synced LFS references.
use crate::{
    Result,
    folder::Client,
    lfs_format::{auto_download, parse_auto_download_limit, parse_pointer},
};
use arx_collaboration::Checkout;
use arx_foundation::{Location, PluginConfig};
use arx_relay::{LfsClient, LfsPointer, SpaceId, SpaceKey};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

const MAX_BYTES: &str = "max_auto_download_bytes";

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    body: FileStamp,
    receipt: FileStamp,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    bytes: u64,
    modified: SystemTime,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

impl FileStamp {
    fn new(meta: &Metadata) -> io::Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            bytes: meta.len(),
            modified: meta.modified()?,
            #[cfg(unix)]
            identity: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
        })
    }

    fn settled(self) -> bool {
        #[cfg(unix)]
        {
            // Some filesystems give two writes in the same clock tick identical
            // stamps. Reverify before the last change has aged past that tick.
            let (_, _, changed, _) = self.identity;
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .ok()
                .and_then(|now| i64::try_from(now.as_secs()).ok())
                .is_some_and(|now| now.saturating_sub(changed) > 2)
        }
        #[cfg(not(unix))]
        false
    }
}

pub struct LfsPolicy {
    config: PluginConfig,
    checked: CacheVerifier,
}

impl LfsPolicy {
    pub fn from_config(config: PluginConfig) -> Self {
        Self {
            config,
            checked: CacheVerifier::default(),
        }
    }

    pub fn max_bytes(&self) -> Result<u64> {
        let value = self.config.get(Location::Device, MAX_BYTES, 0_i64.into())?;
        value
            .as_integer()
            .and_then(|value| u64::try_from(value).ok())
            .or_else(|| parse_auto_download_limit(value.as_str()?).ok())
            .ok_or_else(|| "invalid device LFS download limit".into())
    }

    pub fn set(&self, bytes: u64) -> Result<()> {
        // TOML integers are signed. Preserve the numeric format for existing settings.
        let value = i64::try_from(bytes).map_or_else(|_| bytes.to_string().into(), Into::into);
        self.config.set(Location::Device, MAX_BYTES, value)?;
        Ok(())
    }

    pub fn hydrate(
        &self,
        client: &Client,
        workspace: &Checkout,
        cache_root: &Path,
    ) -> Result<usize> {
        let limit = self.max_bytes()?;
        if limit == 0 {
            return Ok(0);
        }

        let replica = workspace.replica();
        let mut missing = BTreeMap::new();
        for object in replica.objects()? {
            if object.format != "arxlfs" || !replica.formats().handles(&object.path) {
                continue;
            }
            let value = replica.file(&object.id)?;
            let pointer = parse_pointer(&value)?;
            if !auto_download(pointer.bytes(), limit) {
                continue;
            }
            let paths = CachePaths::for_pointer(cache_root, client.space, pointer)?;
            if self.checked.verify_cached(&paths, pointer)? {
                continue;
            }
            missing.insert(paths.body, pointer);
        }
        if missing.is_empty() {
            return Ok(0);
        }

        let snapshot = client.pull()?;
        let keys = client.id.open_keys(client.space, &snapshot)?;
        drop(snapshot);
        let lfs = LfsClient::new(&client.url, &client.id, client.space);
        let mut downloaded = 0;
        for pointer in missing.into_values() {
            let key = keys
                .iter()
                .find(|key| key.epoch() == pointer.epoch())
                .ok_or("no key for this attachment version")?;
            if hydrate_pointer(cache_root, client.space, pointer, &lfs, key)?.1 {
                downloaded += 1;
            }
        }
        Ok(downloaded)
    }
}

/// Avoids rereading unchanged cache files when polling availability.
#[derive(Default)]
pub struct CacheVerifier(Mutex<BTreeMap<PathBuf, Stamp>>);

impl CacheVerifier {
    pub fn cached_path(
        &self,
        cache_root: &Path,
        space: SpaceId,
        pointer: LfsPointer,
    ) -> Result<Option<PathBuf>> {
        let paths = CachePaths::for_pointer(cache_root, space, pointer)?;
        Ok(self.verify_cached(&paths, pointer)?.then_some(paths.body))
    }

    fn verify_cached(&self, paths: &CachePaths, pointer: LfsPointer) -> Result<bool> {
        let stamp = cache_stamp(paths, pointer)?;
        let mut checked = self
            .0
            .lock()
            .map_err(|_| "LFS cache verifier unavailable")?;
        if stamp.is_some_and(|stamp| stamp.body.settled() && stamp.receipt.settled())
            && checked.get(&paths.body) == stamp.as_ref()
        {
            return Ok(true);
        }
        checked.remove(&paths.body);
        let Some(stamp) = stamp else {
            return Ok(false);
        };
        verify(paths)?;
        if cache_stamp(paths, pointer)? != Some(stamp) {
            return Err("cached attachment changed during verification".into());
        }
        checked.insert(paths.body.clone(), stamp);
        Ok(true)
    }
}

/// Uploads a private staged copy. The same bytes back the verified local cache after the relay accepts them.
pub fn upload_reader(
    cache_root: &Path,
    space: SpaceId,
    client: &LfsClient<'_>,
    key: &SpaceKey,
    mut source: impl Read,
) -> Result<LfsPointer> {
    ensure_directory(cache_root, true)?;
    let dir = cache_root.join("hydrated");
    ensure_directory(&dir, true)?;
    let stage = tempfile::tempdir_in(&dir)?;
    let path = stage.path().join("body");
    {
        let mut output = File::create(&path)?;
        io::copy(&mut source, &mut output)?;
        output.sync_all()?;
    }
    let (pointer, _) = client.put_file(key, &path, None)?;
    let paths = CachePaths::for_pointer(cache_root, space, pointer)?;
    install(&path, &paths, pointer)?;
    Ok(pointer)
}

/// Hydrates the same verified body and reuses the same encrypted chunks for native clients.
/// The returned flag is true when this call installed the body.
pub fn hydrate_pointer(
    cache_root: &Path,
    space: SpaceId,
    pointer: LfsPointer,
    client: &LfsClient<'_>,
    key: &SpaceKey,
) -> Result<(PathBuf, bool)> {
    if let Some(path) = cached_path(cache_root, space, pointer)? {
        return Ok((path, false));
    }
    let paths = CachePaths::for_pointer(cache_root, space, pointer)?;
    ensure_directory(cache_root, true)?;
    let hydrated = cache_root.join("hydrated");
    ensure_directory(&hydrated, true)?;
    let chunks = cache_root.join("chunks");
    ensure_directory(&chunks, true)?;
    let stage = tempfile::tempdir_in(&hydrated)?;
    let body = stage.path().join("body");
    client.get_file(key, pointer, &body, None, &chunks)?;
    let installed = install(&body, &paths, pointer)?;
    Ok((paths.body, installed))
}

/// Finds and verifies a complete local body. Cache files are never replaced.
pub fn cached_path(
    cache_root: &Path,
    space: SpaceId,
    pointer: LfsPointer,
) -> Result<Option<PathBuf>> {
    let paths = CachePaths::for_pointer(cache_root, space, pointer)?;
    let Some(stamp) = cache_stamp(&paths, pointer)? else {
        return Ok(None);
    };
    verify(&paths)?;
    if cache_stamp(&paths, pointer)? != Some(stamp) {
        return Err("cached attachment changed during verification".into());
    }
    Ok(Some(paths.body))
}

/// Keeps a readable export path for the application. An existing copy is adopted
/// only if it matches the receipt for the verified body.
pub fn export_named(
    cache_root: &Path,
    space: SpaceId,
    pointer: LfsPointer,
    destination: &Path,
) -> Result<PathBuf> {
    let paths = CachePaths::for_pointer(cache_root, space, pointer)?;
    receipt_metadata(&paths)?;
    let expected = fs::read(&paths.receipt)?;
    let matches = |path: &Path| -> Result<bool> {
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.is_file() && meta.len() == pointer.bytes() => {
                Ok(digest(path)?.as_bytes() == expected)
            }
            Ok(_) => Ok(false),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.into()),
        }
    };
    let existing = || -> Result<PathBuf> {
        if matches(destination)? {
            return Ok(destination.to_path_buf());
        }
        cached_path(cache_root, space, pointer)?
            .ok_or_else(|| "cached attachment disappeared during export".into())
    };
    if destination.symlink_metadata().is_ok() {
        return existing();
    }
    let parent = destination
        .parent()
        .ok_or("attachment export needs a directory")?;
    fs::create_dir_all(parent)?;
    let mut pending = tempfile::NamedTempFile::new_in(parent)?;
    io::copy(&mut File::open(&paths.body)?, &mut pending)?;
    if !matches(pending.path())? {
        return Err("cached attachment changed during export".into());
    }
    pending.as_file().sync_all()?;
    match pending.persist_noclobber(destination) {
        Ok(_) => {
            #[cfg(unix)]
            File::open(parent)?.sync_all()?;
            Ok(destination.to_path_buf())
        }
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => existing(),
        Err(error) => Err(error.into()),
    }
}

struct CachePaths {
    body: PathBuf,
    receipt: PathBuf,
}

impl CachePaths {
    fn for_pointer(cache_root: &Path, space: SpaceId, pointer: LfsPointer) -> Result<Self> {
        let dir = cache_root.join("hydrated");
        ensure_directory(cache_root, false)?;
        ensure_directory(&dir, false)?;
        let mut hash = Sha256::new();
        hash.update(serde_json::to_vec(&space)?);
        hash.update([0]);
        hash.update(pointer.to_string().as_bytes());
        let name = format!("{:x}", hash.finalize());
        Ok(Self {
            body: dir.join(&name),
            receipt: dir.join(format!("{name}.sha256")),
        })
    }
}

fn cache_stamp(paths: &CachePaths, pointer: LfsPointer) -> Result<Option<Stamp>> {
    match fs::symlink_metadata(&paths.body) {
        Ok(meta) if meta.is_file() && meta.len() == pointer.bytes() => {
            let receipt = receipt_metadata(paths)?;
            Ok(Some(Stamp {
                body: FileStamp::new(&meta)?,
                receipt: FileStamp::new(&receipt)?,
            }))
        }
        Ok(_) => Err("invalid cached attachment; retained local data".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn receipt_metadata(paths: &CachePaths) -> Result<Metadata> {
    let meta = fs::symlink_metadata(&paths.receipt)?;
    if !meta.is_file() || meta.len() != 64 {
        return Err("invalid cached attachment receipt; retained local data".into());
    }
    Ok(meta)
}

fn verify(paths: &CachePaths) -> Result<()> {
    receipt_metadata(paths)?;
    let expected = fs::read(&paths.receipt)?;
    if digest(&paths.body)?.as_bytes() == expected {
        Ok(())
    } else {
        Err("cached attachment failed verification; retained local data".into())
    }
}

fn install(body: &Path, paths: &CachePaths, pointer: LfsPointer) -> Result<bool> {
    if fs::metadata(body)?.len() != pointer.bytes() {
        return Err("downloaded LFS size does not match reference".into());
    }
    if cache_stamp(paths, pointer)?.is_some() {
        verify(paths)?;
        return Ok(false);
    }
    let digest = digest(body)?;
    let parent = paths.body.parent().expect("cache file has parent");
    let mut receipt = tempfile::NamedTempFile::new_in(parent)?;
    receipt.write_all(digest.as_bytes())?;
    receipt.as_file().sync_all()?;
    match receipt.persist_noclobber(&paths.receipt) {
        Ok(_) => {}
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            receipt_metadata(paths)?;
            if fs::read(&paths.receipt)? != digest.as_bytes() {
                return Err("existing LFS receipt differs; retained local data".into());
            }
        }
        Err(error) => return Err(error.into()),
    }
    let staged = tempfile::TempPath::try_from_path(body)?;
    match staged.persist_noclobber(&paths.body) {
        Ok(()) => {
            #[cfg(unix)]
            File::open(parent)?.sync_all()?;
            Ok(true)
        }
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            if cache_stamp(paths, pointer)?.is_none() {
                return Err("cached attachment disappeared during installation".into());
            }
            verify(paths)?;
            Ok(false)
        }
        Err(error) => Err(error.into()),
    }
}

fn digest(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut bytes = vec![0; 64 * 1024];
    loop {
        let read = file.read(&mut bytes)?;
        if read == 0 {
            break;
        }
        hash.update(&bytes[..read]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn ensure_directory(path: &Path, create: bool) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err("expected a device-local LFS cache directory".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound && !create => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    ensure_directory(path, false)
                }
                Err(error) => Err(error.into()),
            }
        }
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arx_core::runtime::{Runtime, ServicePlugin};
    use arx_foundation::{Config, config_plugin, vfs_plugin};
    use arx_relay::Identity;

    fn policy_runtime(vault: &Path, device: &Path) -> Runtime {
        let policy = ServicePlugin::new("lfs-policy", |context| {
            let config = context.get::<Config>()?.for_plugin(context)?;
            context.publish(LfsPolicy::from_config(config))
        })
        .requires::<Config>()
        .provides::<LfsPolicy>();
        Runtime::launch(
            vec![policy, vfs_plugin(vault, device), config_plugin()],
            &["lfs-policy"],
        )
        .unwrap()
    }

    #[test]
    fn limits_are_device_local_and_default_to_manual() {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("vault");
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let left = policy_runtime(&vault, &a);
        let right = policy_runtime(&vault, &b);
        let left_policy = left.services().get::<LfsPolicy>().unwrap();
        let right_policy = right.services().get::<LfsPolicy>().unwrap();
        assert_eq!(left_policy.max_bytes().unwrap(), 0);
        left_policy.set(1_000_000).unwrap();
        assert_eq!(right_policy.max_bytes().unwrap(), 0);
        right_policy.set(1_000_000_000).unwrap();
        assert_eq!(left_policy.max_bytes().unwrap(), 1_000_000);
        assert_eq!(right_policy.max_bytes().unwrap(), 1_000_000_000);
        assert_eq!(
            policy_runtime(&vault, &b)
                .services()
                .get::<LfsPolicy>()
                .unwrap()
                .max_bytes()
                .unwrap(),
            1_000_000_000
        );
        right_policy.set(u64::MAX).unwrap();
        assert_eq!(right_policy.max_bytes().unwrap(), u64::MAX);
    }

    #[test]
    fn cached_content_is_verified_and_existing_user_bytes_stay_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let id = Identity::generate().unwrap();
        let space = SpaceId::generate(id.member()).unwrap();
        let pointer: LfsPointer = format!("arx-lfs-v1:{}:1:4", "11".repeat(32))
            .parse()
            .unwrap();
        let paths = CachePaths::for_pointer(dir.path(), space, pointer).unwrap();
        let downloaded = dir.path().join("transfer");
        fs::write(&downloaded, b"good").unwrap();
        assert_eq!(cached_path(dir.path(), space, pointer).unwrap(), None);
        ensure_directory(&dir.path().join("hydrated"), true).unwrap();
        assert!(install(&downloaded, &paths, pointer).unwrap());
        let verifier = CacheVerifier::default();
        assert_eq!(
            verifier.cached_path(dir.path(), space, pointer).unwrap(),
            Some(paths.body.clone())
        );
        assert_eq!(
            cached_path(dir.path(), space, pointer).unwrap(),
            Some(paths.body.clone())
        );
        assert!(!downloaded.exists());
        fs::write(&paths.body, b"user").unwrap();
        fs::write(&downloaded, b"good").unwrap();
        assert!(cached_path(dir.path(), space, pointer).is_err());
        assert!(verifier.cached_path(dir.path(), space, pointer).is_err());
        assert!(install(&downloaded, &paths, pointer).is_err());
        assert_eq!(fs::read(paths.body).unwrap(), b"user");
    }

    #[test]
    fn legacy_exports_are_only_adopted_when_they_match_verified_content() {
        let dir = tempfile::tempdir().unwrap();
        let owner = Identity::generate().unwrap();
        let space = SpaceId::generate(owner.member()).unwrap();
        let pointer = format!("arx-lfs-v1:{}:1:4", "11".repeat(32))
            .parse()
            .unwrap();
        let paths = CachePaths::for_pointer(dir.path(), space, pointer).unwrap();
        ensure_directory(&dir.path().join("hydrated"), true).unwrap();
        let stage = dir.path().join("stage");
        fs::write(&stage, b"good").unwrap();
        assert!(install(&stage, &paths, pointer).unwrap());

        let legacy = dir.path().join("attachments/example");
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        fs::write(&legacy, b"fake").unwrap();
        assert_eq!(
            export_named(dir.path(), space, pointer, &legacy).unwrap(),
            paths.body
        );
        assert_eq!(fs::read(&legacy).unwrap(), b"fake");

        let valid = dir.path().join("attachments/valid");
        assert_eq!(
            export_named(dir.path(), space, pointer, &valid).unwrap(),
            valid
        );
        assert_eq!(fs::read(valid).unwrap(), b"good");
        fs::write(&legacy, b"good").unwrap();
        assert_eq!(
            export_named(dir.path(), space, pointer, &legacy).unwrap(),
            legacy
        );
    }
}
