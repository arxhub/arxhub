use crate::protocol::Command;
use crate::{Error, Identity, Response, Result, SignedRequest, SpaceId, SpaceKey};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod client;
mod crypto;
mod paged;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod store;
pub mod upload;

pub const LFS_MAX_BYTES: u64 = u64::MAX;
const V1_MAX_BYTES: u64 = 1024 * 1024 * 1024;
pub(crate) const MIN_CHUNK: usize = 128 * 1024;
pub(crate) const TARGET_CHUNK: usize = 512 * 1024;
pub(crate) const MAX_CHUNK: usize = 1024 * 1024;
pub(crate) const MAX_CHUNKS: usize = 8192;
pub(crate) const CHUNKS_PER_PAGE: usize = 256;
const _: () = assert!(V1_MAX_BYTES.div_ceil(MIN_CHUNK as u64) <= MAX_CHUNKS as u64);

use paged::{PageProof, PagedManifest};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct LfsId(#[serde(with = "hex")] pub(crate) [u8; 32]);

impl fmt::Display for LfsId {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&hex::encode(self.0))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LfsPointer {
    id: LfsId,
    epoch: u64,
    bytes: u64,
    #[serde(default = "legacy_version", skip_serializing_if = "is_legacy")]
    version: u8,
}

const fn legacy_version() -> u8 {
    1
}
fn is_legacy(version: &u8) -> bool {
    *version == legacy_version()
}

impl LfsPointer {
    pub fn epoch(self) -> u64 {
        self.epoch
    }

    pub fn bytes(self) -> u64 {
        self.bytes
    }

    pub fn validate(self) -> Result<()> {
        if self.epoch == 0
            || !matches!(self.version, 1 | 2)
            || (self.version == 1 && self.bytes > V1_MAX_BYTES)
        {
            return Err(Error::invalid("invalid LFS epoch or file size"));
        }
        Ok(())
    }

    fn is_paged(self) -> bool {
        self.version == 2
    }
}

impl fmt::Display for LfsPointer {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "arx-lfs-v{}:{}:{}:{}",
            self.version, self.id, self.epoch, self.bytes
        )
    }
}

impl FromStr for LfsPointer {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let invalid = || Error::invalid("invalid LFS pointer");
        let mut fields = text.split(':');
        let (Some(format), Some(id), Some(epoch), Some(bytes), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(invalid());
        };
        let pointer = Self {
            id: LfsId(hex::FromHex::from_hex(id).map_err(|_| invalid())?),
            epoch: epoch.parse().map_err(|_| invalid())?,
            bytes: bytes.parse().map_err(|_| invalid())?,
            version: match format {
                "arx-lfs-v1" => 1,
                "arx-lfs-v2" => 2,
                _ => return Err(invalid()),
            },
        };
        pointer.validate()?;
        if pointer.to_string() != text {
            return Err(invalid());
        }
        Ok(pointer)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ChunkRef {
    id: LfsId,
    bytes: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Manifest {
    pointer: LfsPointer,
    previous: Option<LfsPointer>,
    chunks: Vec<ChunkRef>,
}

impl Manifest {
    fn validate(&self) -> Result<()> {
        use std::collections::HashMap;

        self.pointer.validate()?;
        if self.pointer.is_paged() {
            return Err(Error::invalid(
                "legacy LFS manifest requires a version-one pointer",
            ));
        }
        if let Some(previous) = self.previous {
            previous.validate()?;
            if previous.id == self.pointer.id || previous.epoch > self.pointer.epoch {
                return Err(Error::invalid("invalid previous LFS version"));
            }
        }
        if self.chunks.len() > MAX_CHUNKS {
            return Err(Error::invalid("too many chunks in LFS manifest"));
        }
        let mut lengths = HashMap::new();
        let mut length = 0u64;
        for (index, chunk) in self.chunks.iter().enumerate() {
            let bytes = chunk.bytes as usize;
            if bytes == 0
                || bytes > MAX_CHUNK
                || (bytes < MIN_CHUNK && index + 1 != self.chunks.len())
                || lengths
                    .insert(chunk.id, chunk.bytes)
                    .is_some_and(|known| known != chunk.bytes)
            {
                return Err(Error::invalid("invalid chunk reference in LFS manifest"));
            }
            length += u64::from(chunk.bytes);
        }
        if length != self.pointer.bytes {
            return Err(Error::invalid(
                "LFS manifest length does not match its chunks",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LfsBlob {
    #[serde(with = "hex")]
    nonce: [u8; 24],
    #[serde(with = "hex")]
    bytes: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SignedManifest {
    request: SignedRequest,
    author_grant: SignedRequest,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum LfsResponse {
    Missing(Vec<LfsId>),
    Manifest(Box<SignedManifest>),
    Blob(LfsBlob),
    Progress(u64),
    Page(PageProof),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) enum LfsCommand {
    Begin(Manifest),
    Put {
        pointer: LfsPointer,
        id: LfsId,
        blob: LfsBlob,
    },
    Finish(LfsPointer),
    Open(LfsPointer),
    Get {
        pointer: LfsPointer,
        id: LfsId,
    },
    BeginPaged(Box<PagedManifest>),
    StagePage {
        pointer: LfsPointer,
        proof: PageProof,
    },
    PutPageBlob {
        pointer: LfsPointer,
        page: u64,
        id: LfsId,
        blob: LfsBlob,
    },
    CommitPage {
        pointer: LfsPointer,
        page: u64,
    },
    OpenPage {
        pointer: LfsPointer,
        page: u64,
    },
    GetPageBlob {
        pointer: LfsPointer,
        page: u64,
        id: LfsId,
    },
}

pub struct LfsDownload<'a> {
    identity: &'a Identity,
    space: SpaceId,
    pointer: LfsPointer,
    keys: crypto::Keys,
    start: u64,
    end: u64,
    manifest: DownloadManifest,
    index: usize,
    offset: u64,
}

enum DownloadManifest {
    Waiting,
    Legacy(Vec<ChunkRef>),
    Paged {
        header: PagedManifest,
        search: Option<(u64, u64)>,
        page: Option<paged::ManifestPage>,
    },
}

impl<'a> LfsDownload<'a> {
    pub fn new(
        identity: &'a Identity,
        space: SpaceId,
        key: &SpaceKey,
        pointer: LfsPointer,
        range: Option<(u64, u64)>,
    ) -> Result<Self> {
        pointer.validate()?;
        if key.epoch() != pointer.epoch {
            return Err(Error::Crypto);
        }
        let (start, end) = validate_range(pointer, range)?;
        Ok(Self {
            identity,
            space,
            pointer,
            keys: crypto::Keys::new(space, key)?,
            start,
            end,
            manifest: DownloadManifest::Waiting,
            index: 0,
            offset: 0,
        })
    }

    pub fn next_request(&self) -> Result<Option<SignedRequest>> {
        let pointer = self.pointer;
        let command = if matches!(self.manifest, DownloadManifest::Waiting) {
            LfsCommand::Open(pointer)
        } else if let Some(index) = self.wanted_page() {
            LfsCommand::OpenPage {
                pointer,
                page: index,
            }
        } else if let Some(reference) = self.next_ref() {
            match &self.manifest {
                DownloadManifest::Paged {
                    page: Some(page), ..
                } => LfsCommand::GetPageBlob {
                    pointer,
                    page: page.index,
                    id: reference.id,
                },
                _ => LfsCommand::Get {
                    pointer,
                    id: reference.id,
                },
            }
        } else {
            return Ok(None);
        };
        Ok(Some(self.identity.sign(self.space, Command::Lfs(command))?))
    }

    pub fn pending_cache_key(&self) -> Option<String> {
        self.next_ref()
            .map(|reference| format!("arx-lfs-v1:{}:{}", self.pointer.epoch, reference.id))
    }

    pub fn pending_chunk_bytes(&self) -> Option<u32> {
        self.next_ref().map(|reference| reference.bytes)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn pending_chunk_id(&self) -> Option<LfsId> {
        self.next_ref().map(|reference| reference.id)
    }

    pub fn accept(&mut self, response: Response) -> Result<Option<Vec<u8>>> {
        if matches!(self.manifest, DownloadManifest::Waiting) {
            let Response::Lfs(LfsResponse::Manifest(signed)) = response else {
                return Err(Error::invalid("expected LFS manifest"));
            };
            self.manifest = if self.pointer.is_paged() {
                let header =
                    crypto::verify_paged_manifest(self.space, self.pointer, &self.keys, &signed)?;
                let search = (self.start != self.end)
                    .then_some((0, if self.start == 0 { 1 } else { header.pages() }));
                DownloadManifest::Paged {
                    header,
                    search,
                    page: None,
                }
            } else {
                let manifest =
                    crypto::verify_manifest(self.space, self.pointer, &self.keys, &signed)?;
                self.skip_to_start(&manifest.chunks);
                DownloadManifest::Legacy(manifest.chunks.clone())
            };
            return Ok(None);
        }
        if let Some(wanted) = self.wanted_page() {
            let Response::Lfs(LfsResponse::Page(proof)) = response else {
                return Err(Error::invalid("expected an authenticated LFS page"));
            };
            self.accept_page(wanted, proof)?;
            return Ok(None);
        }
        let reference = self
            .next_ref()
            .ok_or_else(|| Error::invalid("LFS download is complete"))?;
        let Response::Lfs(LfsResponse::Blob(blob)) = response else {
            return Err(Error::invalid("expected an encrypted LFS chunk"));
        };
        let bytes = self
            .keys
            .decrypt(self.space, self.pointer.epoch, reference, blob)?;
        let next_offset = self.offset + u64::from(reference.bytes);
        let start = self.start.saturating_sub(self.offset) as usize;
        let end = (self.end.min(next_offset) - self.offset) as usize;
        self.offset = next_offset;
        self.index += 1;
        Ok(Some(bytes[start..end].to_vec()))
    }

    fn wanted_page(&self) -> Option<u64> {
        if self.start == self.end || self.offset >= self.end {
            return None;
        }
        let DownloadManifest::Paged { search, page, .. } = &self.manifest else {
            return None;
        };
        if let Some((low, high)) = search {
            return Some(low + (high - low) / 2);
        }
        let page = page.as_ref()?;
        (self.index == page.chunks.len()).then_some(page.index + 1)
    }

    fn accept_page(&mut self, wanted: u64, proof: PageProof) -> Result<()> {
        let DownloadManifest::Paged {
            header,
            search,
            page,
        } = &mut self.manifest
        else {
            return Err(Error::invalid("unexpected LFS page"));
        };
        if proof.page.index != wanted {
            return Err(Error::Crypto);
        }
        let end = proof.verify(header)?;
        if let Some((low, high)) = *search {
            if self.start < proof.page.offset || self.start >= end {
                let (low, high) = if self.start < proof.page.offset {
                    (low, wanted)
                } else {
                    (wanted + 1, high)
                };
                if low >= high {
                    return Err(Error::invalid(
                        "LFS manifest does not cover the requested offset",
                    ));
                }
                *search = Some((low, high));
                return Ok(());
            }
        } else if proof.page.offset != self.offset {
            return Err(Error::invalid("LFS page is not contiguous"));
        }
        *search = None;
        self.offset = proof.page.offset;
        self.index = 0;
        while let Some(reference) = proof.page.chunks.get(self.index)
            && self.offset + u64::from(reference.bytes) <= self.start
        {
            self.offset += u64::from(reference.bytes);
            self.index += 1;
        }
        *page = Some(proof.page);
        Ok(())
    }

    fn skip_to_start(&mut self, chunks: &[ChunkRef]) {
        while let Some(reference) = chunks.get(self.index)
            && self.offset + u64::from(reference.bytes) <= self.start
        {
            self.offset += u64::from(reference.bytes);
            self.index += 1;
        }
    }

    fn next_ref(&self) -> Option<ChunkRef> {
        if self.start == self.end || self.offset >= self.end {
            return None;
        }
        match &self.manifest {
            DownloadManifest::Legacy(chunks) => chunks.get(self.index).copied(),
            DownloadManifest::Paged {
                page: Some(page), ..
            } => page.chunks.get(self.index).copied(),
            _ => None,
        }
    }
}

fn validate_range(pointer: LfsPointer, range: Option<(u64, u64)>) -> Result<(u64, u64)> {
    let (start, length) = range.unwrap_or((0, pointer.bytes));
    let end = start
        .checked_add(length)
        .filter(|end| *end <= pointer.bytes)
        .ok_or_else(|| Error::invalid("LFS range is outside the file"))?;
    Ok((start, end))
}

#[cfg(not(target_arch = "wasm32"))]
fn space_scope(space: crate::SpaceId) -> Result<String> {
    use sha2::{Digest, Sha256};
    Ok(hex::encode(Sha256::digest(crate::protocol::encode(
        &space,
    )?)))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::protocol::{TAG_BYTES, encode};
    use crate::server::MAX_REQUEST_BYTES;

    #[test]
    fn one_gib_minimum_chunk_manifest_and_maximum_ciphertext_fit_http_bounds() {
        let identity = Identity::generate().unwrap();
        let space = SpaceId::generate(identity.member()).unwrap();
        let id = LfsId([0xff; 32]);
        let pointer = LfsPointer {
            id,
            epoch: 1,
            bytes: V1_MAX_BYTES,
            version: 1,
        };
        let chunks = (0..MAX_CHUNKS)
            .map(|index| {
                let mut id = id;
                id.0[..8].copy_from_slice(&(index as u64).to_le_bytes());
                ChunkRef {
                    id,
                    bytes: MIN_CHUNK as u32,
                }
            })
            .collect();
        let manifest = Manifest {
            pointer,
            previous: None,
            chunks,
        };
        manifest.validate().unwrap();
        let begin = identity
            .sign(space, Command::Lfs(LfsCommand::Begin(manifest)))
            .unwrap();
        assert!(encode(&begin).unwrap().len() as u64 <= MAX_REQUEST_BYTES);

        let blob = LfsBlob {
            nonce: [0xff; 24],
            bytes: vec![0xff; MAX_CHUNK + TAG_BYTES],
        };
        let request = identity
            .sign(space, Command::Lfs(LfsCommand::Put { pointer, id, blob }))
            .unwrap();
        assert!(encode(&request).unwrap().len() as u64 <= MAX_REQUEST_BYTES);
    }
}
