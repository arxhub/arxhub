use crate::{Error, FormatRegistry, Object, Replica, Result, registry::extension, validate_path};
use automerge::ChangeHash;
use fs4::fs_std::FileExt;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

type Projection = (Object, Option<Base>, Vec<u8>);

const META: &str = ".arxhub";
const MAX_FILE: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub path: String,
    pub reason: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Base {
    path: String,
    bytes: Vec<u8>,
    heads: Vec<ChangeHash>,
}

#[derive(PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    version: u8,
    replica: Vec<u8>,
    baseline: BTreeMap<String, Base>,
}

#[derive(Serialize, Deserialize)]
struct Pending {
    object: String,
    before: Option<Base>,
    after: Base,
}

pub struct Checkout {
    root: PathBuf,
    replica: Replica,
    baseline: BTreeMap<String, Base>,
    cached: Option<Saved>,
    _lock: File,
}

impl Checkout {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::open_with_formats(path, FormatRegistry::builtins())
    }

    pub fn open_with_formats(path: impl AsRef<Path>, formats: FormatRegistry) -> Result<Self> {
        fs::create_dir_all(path.as_ref())?;
        let root = path.as_ref().canonicalize()?;
        let meta = root.join(META);
        ensure_directory(&meta)?;
        let lock_path = meta.join("checkout.lock");
        ensure_regular_or_missing(&lock_path)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock_path)?;
        if !lock.try_lock_exclusive()? {
            return Err(Error::invalid("working folder is already in use"));
        }
        let state_path = meta.join("checkout.json");
        ensure_regular_or_missing(&state_path)?;
        let cached = match fs::read(state_path) {
            Ok(raw) => {
                let saved: Saved = serde_json::from_slice(&raw)?;
                if saved.version != 1 {
                    return Err(Error::invalid("unsupported checkout state"));
                }
                Some(saved)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let mut checkout = Self {
            root,
            replica: match &cached {
                Some(saved) => Replica::load_with_formats(&saved.replica, formats)?,
                None => Replica::with_formats(formats),
            },
            baseline: cached
                .as_ref()
                .map(|saved| saved.baseline.clone())
                .unwrap_or_default(),
            cached,
            _lock: lock,
        };
        checkout.recover_pending()?;
        Ok(checkout)
    }

    pub fn replica(&self) -> &Replica {
        &self.replica
    }

    pub fn replica_mut(&mut self) -> &mut Replica {
        &mut self.replica
    }

    pub fn save(&mut self) -> Result<()> {
        let saved = Saved {
            version: 1,
            replica: self.replica.save(),
            baseline: self.baseline.clone(),
        };
        if self.cached.as_ref() != Some(&saved) {
            self.write_metadata("checkout.json", &saved)?;
            self.cached = Some(saved);
        }
        Ok(())
    }

    pub fn reconcile(&mut self) -> Result<Vec<Conflict>> {
        self.recover_pending()?;
        let mut actual = BTreeMap::new();
        let mut conflicts = Vec::new();
        scan(
            &self.root,
            "",
            self.replica.formats(),
            &mut actual,
            &mut conflicts,
        )?;
        let original: Vec<_> = self
            .baseline
            .iter()
            .filter(|(_, base)| self.replica.formats().handles(&base.path))
            .map(|(id, base)| (id.clone(), base.clone()))
            .collect();
        let mut unmatched: BTreeSet<_> = actual.keys().cloned().collect();
        let mut missing = Vec::new();
        for (id, base) in original {
            if let Some(bytes) = actual.get(&base.path) {
                unmatched.remove(&base.path);
                if bytes != &base.bytes {
                    if self.replica.file(&id).is_ok_and(|projected| {
                        self.replica.equivalent(&base.path, &projected, bytes)
                    }) {
                        // A completed file replacement can survive a crash before its baseline does.
                        self.baseline.insert(
                            id,
                            Base {
                                path: base.path,
                                bytes: bytes.clone(),
                                heads: self.replica.heads(),
                            },
                        );
                        continue;
                    }
                    let mut branch = self.replica.fork_at(&base.heads)?;
                    match branch.apply_external(&id, bytes) {
                        Ok(()) => {
                            let heads = branch.heads();
                            self.replica.merge(&mut branch)?;
                            self.baseline.insert(
                                id,
                                Base {
                                    path: base.path,
                                    bytes: bytes.clone(),
                                    heads,
                                },
                            );
                        }
                        Err(error) => conflict(&mut conflicts, &base.path, error),
                    }
                }
            } else {
                missing.push((id, base));
            }
        }

        let mut unresolved = false;
        for (id, base) in &missing {
            let peers = missing
                .iter()
                .filter(|(_, other)| {
                    other.bytes == base.bytes && extension(&other.path) == extension(&base.path)
                })
                .count();
            let candidates: Vec<_> = unmatched
                .iter()
                .filter(|path| {
                    extension(path) == extension(&base.path)
                        && actual.get(*path) == Some(&base.bytes)
                })
                .cloned()
                .collect();
            if peers == 1
                && let [new_path] = &candidates[..]
            {
                let mut branch = self.replica.fork_at(&base.heads)?;
                match branch.rename(id, new_path) {
                    Ok(()) => {
                        let heads = branch.heads();
                        self.replica.merge(&mut branch)?;
                        self.baseline.insert(
                            id.clone(),
                            Base {
                                path: new_path.clone(),
                                bytes: base.bytes.clone(),
                                heads,
                            },
                        );
                        unmatched.remove(new_path);
                    }
                    Err(error) => {
                        unresolved = true;
                        conflict(&mut conflicts, new_path, error);
                    }
                }
            } else {
                unresolved = true;
                conflict(
                    &mut conflicts,
                    &base.path,
                    "removed or renamed with ambiguous identity; both versions were retained",
                );
            }
        }
        let mut imported = Vec::new();
        for path in unmatched {
            if unresolved {
                conflict(
                    &mut conflicts,
                    &path,
                    "unclaimed file may belong to a renamed object",
                );
                continue;
            }
            match self.replica.create(&path, &actual[&path]) {
                Ok(id) => imported.push((id, path)),
                Err(error) => conflict(&mut conflicts, &path, error),
            }
        }
        self.bind_references()?;
        let heads = self.replica.heads();
        for (id, path) in imported {
            self.baseline.insert(
                id,
                Base {
                    bytes: actual[&path].clone(),
                    path,
                    heads: heads.clone(),
                },
            );
        }
        self.save()?;
        Ok(conflicts)
    }

    fn prepare_checkout(&mut self) -> Result<()> {
        let conflicts = self.reconcile()?;
        if let Some(first) = conflicts.first() {
            return Err(Error::invalid(format!("{}: {}", first.path, first.reason)));
        }
        if self.root.join(META).join("pending.json").try_exists()? {
            return Err(Error::invalid(
                "pending checkout needs a disabled format to recover",
            ));
        }
        Ok(())
    }

    /// Check the joined paths, formats and destination bytes before committing an import.
    pub fn import_replica(&mut self, incoming: &mut Replica) -> Result<()> {
        self.prepare_checkout()?;
        let mut joined = self.replica.fork();
        joined.merge(incoming)?;
        let writes = self.projections(&joined)?;
        self.replica.merge(&mut joined)?;
        self.save()?;
        self.apply_projections(writes)
    }

    pub fn materialize(&mut self) -> Result<()> {
        self.prepare_checkout()?;
        let writes = self.projections(&self.replica)?;
        self.apply_projections(writes)
    }

    fn projections(&self, replica: &Replica) -> Result<Vec<Projection>> {
        let mut destinations = BTreeSet::new();
        let mut writes = Vec::new();
        let objects = replica.objects()?;
        for object in objects {
            if !replica.formats().handles(&object.path) {
                continue;
            }
            if replica
                .path_candidates(&object.id)?
                .into_iter()
                .collect::<BTreeSet<_>>()
                .len()
                != 1
                || !destinations.insert(object.path.clone())
            {
                return Err(Error::invalid(format!(
                    "ambiguous destination for {}",
                    object.path
                )));
            }
            let target = checked_path(&self.root, &object.path, false)?;
            let baseline = self.baseline.get(&object.id).cloned();
            let expected = baseline.as_ref().filter(|base| base.path == object.path);
            if let Some(expected) = expected {
                if read_managed(&target)? != expected.bytes {
                    return Err(Error::invalid(format!(
                        "destination changed: {}",
                        object.path
                    )));
                }
            } else if target.exists() {
                return Err(Error::invalid(format!(
                    "destination already exists: {}",
                    object.path
                )));
            }
            let mut projected = replica.file(&object.id)?;
            if let Some(base) = &baseline
                && replica.equivalent(&object.path, &projected, &base.bytes)
            {
                projected = base.bytes.clone();
            }
            if projected.len() as u64 > MAX_FILE {
                return Err(Error::invalid(format!(
                    "projected file exceeds checkout limit: {}",
                    object.path
                )));
            }
            writes.push((object, baseline, projected));
        }
        Ok(writes)
    }

    fn apply_projections(&mut self, writes: Vec<Projection>) -> Result<()> {
        let heads = self.replica.heads();
        for (object, base, bytes) in writes {
            let after = Base {
                path: object.path,
                bytes,
                heads: heads.clone(),
            };
            if base
                .as_ref()
                .is_some_and(|before| before.path == after.path && before.bytes == after.bytes)
            {
                self.baseline.insert(object.id, after);
                continue;
            }
            let pending = Pending {
                object: object.id,
                before: base,
                after,
            };
            self.write_metadata("pending.json", &pending)?;
            let destination = checked_path(&self.root, &pending.after.path, true)?;
            let expected = pending
                .before
                .as_ref()
                .filter(|base| base.path == pending.after.path)
                .map(|base| base.bytes.as_slice());
            let recovery = self.root.join(META).join("pending.backup");
            write_projection(&destination, &pending.after.bytes, expected, &recovery)?;
            self.finish_pending(pending)?;
        }
        self.save()
    }

    fn write_metadata(&self, name: &str, value: &impl Serialize) -> Result<()> {
        let meta = self.root.join(META);
        ensure_regular_or_missing(&meta.join(name))?;
        let mut pending = NamedTempFile::new_in(&meta)?;
        serde_json::to_writer(&mut pending, value)?;
        pending.as_file().sync_all()?;
        pending
            .persist(meta.join(name))
            .map_err(|error| error.error)?;
        Ok(())
    }

    fn recover_pending(&mut self) -> Result<()> {
        let meta = self.root.join(META);
        let intent = meta.join("pending.json");
        ensure_regular_or_missing(&intent)?;
        let pending: Pending = match fs::read(&intent) {
            Ok(raw) => serde_json::from_slice(&raw)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        if !self.replica.formats().handles(&pending.after.path) {
            return Ok(());
        }
        let destination = checked_path(&self.root, &pending.after.path, false)?;
        let recovery = meta.join("pending.backup");
        let actual = optional_file(&destination)?;
        if actual.as_deref() == Some(pending.after.bytes.as_slice()) {
            return self.finish_pending(pending);
        }
        let saved = optional_file(&recovery)?;
        let old = pending
            .before
            .as_ref()
            .filter(|base| base.path == pending.after.path);
        if let Some(before) = old {
            if actual.is_none() && saved.as_deref() == Some(before.bytes.as_slice()) {
                restore(&recovery, &destination)?;
            } else if actual.as_deref() != Some(before.bytes.as_slice()) || saved.is_some() {
                return Err(Error::invalid(format!(
                    "interrupted checkout has conflicting bytes: {}",
                    pending.after.path
                )));
            }
        } else if actual.is_some() || saved.is_some() {
            return Err(Error::invalid(format!(
                "interrupted checkout has conflicting bytes: {}",
                pending.after.path
            )));
        }
        fs::remove_file(intent)?;
        Ok(())
    }

    fn finish_pending(&mut self, pending: Pending) -> Result<()> {
        let meta = self.root.join(META);
        let recovery = meta.join("pending.backup");
        if let Some(before) = pending
            .before
            .as_ref()
            .filter(|base| base.path != pending.after.path)
        {
            let source = checked_path(&self.root, &before.path, false)?;
            if optional_file(&source)?.is_some() {
                take_expected(&source, &before.bytes, &recovery)?;
            }
        }
        if let Some(saved) = optional_file(&recovery)? {
            if pending
                .before
                .as_ref()
                .is_none_or(|before| before.bytes != saved)
            {
                return Err(Error::invalid(
                    "interrupted checkout retained conflicting bytes in pending.backup",
                ));
            }
            fs::remove_file(recovery)?;
        }
        self.baseline.insert(pending.object, pending.after);
        self.save()?;
        fs::remove_file(meta.join("pending.json"))?;
        Ok(())
    }

    fn bind_references(&mut self) -> Result<()> {
        for object in self.replica.objects()? {
            if !self.replica.formats().handles(&object.path) {
                continue;
            }
            // Incompatible concurrent metadata remains accessible through history.
            let Ok(paths) = self.replica.referenced_paths(&object.id) else {
                continue;
            };
            for path in paths {
                if let Ok(Some(target)) = self.replica.resolve_path(&path) {
                    self.replica.link(&object.id, &target.id)?;
                }
            }
        }
        Ok(())
    }
}

fn conflict(conflicts: &mut Vec<Conflict>, path: &str, error: impl std::fmt::Display) {
    conflicts.push(Conflict {
        path: path.into(),
        reason: error.to_string(),
    });
}

fn scan(
    root: &Path,
    prefix: &str,
    formats: &FormatRegistry,
    files: &mut BTreeMap<String, Vec<u8>>,
    conflicts: &mut Vec<Conflict>,
) -> Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name == META {
            continue;
        }
        let path = format!("{prefix}{name}");
        if ty.is_dir() {
            scan(
                &entry.path(),
                &format!("{path}/"),
                formats,
                files,
                conflicts,
            )?;
        } else if formats.handles(&path) {
            let content = validate_path(&path).and_then(|_| read_managed(&entry.path()));
            match content {
                Ok(bytes) => {
                    files.insert(path, bytes);
                }
                Err(error) => conflict(conflicts, &path, error),
            }
        }
    }
    Ok(())
}

fn read_managed(path: &Path) -> Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_FILE {
        return Err(Error::invalid(
            "expected a regular file no larger than 8 MiB",
        ));
    }
    let file = File::open(path)?;
    let mut bytes = Vec::new();
    use std::io::Read;
    file.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(Error::invalid("file grew beyond checkout size limit"));
    }
    Ok(bytes)
}

fn optional_file(path: &Path) -> Result<Option<Vec<u8>>> {
    match read_managed(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn ensure_directory(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Ok(_) => Err(Error::invalid(format!(
            "expected directory: {}",
            path.display()
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(fs::create_dir(path)?),
        Err(error) => Err(error.into()),
    }
}

fn ensure_regular_or_missing(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(Error::invalid(format!(
            "expected a regular file: {}",
            path.display()
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn checked_path(root: &Path, path: &str, create_parents: bool) -> Result<PathBuf> {
    validate_path(path)?;
    let mut resolved = root.to_path_buf();
    let mut parts = path.split('/').peekable();
    while let Some(part) = parts.next() {
        resolved.push(part);
        if parts.peek().is_some() {
            if create_parents {
                ensure_directory(&resolved)?;
            } else {
                match fs::symlink_metadata(&resolved) {
                    Ok(metadata) if metadata.is_dir() => {}
                    Ok(_) => {
                        return Err(Error::invalid(
                            "nested checkout path uses a non-directory entry",
                        ));
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error.into()),
                }
            }
        } else {
            ensure_regular_or_missing(&resolved)?;
        }
    }
    Ok(resolved)
}

fn take_expected(path: &Path, expected: &[u8], backup: &Path) -> Result<()> {
    if fs::symlink_metadata(backup).is_ok() {
        return Err(Error::invalid(format!(
            "previous recovery path exists: {}",
            backup.display()
        )));
    }
    fs::rename(path, backup)?;
    if !matches!(read_managed(backup), Ok(actual) if actual == expected) {
        let _ = restore(backup, path);
        return Err(Error::invalid(format!(
            "{} changed during checkout; recovery path {}",
            path.display(),
            backup.display()
        )));
    }
    Ok(())
}

fn restore(backup: &Path, path: &Path) -> io::Result<()> {
    fs::hard_link(backup, path)?;
    fs::remove_file(backup)
}

fn write_projection(
    path: &Path,
    bytes: &[u8],
    expected: Option<&[u8]>,
    backup: &Path,
) -> Result<()> {
    let parent = path.parent().expect("working-folder path has parent");
    let mut pending = NamedTempFile::new_in(parent)?;
    pending.write_all(bytes)?;
    pending.as_file().sync_all()?;
    if let Some(expected) = expected {
        take_expected(path, expected, backup)?;
    }
    if let Err(error) = pending.persist_noclobber(path) {
        if expected.is_some() && restore(backup, path).is_err() {
            return Err(Error::invalid(format!(
                "{}; recovery copy at {}",
                error.error,
                backup.display()
            )));
        }
        return Err(error.error.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &[u8] = include_bytes!("../../editor/fixtures/Заметка.arx");

    fn checkout() -> (tempfile::TempDir, Checkout, String) {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("old.arx"), NOTE).unwrap();
        let mut checkout = Checkout::open(folder.path()).unwrap();
        assert!(checkout.reconcile().unwrap().is_empty());
        let id = checkout
            .replica()
            .resolve_path("old.arx")
            .unwrap()
            .unwrap()
            .id;
        (folder, checkout, id)
    }

    fn intent(checkout: &mut Checkout, id: &str, path: &str) -> Pending {
        checkout.save().unwrap();
        let pending = Pending {
            object: id.into(),
            before: checkout.baseline.get(id).cloned(),
            after: Base {
                path: path.into(),
                bytes: checkout.replica.file(id).unwrap(),
                heads: checkout.replica.heads(),
            },
        };
        checkout.write_metadata("pending.json", &pending).unwrap();
        pending
    }

    #[cfg(unix)]
    #[test]
    fn polling_the_same_state_does_not_replace_the_state_file() {
        use std::os::unix::fs::MetadataExt;
        let (folder, mut checkout, _) = checkout();
        let path = folder.path().join(META).join("checkout.json");
        let initial = File::open(&path).unwrap();
        assert!(checkout.reconcile().unwrap().is_empty());
        assert_eq!(
            initial.metadata().unwrap().ino(),
            fs::metadata(path).unwrap().ino()
        );
    }

    #[test]
    fn cold_start_rolls_back_a_projection_interrupted_after_backing_up_the_old_file() {
        let (folder, mut checkout, id) = checkout();
        let destination = folder.path().join("old.arx");
        checkout
            .replica_mut()
            .splice_text(&id, 0, 0, "edit ")
            .unwrap();
        let pending = intent(&mut checkout, &id, "old.arx");
        let backup = folder.path().join(META).join("pending.backup");
        fs::rename(&destination, &backup).unwrap();
        drop(checkout);

        let mut reopened = Checkout::open(folder.path()).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), NOTE);
        assert!(!backup.exists());
        reopened.materialize().unwrap();
        assert_eq!(fs::read(&destination).unwrap(), pending.after.bytes);
        assert_eq!(reopened.replica_mut().heads(), pending.after.heads);
    }

    #[test]
    fn disabled_codec_leaves_an_interrupted_write_until_reenabled() {
        let (folder, mut checkout, id) = checkout();
        let destination = folder.path().join("old.arx");
        checkout
            .replica_mut()
            .splice_text(&id, 0, 0, "edit ")
            .unwrap();
        let pending = intent(&mut checkout, &id, "old.arx");
        let backup = folder.path().join(META).join("pending.backup");
        fs::rename(&destination, &backup).unwrap();
        drop(checkout);

        let mut disabled =
            Checkout::open_with_formats(folder.path(), FormatRegistry::default()).unwrap();
        assert!(disabled.reconcile().unwrap().is_empty());
        assert!(disabled.materialize().is_err());
        assert!(!destination.exists());
        assert_eq!(fs::read(&backup).unwrap(), NOTE);
        drop(disabled);

        let mut reopened = Checkout::open(folder.path()).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), NOTE);
        reopened.materialize().unwrap();
        assert_eq!(fs::read(&destination).unwrap(), pending.after.bytes);
    }

    #[test]
    fn cold_start_finishes_a_rename_interrupted_after_writing_the_new_file() {
        let (folder, mut checkout, id) = checkout();
        let destination = folder.path().join("new.arx");
        checkout.replica_mut().rename(&id, "new.arx").unwrap();
        let pending = intent(&mut checkout, &id, "new.arx");
        fs::write(&destination, &pending.after.bytes).unwrap();
        drop(checkout);

        let mut reopened = Checkout::open(folder.path()).unwrap();
        assert!(!folder.path().join("old.arx").exists());
        assert_eq!(fs::read(&destination).unwrap(), pending.after.bytes);
        assert_eq!(reopened.replica_mut().heads(), pending.after.heads);
        assert_eq!(reopened.replica().object(&id).unwrap().path, "new.arx");
        assert!(reopened.reconcile().unwrap().is_empty());
    }
}
