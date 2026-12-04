use crate::protocol::{Ciphertext, Command, encode, random};
use crate::{Error, Identity, Member, Result, SignedRequest, SpaceId, SpaceKey};
use serde::{Deserialize, Serialize};
use std::ops::Range;

pub const ATTACHMENT_CHUNK_BYTES: usize = 64 * 1024;
pub const ATTACHMENT_MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AttachmentVersion {
    attachment: [u8; 16],
    version: [u8; 16],
    previous: Option<[u8; 16]>,
    epoch: u64,
    bytes: u64,
}

impl AttachmentVersion {
    pub fn new(previous: Option<Self>, key: &SpaceKey, bytes: u64) -> Result<Self> {
        let version = Self {
            attachment: match previous {
                Some(previous) => previous.attachment,
                None => random()?,
            },
            version: random()?,
            previous: previous.map(|previous| previous.version),
            epoch: key.epoch(),
            bytes,
        };
        version.validate()?;
        Ok(version)
    }

    pub fn epoch(self) -> u64 {
        self.epoch
    }

    pub fn bytes(self) -> u64 {
        self.bytes
    }

    pub fn chunk_count(self) -> u32 {
        self.bytes.div_ceil(ATTACHMENT_CHUNK_BYTES as u64) as u32
    }

    pub fn chunks_in_range(self, offset: u64, length: u64) -> Result<Range<u32>> {
        self.validate()?;
        let end = offset
            .checked_add(length)
            .filter(|end| *end <= self.bytes)
            .ok_or_else(|| Error::invalid("attachment range is outside the version"))?;
        let first = (offset / ATTACHMENT_CHUNK_BYTES as u64) as u32;
        if length == 0 {
            return Ok(first..first);
        }
        Ok(first..end.div_ceil(ATTACHMENT_CHUNK_BYTES as u64) as u32)
    }

    pub fn chunk_size(self, index: u32) -> Result<usize> {
        self.validate()?;
        if index >= self.chunk_count() {
            return Err(Error::invalid("attachment chunk is outside the version"));
        }
        let offset = u64::from(index) * ATTACHMENT_CHUNK_BYTES as u64;
        Ok((self.bytes - offset).min(ATTACHMENT_CHUNK_BYTES as u64) as usize)
    }

    fn validate(self) -> Result<()> {
        if self.bytes > ATTACHMENT_MAX_BYTES
            || self.epoch == 0
            || self.previous == Some(self.version)
        {
            return Err(Error::invalid("invalid attachment version metadata"));
        }
        Ok(())
    }
}

impl Identity {
    pub fn begin_attachment(
        &self,
        space: SpaceId,
        key: &SpaceKey,
        version: AttachmentVersion,
    ) -> Result<SignedRequest> {
        require_key(key, space, version)?;
        version.validate()?;
        self.attachment_request(space, AttachmentCommand::Begin { version })
    }

    pub fn put_attachment_chunk(
        &self,
        space: SpaceId,
        key: &SpaceKey,
        version: AttachmentVersion,
        index: u32,
        bytes: &[u8],
    ) -> Result<SignedRequest> {
        require_key(key, space, version)?;
        if bytes.len() != version.chunk_size(index)? {
            return Err(Error::invalid("incorrect attachment chunk size"));
        }
        let context = chunk_context(space, self.member(), version, index)?;
        let data = Ciphertext::seal(&key.secret, &context, bytes)?;
        self.attachment_request(
            space,
            AttachmentCommand::Put {
                version,
                index,
                data,
            },
        )
    }

    pub fn finish_attachment(
        &self,
        space: SpaceId,
        version: AttachmentVersion,
    ) -> Result<SignedRequest> {
        self.attachment_request(space, AttachmentCommand::Finish { version })
    }

    pub fn attachment_status(
        &self,
        space: SpaceId,
        version: AttachmentVersion,
    ) -> Result<SignedRequest> {
        self.attachment_request(space, AttachmentCommand::Inspect { version })
    }

    pub fn get_attachment_chunk(
        &self,
        space: SpaceId,
        version: AttachmentVersion,
        index: u32,
    ) -> Result<SignedRequest> {
        version.chunk_size(index)?;
        self.attachment_request(space, AttachmentCommand::Get { version, index })
    }

    fn attachment_request(
        &self,
        space: SpaceId,
        action: AttachmentCommand,
    ) -> Result<SignedRequest> {
        self.sign(space, Command::Attachment(action))
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub enum AttachmentResponse {
    Status(AttachmentStatus),
    Chunk(AttachmentChunk),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AttachmentStatus {
    pub complete: bool,
    pub chunks: Vec<u32>,
    manifest: Box<SignedRequest>,
    author_grant: Box<SignedRequest>,
    finish: Option<Box<SignedRequest>>,
}

impl AttachmentStatus {
    pub fn verify(&self, space: SpaceId, version: AttachmentVersion) -> Result<()> {
        self.manifest.verify()?;
        let claim = &self.manifest.claim;
        if claim.space != space
            || !matches!(claim.command, Command::Attachment(AttachmentCommand::Begin { version: actual }) if actual == version)
            || self.author_grant.member_grant(space, claim.actor)?.0 != version.epoch
        {
            return Err(Error::Unauthorized);
        }
        if self.complete != self.finish.is_some() {
            return Err(Error::Unauthorized);
        }
        if let Some(finish) = &self.finish {
            finish.verify()?;
            if finish.claim.space != space
                || finish.claim.actor != claim.actor
                || !matches!(finish.claim.command, Command::Attachment(AttachmentCommand::Finish { version: actual }) if actual == version)
            {
                return Err(Error::Unauthorized);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AttachmentChunk(Box<SignedRequest>);

pub fn decrypt_attachment_chunk(
    space: SpaceId,
    key: &SpaceKey,
    version: AttachmentVersion,
    index: u32,
    status: &AttachmentStatus,
    chunk: &AttachmentChunk,
) -> Result<Vec<u8>> {
    require_key(key, space, version)?;
    status.verify(space, version)?;
    if !status.complete {
        return Err(Error::conflict(
            "attachment version is still being uploaded",
        ));
    }
    let request = &chunk.0;
    request.verify()?;
    let claim = &request.claim;
    let Command::Attachment(AttachmentCommand::Put {
        version: actual,
        index: actual_index,
        data,
    }) = &claim.command
    else {
        return Err(Error::Unauthorized);
    };
    if claim.space != space
        || claim.actor != status.manifest.claim.actor
        || *actual != version
        || *actual_index != index
    {
        return Err(Error::Unauthorized);
    }
    let context = chunk_context(space, claim.actor, version, index)?;
    let bytes = data.open(&key.secret, &context)?;
    if bytes.len() != version.chunk_size(index)? {
        return Err(Error::Crypto);
    }
    Ok(bytes)
}

fn require_key(key: &SpaceKey, space: SpaceId, version: AttachmentVersion) -> Result<()> {
    if key.space != space || key.epoch() != version.epoch {
        return Err(Error::Crypto);
    }
    Ok(())
}

fn chunk_context(
    space: SpaceId,
    actor: Member,
    version: AttachmentVersion,
    index: u32,
) -> Result<Vec<u8>> {
    encode(&(
        "arx-relay/attachment-chunk/v1",
        space,
        actor,
        version,
        index,
    ))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) enum AttachmentCommand {
    Begin {
        version: AttachmentVersion,
    },
    Put {
        version: AttachmentVersion,
        index: u32,
        data: Ciphertext,
    },
    Finish {
        version: AttachmentVersion,
    },
    Inspect {
        version: AttachmentVersion,
    },
    Get {
        version: AttachmentVersion,
        index: u32,
    },
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod storage;
