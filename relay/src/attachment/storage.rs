use super::{
    AttachmentChunk, AttachmentCommand, AttachmentResponse, AttachmentStatus, AttachmentVersion,
};
use crate::protocol::{Command, TAG_BYTES, encode};
use crate::server::{commit, sync_parent, unavailable};
use crate::{Error, Response, Result, SignedRequest, SpaceId};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub(crate) struct AttachmentStore {
    root: PathBuf,
}

impl AttachmentStore {
    pub fn new(state_file: &Path) -> Self {
        let mut root = state_file.as_os_str().to_owned();
        root.push(".attachments");
        Self { root: root.into() }
    }

    pub fn apply(
        &self,
        request: SignedRequest,
        command: AttachmentCommand,
        epoch: u64,
        author_grant: &SignedRequest,
    ) -> Result<Response> {
        let version = match command {
            AttachmentCommand::Begin { version }
            | AttachmentCommand::Put { version, .. }
            | AttachmentCommand::Finish { version }
            | AttachmentCommand::Inspect { version }
            | AttachmentCommand::Get { version, .. } => version,
        };
        version.validate()?;
        let space = request.claim.space;
        let dir = self.version_dir(space, version, version.version)?;
        let record_path = dir.join("manifest.json");
        let existing = read::<Record>(&record_path)?;
        if existing
            .as_ref()
            .is_some_and(|record| record.version() != Some(version))
        {
            return Err(Error::conflict(
                "attachment version metadata does not match",
            ));
        }

        match command {
            AttachmentCommand::Begin { .. } => {
                let record = if let Some(record) = existing {
                    if record.manifest.claim.actor != request.claim.actor {
                        return Err(Error::Unauthorized);
                    }
                    if record.finish.is_none() {
                        require_epoch(version, epoch)?;
                    }
                    sync_parent(&record_path)?;
                    record
                } else {
                    require_epoch(version, epoch)?;
                    if let Some(previous) = version.previous {
                        let previous_path = self
                            .version_dir(space, version, previous)?
                            .join("manifest.json");
                        if read::<Record>(&previous_path)?
                            .and_then(|record| record.finish)
                            .is_none()
                        {
                            return Err(Error::conflict(
                                "previous attachment version has not finished",
                            ));
                        }
                    }
                    let record = Record {
                        manifest: request,
                        author_grant: author_grant.clone(),
                        finish: None,
                    };
                    fs::create_dir_all(&dir).map_err(unavailable)?;
                    write(&record_path, &record)?;
                    sync_parent(&dir)?;
                    sync_parent(&self.root)?;
                    record
                };
                Ok(Response::Attachment(AttachmentResponse::Status(
                    record.status(&dir, version)?,
                )))
            }
            AttachmentCommand::Inspect { .. } => {
                let record = existing.ok_or(Error::NotFound)?;
                if record.finish.is_none() && record.manifest.claim.actor != request.claim.actor {
                    return Err(Error::NotFound);
                }
                Ok(Response::Attachment(AttachmentResponse::Status(
                    record.status(&dir, version)?,
                )))
            }
            AttachmentCommand::Put { index, data, .. } => {
                require_epoch(version, epoch)?;
                let record = existing.ok_or(Error::NotFound)?;
                record.require_uploader(&request)?;
                if data.bytes.len() != version.chunk_size(index)? + TAG_BYTES {
                    return Err(Error::invalid("invalid encrypted attachment chunk size"));
                }
                let path = chunk_path(&dir, index);
                if let Some(previous) = read::<SignedRequest>(&path)? {
                    if encode(&previous)? != encode(&request)? {
                        return Err(Error::conflict("attachment chunk already exists"));
                    }
                    sync_parent(&path)?;
                } else {
                    if record.finish.is_some() {
                        return Err(Error::conflict("attachment version is immutable"));
                    }
                    write(&path, &request)?;
                }
                Ok(Response::Accepted)
            }
            AttachmentCommand::Finish { .. } => {
                let mut record = existing.ok_or(Error::NotFound)?;
                record.require_uploader(&request)?;
                if record.finish.is_some() {
                    sync_parent(&record_path)?;
                    return Ok(Response::Accepted);
                }
                require_epoch(version, epoch)?;
                if existing_chunks(&dir, version)?.len() != version.chunk_count() as usize {
                    return Err(Error::conflict("attachment still has missing chunks"));
                }
                record.finish = Some(request);
                write(&record_path, &record)?;
                Ok(Response::Accepted)
            }
            AttachmentCommand::Get { index, .. } => {
                version.chunk_size(index)?;
                let record = existing.ok_or(Error::NotFound)?;
                if record.finish.is_none() {
                    return Err(Error::NotFound);
                }
                let packet = read(&chunk_path(&dir, index))?.ok_or(Error::NotFound)?;
                Ok(Response::Attachment(AttachmentResponse::Chunk(
                    AttachmentChunk(Box::new(packet)),
                )))
            }
        }
    }

    fn version_dir(
        &self,
        space: SpaceId,
        version: AttachmentVersion,
        id: [u8; 16],
    ) -> Result<PathBuf> {
        let path = Sha256::digest(encode(&(space, version.attachment, id))?);
        Ok(self.root.join(format!("{path:x}")))
    }
}

#[derive(Serialize, Deserialize)]
struct Record {
    manifest: SignedRequest,
    author_grant: SignedRequest,
    finish: Option<SignedRequest>,
}

impl Record {
    fn version(&self) -> Option<AttachmentVersion> {
        match self.manifest.claim.command {
            Command::Attachment(AttachmentCommand::Begin { version }) => Some(version),
            _ => None,
        }
    }

    fn require_uploader(&self, request: &SignedRequest) -> Result<()> {
        if self.manifest.claim.actor != request.claim.actor {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }

    fn status(self, dir: &Path, version: AttachmentVersion) -> Result<AttachmentStatus> {
        Ok(AttachmentStatus {
            complete: self.finish.is_some(),
            chunks: existing_chunks(dir, version)?,
            manifest: Box::new(self.manifest),
            author_grant: Box::new(self.author_grant),
            finish: self.finish.map(Box::new),
        })
    }
}

fn require_epoch(version: AttachmentVersion, epoch: u64) -> Result<()> {
    if version.epoch != epoch {
        return Err(Error::conflict("upload uses a stale key epoch"));
    }
    Ok(())
}

fn existing_chunks(dir: &Path, version: AttachmentVersion) -> Result<Vec<u32>> {
    let mut chunks = Vec::new();
    for index in 0..version.chunk_count() {
        if chunk_path(dir, index).try_exists().map_err(unavailable)? {
            chunks.push(index);
        }
    }
    Ok(chunks)
}

fn chunk_path(dir: &Path, index: u32) -> PathBuf {
    dir.join(format!("chunk-{index}.json"))
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes).map_err(unavailable)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(unavailable(error)),
    }
}

fn write(path: &Path, value: &impl Serialize) -> Result<()> {
    commit(path, value)?;
    sync_parent(path)
}
