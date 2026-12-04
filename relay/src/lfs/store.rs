use super::{
    ChunkRef, LfsBlob, LfsCommand, LfsId, LfsPointer, LfsResponse, MAX_CHUNK, Manifest,
    SignedManifest, space_scope,
};
use crate::protocol::{Command, TAG_BYTES};
use crate::server::{MAX_REQUEST_BYTES, commit, sync_parent, unavailable};
use crate::{Error, Response, Result, SignedRequest, SpaceId};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

mod paged;

pub(crate) struct LfsStore {
    root: PathBuf,
}

impl LfsStore {
    pub fn new(state_file: &Path) -> Self {
        let mut root = state_file.as_os_str().to_owned();
        root.push(".lfs");
        Self { root: root.into() }
    }

    pub fn apply(
        &self,
        request: &SignedRequest,
        action: &LfsCommand,
        epoch: u64,
        author_grant: &SignedRequest,
    ) -> Result<Response> {
        let space = request.claim.space;
        let pointer = match action {
            LfsCommand::Begin(manifest) => manifest.pointer,
            LfsCommand::BeginPaged(header) => header.pointer,
            LfsCommand::Put { pointer, .. }
            | LfsCommand::Get { pointer, .. }
            | LfsCommand::StagePage { pointer, .. }
            | LfsCommand::CommitPage { pointer, .. }
            | LfsCommand::PutPageBlob { pointer, .. }
            | LfsCommand::OpenPage { pointer, .. }
            | LfsCommand::GetPageBlob { pointer, .. }
            | LfsCommand::Finish(pointer)
            | LfsCommand::Open(pointer) => *pointer,
        };
        pointer.validate()?;
        if pointer.is_paged() {
            return self.apply_paged(request, action, pointer, epoch, author_grant);
        }
        let dir = self.scope(space, pointer.epoch)?;
        let path = manifest_path(&dir, pointer);
        let existing = load_record::<Record>(&path)?;
        if let Some(record) = &existing
            && record.manifest()?.pointer != pointer
        {
            return Err(Error::conflict(
                "LFS pointer does not match stored manifest",
            ));
        }

        match action {
            LfsCommand::Begin(manifest) => {
                manifest.validate()?;
                if let Some(record) = existing {
                    if record.manifest()? != manifest {
                        return Err(Error::conflict(
                            "LFS manifest already exists with different content",
                        ));
                    }
                    if !record.complete {
                        require_epoch(pointer, epoch)?;
                    }
                    sync_parent(&path)?;
                } else {
                    require_epoch(pointer, epoch)?;
                    self.require_previous(space, manifest.previous)?;
                    self.create_version_dirs(space, &dir, &dir.join("manifests"))?;
                    let record = Record {
                        complete: false,
                        signed: SignedManifest {
                            request: request.clone(),
                            author_grant: author_grant.clone(),
                        },
                    };
                    write_record(&path, &record)?;
                }
                Ok(Response::Lfs(LfsResponse::Missing(missing(
                    &dir,
                    &manifest.chunks,
                )?)))
            }
            LfsCommand::Put { id, blob, .. } => {
                require_epoch(pointer, epoch)?;
                let record = existing.ok_or(Error::NotFound)?;
                let reference = reference(&record.manifest()?.chunks, *id)?;
                if blob.bytes.len() != reference.bytes as usize + TAG_BYTES {
                    return Err(Error::invalid("encrypted LFS chunk has the wrong length"));
                }
                let path = blob_path(&dir, *id);
                if has_blob(&dir, reference)? {
                    sync_parent(&path)?;
                    return Ok(Response::Accepted);
                }
                if record.complete {
                    return Err(Error::conflict(
                        "completed LFS manifest has a missing chunk",
                    ));
                }
                store_blob(&path, blob)?;
                Ok(Response::Accepted)
            }
            LfsCommand::Finish(_) => {
                let mut record = existing.ok_or(Error::NotFound)?;
                if record.complete {
                    sync_parent(&path)?;
                    return Ok(Response::Accepted);
                }
                require_epoch(pointer, epoch)?;
                if !missing(&dir, &record.manifest()?.chunks)?.is_empty() {
                    return Err(Error::conflict("LFS file still has missing chunks"));
                }
                record.complete = true;
                write_record(&path, &record)?;
                Ok(Response::Accepted)
            }
            LfsCommand::Open(_) => {
                let record = completed(existing)?;
                Ok(Response::Lfs(LfsResponse::Manifest(Box::new(
                    record.signed,
                ))))
            }
            LfsCommand::Get { id, .. } => {
                let record = completed(existing)?;
                let reference = reference(&record.manifest()?.chunks, *id)?;
                let blob = read_blob(&blob_path(&dir, *id))?.ok_or(Error::NotFound)?;
                if blob.bytes.len() != reference.bytes as usize + TAG_BYTES {
                    return Err(Error::Unavailable("invalid stored LFS chunk".into()));
                }
                Ok(Response::Lfs(LfsResponse::Blob(blob)))
            }
            _ => Err(Error::invalid("operation requires a paged LFS pointer")),
        }
    }

    fn create_version_dirs(&self, space: SpaceId, scope: &Path, versions: &Path) -> Result<()> {
        fs::create_dir_all(versions).map_err(unavailable)?;
        fs::create_dir_all(scope.join("blobs")).map_err(unavailable)?;
        sync_parent(&scope.join("blobs"))?;
        sync_parent(scope)?;
        sync_parent(&self.root.join(space_scope(space)?))?;
        sync_parent(&self.root)?;
        Ok(())
    }

    fn require_previous(&self, space: SpaceId, previous: Option<LfsPointer>) -> Result<()> {
        if let Some(previous) = previous {
            let dir = self.scope(space, previous.epoch)?;
            let available = if previous.is_paged() {
                paged::committed(&dir, previous)?
            } else {
                let record = load_record::<Record>(&manifest_path(&dir, previous))?
                    .ok_or(Error::NotFound)?;
                record.complete && record.manifest()?.pointer == previous
            };
            if !available {
                return Err(Error::conflict("previous LFS version is unavailable"));
            }
        }
        Ok(())
    }

    fn scope(&self, space: SpaceId, epoch: u64) -> Result<PathBuf> {
        Ok(self.root.join(space_scope(space)?).join(epoch.to_string()))
    }
}

#[derive(Serialize, Deserialize)]
struct Record {
    complete: bool,
    signed: SignedManifest,
}

impl Record {
    fn manifest(&self) -> Result<&Manifest> {
        match &self.signed.request.claim.command {
            Command::Lfs(LfsCommand::Begin(manifest)) => Ok(manifest),
            _ => Err(Error::Unavailable("invalid stored LFS manifest".into())),
        }
    }
}

fn completed(record: Option<Record>) -> Result<Record> {
    record
        .filter(|record| record.complete)
        .ok_or(Error::NotFound)
}

fn require_epoch(pointer: LfsPointer, epoch: u64) -> Result<()> {
    if pointer.epoch != epoch {
        return Err(Error::conflict("LFS upload uses a stale key epoch"));
    }
    Ok(())
}

fn reference(chunks: &[ChunkRef], id: LfsId) -> Result<&ChunkRef> {
    chunks
        .iter()
        .find(|reference| reference.id == id)
        .ok_or(Error::NotFound)
}

fn missing(dir: &Path, chunks: &[ChunkRef]) -> Result<Vec<LfsId>> {
    let mut seen = HashSet::new();
    let mut unavailable_ids = Vec::new();
    for chunk in chunks {
        if seen.insert(chunk.id) && !has_blob(dir, chunk)? {
            unavailable_ids.push(chunk.id);
        }
    }
    Ok(unavailable_ids)
}

fn has_blob(dir: &Path, chunk: &ChunkRef) -> Result<bool> {
    match fs::metadata(blob_path(dir, chunk.id)) {
        Ok(metadata)
            if metadata.is_file()
                && metadata.len() == (24 + TAG_BYTES) as u64 + u64::from(chunk.bytes) =>
        {
            Ok(true)
        }
        Ok(_) => Err(Error::conflict(
            "stored LFS chunk does not match the manifest length",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(unavailable(error)),
    }
}

fn manifest_path(dir: &Path, pointer: LfsPointer) -> PathBuf {
    dir.join("manifests").join(format!("{}.json", pointer.id))
}

fn blob_path(dir: &Path, id: LfsId) -> PathBuf {
    dir.join("blobs").join(id.to_string())
}

fn load_record<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match bounded_read(path, MAX_REQUEST_BYTES) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes).map_err(unavailable)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(unavailable(error)),
    }
}

fn write_record(path: &Path, record: &impl Serialize) -> Result<()> {
    commit(path, record)?;
    sync_parent(path)
}

pub(super) fn read_blob(path: &Path) -> Result<Option<LfsBlob>> {
    match bounded_read(path, (24 + TAG_BYTES + MAX_CHUNK) as u64) {
        Ok(data) => {
            if !(24 + TAG_BYTES + 1..=24 + TAG_BYTES + MAX_CHUNK).contains(&data.len()) {
                return Err(Error::Unavailable("invalid LFS ciphertext size".into()));
            }
            let (nonce, bytes) = data.split_at(24);
            Ok(Some(LfsBlob {
                nonce: nonce.try_into().map_err(unavailable)?,
                bytes: bytes.to_vec(),
            }))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(unavailable(error)),
    }
}

fn bounded_read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "stored LFS record exceeds its limit",
        ));
    }
    Ok(bytes)
}

pub(super) fn store_blob(path: &Path, blob: &LfsBlob) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::invalid("invalid LFS blob path"))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(unavailable)?;
    temp.write_all(&blob.nonce).map_err(unavailable)?;
    temp.write_all(&blob.bytes).map_err(unavailable)?;
    temp.as_file().sync_all().map_err(unavailable)?;
    match temp.persist_noclobber(path) {
        Ok(_) => sync_parent(path),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(unavailable(error)),
    }
}
