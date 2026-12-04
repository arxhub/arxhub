//! Small tracked references to encrypted blobs. Staging snapshots a file even while offline.
use crate::lfs_format::parse_pointer;
use crate::{
    Result,
    folder::{Client, FolderTransfer},
    lfs_policy::{LfsPolicy, cached_path},
};
use arx_collaboration::Checkout;
use arx_core::runtime::ServicePlugin;
use arx_foundation::{Config, Vfs};
use arx_relay::{LfsClient, LfsPointer, SpaceId, TransferStats};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Clone)]
pub struct LfsQueue {
    dir: PathBuf,
    cache: PathBuf,
    policy: Rc<LfsPolicy>,
}

#[derive(Serialize, Deserialize)]
struct Stage {
    path: String,
    // A prepared first version has no previous pointer.
    prepared: bool,
    previous: Option<LfsPointer>,
    published: Option<LfsPointer>,
}

fn persist(dir: &Path, stage: &Stage) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut tmp, stage)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join("stage.json"))?;
    sync_dir(dir)
}

fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

pub fn lfs_queue_plugin(device: PathBuf, space: SpaceId) -> ServicePlugin {
    ServicePlugin::new("lfs-transfers", move |ctx| {
        let vfs = ctx.get::<Vfs>()?;
        let mut sha = Sha256::new();
        sha.update(serde_json::to_vec(&space)?);
        sha.update(vfs.working_folder().as_os_str().as_encoded_bytes());
        let queue = LfsQueue {
            dir: device.join("lfs").join(format!("{:x}", sha.finalize())),
            cache: device.join("lfs-cache"),
            policy: ctx.get::<Rc<LfsPolicy>>()?.clone(),
        };
        let transfer: Rc<dyn FolderTransfer> = Rc::new(queue.clone());
        ctx.contribute("lfs", transfer)?;
        ctx.publish(queue)
    })
    .requires::<Vfs>()
    .requires::<Rc<LfsPolicy>>()
    .contributes::<Rc<dyn FolderTransfer>>()
    .provides::<LfsQueue>()
}

pub fn lfs_policy_plugin() -> ServicePlugin {
    ServicePlugin::new("lfs-policy", |ctx| {
        let config = ctx.get::<Config>()?.for_plugin(ctx)?;
        ctx.publish(Rc::new(LfsPolicy::from_config(config)))
    })
    .requires::<Config>()
    .provides::<Rc<LfsPolicy>>()
}

impl LfsQueue {
    fn stages(&self) -> Result<Vec<PathBuf>> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let mut stages = Vec::new();
        for entry in entries {
            let entry = entry?;
            if entry
                .file_name()
                .to_str()
                .is_some_and(|s| s.len() == 20 && s.bytes().all(|c| c.is_ascii_digit()))
            {
                if !entry.file_type()?.is_dir() {
                    return Err("invalid stage in LFS queue".into());
                }
                stages.push(entry.path());
            }
        }
        stages.sort();
        Ok(stages)
    }

    pub fn stage(&self, source: &Path, path: &str) -> Result<()> {
        if !path.ends_with(".arxlfs")
            || path.contains(['\\', ':', '\0'])
            || path
                .split('/')
                .any(|p| matches!(p, "" | "." | ".." | ".arxhub"))
        {
            return Err("expected relative .arxlfs path in the working folder".into());
        }
        if !fs::metadata(source)?.is_file() {
            return Err("expected a regular source file".into());
        }
        let mut input = File::open(source)?;
        let before = input.metadata()?;
        fs::create_dir_all(&self.dir)?;
        let tmp = tempfile::tempdir_in(&self.dir)?;
        let mut options = File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut data = options.open(tmp.path().join("content"))?;
        let bytes = io::copy(&mut Read::by_ref(&mut input).take(before.len()), &mut data)?;
        let after = input.metadata()?;
        if bytes != before.len()
            || after.len() != bytes
            || after.modified()? != before.modified()?
        {
            return Err("source changed while staging; stage again".into());
        }
        data.sync_all()?;
        persist(
            tmp.path(),
            &Stage {
                path: path.into(),
                prepared: false,
                previous: None,
                published: None,
            },
        )?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.dir.join(".stage.lock"))?;
        fs4::fs_std::FileExt::lock_exclusive(&lock)?;
        let last = self
            .stages()?
            .last()
            .and_then(|p| p.file_name()?.to_str()?.parse::<u64>().ok())
            .unwrap_or(0);
        let seq = last.checked_add(1).ok_or("too many pending LFS versions")?;
        fs::rename(tmp.path(), self.dir.join(format!("{seq:020}")))?;
        sync_dir(&self.dir)
    }
}

impl FolderTransfer for LfsQueue {
    fn flush(&self, client: &Client, workspace: &mut Checkout) -> Result<bool> {
        let stages = self.stages()?;
        if stages.is_empty() {
            self.policy.hydrate(client, workspace, &self.cache)?;
            return Ok(false);
        }
        let snapshot = client.pull()?;
        let key = client.id.open_key(client.space, &snapshot)?;
        let lfs = LfsClient::new(&client.url, &client.id, client.space);
        for dir in stages {
            let mut stage: Stage = serde_json::from_reader(File::open(dir.join("stage.json"))?)?;
            let replica = workspace.replica_mut();
            let object = replica.resolve_path(&stage.path)?;
            let current = object
                .as_ref()
                .map(|o| parse_pointer(&replica.file(&o.id)?))
                .transpose()?;
            if !stage.prepared {
                stage.previous = current;
                stage.prepared = true;
                persist(&dir, &stage)?;
            }
            if current != stage.previous
                && !(stage.published.is_some() && current == stage.published)
            {
                return Err(format!(
                    "{} changed during upload; retained staged content in {}",
                    stage.path,
                    dir.display()
                )
                .into());
            }
            let pointer = match stage.published {
                Some(pointer) => pointer,
                None => {
                    let (pointer, _) = lfs.put_file(&key, &dir.join("content"), stage.previous)?;
                    stage.published = Some(pointer);
                    persist(&dir, &stage)?;
                    pointer
                }
            };
            if Some(pointer) != current {
                let bytes = pointer.to_string();
                match object {
                    Some(o) => replica.apply_external(&o.id, bytes.as_bytes())?,
                    None => {
                        replica.create(&stage.path, bytes.as_bytes())?;
                    }
                }
            }
            workspace.materialize()?;
            // Only our numbered private stage, after the reference and CRDT history are on disk.
            let completed = tempfile::tempdir_in(&self.dir)?;
            fs::rename(&dir, completed.path().join("stage"))?;
            sync_dir(&self.dir)?;
        }
        sync_dir(&self.dir)?;
        self.policy.hydrate(client, workspace, &self.cache)?;
        Ok(true)
    }
}

pub fn read_reference(reference: &str) -> Result<LfsPointer> {
    if reference.starts_with("arx-lfs-v1:") || reference.starts_with("arx-lfs-v2:") {
        return Ok(parse_pointer(reference.as_bytes())?);
    }
    let mut bytes = Vec::new();
    File::open(reference)?.take(1025).read_to_end(&mut bytes)?;
    Ok(parse_pointer(&bytes)?)
}

pub fn fetch(
    client: &Client,
    reference: &str,
    output: &Path,
    cache: &Path,
    range: Option<(u64, u64)>,
) -> Result<TransferStats> {
    let pointer = read_reference(reference)?;
    if let Some(path) = cached_path(cache, client.space, pointer)? {
        let (offset, length) = range.unwrap_or((0, pointer.bytes()));
        if offset
            .checked_add(length)
            .is_none_or(|end| end > pointer.bytes())
        {
            return Err("requested range exceeds attachment".into());
        }
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(offset))?;
        let parent = output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut pending = tempfile::NamedTempFile::new_in(parent)?;
        if io::copy(&mut file.take(length), &mut pending)? != length {
            return Err("cached attachment has changed".into());
        }
        pending.as_file().sync_all()?;
        pending.persist_noclobber(output)?;
        sync_dir(parent)?;
        return Ok(TransferStats::default());
    }
    let snapshot = client.pull()?;
    let keys = client.id.open_keys(client.space, &snapshot)?;
    let key = keys
        .iter()
        .find(|k| k.epoch() == pointer.epoch())
        .ok_or("no key for this attachment version")?;
    Ok(
        LfsClient::new(&client.url, &client.id, client.space).get_file(
            key,
            pointer,
            output,
            range,
            &cache.join("chunks"),
        )?,
    )
}
