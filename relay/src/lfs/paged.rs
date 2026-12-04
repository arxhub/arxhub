use super::{CHUNKS_PER_PAGE, ChunkRef, LfsId, LfsPointer, MAX_CHUNK, MIN_CHUNK};
use crate::protocol::encode;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct PagedManifest {
    pub(super) pointer: LfsPointer,
    pub(super) previous: Option<LfsPointer>,
    pub(super) chunks: u64,
    pub(super) root: LfsId,
}

impl PagedManifest {
    pub(super) fn pages(&self) -> u64 {
        self.chunks.div_ceil(CHUNKS_PER_PAGE as u64)
    }

    pub(super) fn validate(&self) -> Result<()> {
        self.pointer.validate()?;
        if !self.pointer.is_paged() {
            return Err(Error::invalid(
                "paged LFS manifest requires a version-two pointer",
            ));
        }
        if let Some(previous) = self.previous {
            previous.validate()?;
            if previous.id == self.pointer.id || previous.epoch > self.pointer.epoch {
                return Err(Error::invalid("invalid previous LFS version"));
            }
        }
        let bytes = u128::from(self.pointer.bytes());
        let chunks = u128::from(self.chunks);
        if chunks == 0 {
            if bytes != 0 || self.root != empty_root() {
                return Err(Error::invalid("invalid empty LFS manifest"));
            }
        } else if self.root == empty_root()
            || bytes < (chunks - 1) * MIN_CHUNK as u128 + 1
            || bytes > chunks * MAX_CHUNK as u128
        {
            return Err(Error::invalid(
                "LFS header counts cannot represent this file size",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct ManifestPage {
    pub(super) index: u64,
    pub(super) offset: u64,
    pub(super) chunks: Vec<ChunkRef>,
}

impl ManifestPage {
    pub(super) fn digest(&self) -> Result<LfsId> {
        Ok(LfsId(
            Sha256::digest(encode(&("arx-relay/lfs/page/v2", self))?).into(),
        ))
    }

    fn validate(&self, header: &PagedManifest) -> Result<u64> {
        if self.index >= header.pages() {
            return Err(Error::invalid("LFS page index is outside the manifest"));
        }
        let previous_count = self.index * CHUNKS_PER_PAGE as u64;
        let expected = (header.chunks - previous_count).min(CHUNKS_PER_PAGE as u64);
        if self.chunks.len() as u64 != expected {
            return Err(Error::invalid(
                "LFS page contains the wrong number of chunks",
            ));
        }
        let previous_bytes = u128::from(self.offset);
        if previous_bytes < u128::from(previous_count) * MIN_CHUNK as u128
            || previous_bytes > u128::from(previous_count) * MAX_CHUNK as u128
        {
            return Err(Error::invalid(
                "LFS page offset is inconsistent with its index",
            ));
        }
        let mut lengths = HashMap::with_capacity(self.chunks.len());
        let mut page_bytes = 0u64;
        for (index, reference) in self.chunks.iter().enumerate() {
            let bytes = reference.bytes as usize;
            let is_last = previous_count + index as u64 + 1 == header.chunks;
            if bytes == 0
                || bytes > MAX_CHUNK
                || (bytes < MIN_CHUNK && !is_last)
                || lengths
                    .insert(reference.id, reference.bytes)
                    .is_some_and(|known| known != reference.bytes)
            {
                return Err(Error::invalid("invalid chunk reference in LFS page"));
            }
            page_bytes += u64::from(reference.bytes);
        }
        let end = self
            .offset
            .checked_add(page_bytes)
            .filter(|end| *end <= header.pointer.bytes())
            .ok_or_else(|| Error::invalid("LFS page extends beyond the file"))?;
        let leftover_bytes = u128::from(header.pointer.bytes() - end);
        let leftover_chunks = u128::from(header.chunks - previous_count - expected);
        if (leftover_chunks == 0 && leftover_bytes != 0)
            || (leftover_chunks != 0
                && (leftover_bytes < (leftover_chunks - 1) * MIN_CHUNK as u128 + 1
                    || leftover_bytes > leftover_chunks * MAX_CHUNK as u128))
        {
            return Err(Error::invalid("LFS page ends at an inconsistent offset"));
        }
        Ok(end)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PageProof {
    pub(super) page: ManifestPage,
    pub(super) siblings: Vec<LfsId>,
}

impl PageProof {
    pub(super) fn verify(&self, header: &PagedManifest) -> Result<u64> {
        let end = self.page.validate(header)?;
        let mut width = header.pages();
        let expected_levels = if width == 1 {
            0
        } else {
            u64::BITS - (width - 1).leading_zeros()
        };
        if self.siblings.len() != expected_levels as usize {
            return Err(Error::Crypto);
        }
        let mut index = self.page.index;
        let mut digest = self.page.digest()?;
        for &sibling in &self.siblings {
            digest = if index.is_multiple_of(2) {
                if index + 1 == width && digest != sibling {
                    return Err(Error::Crypto);
                }
                node_digest(digest, sibling)
            } else {
                node_digest(sibling, digest)
            };
            width = width.div_ceil(2);
            index /= 2;
        }
        if digest != header.root {
            return Err(Error::Crypto);
        }
        Ok(end)
    }
}

pub(super) fn empty_root() -> LfsId {
    LfsId(Sha256::digest(b"arx-relay/lfs/empty/v2").into())
}

pub(super) fn node_digest(left: LfsId, right: LfsId) -> LfsId {
    let mut sha = Sha256::new();
    sha.update(b"arx-relay/lfs/node/v2\0");
    sha.update(left.0);
    sha.update(right.0);
    LfsId(sha.finalize().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(index: u64, count: usize) -> ManifestPage {
        ManifestPage {
            index,
            offset: index * CHUNKS_PER_PAGE as u64 * MAX_CHUNK as u64,
            chunks: vec![
                ChunkRef {
                    id: LfsId([7; 32]),
                    bytes: MAX_CHUNK as u32
                };
                count
            ],
        }
    }

    #[test]
    fn proofs_bind_odd_leaf_offsets_order_and_page_limits() {
        let first = page(0, CHUNKS_PER_PAGE);
        let second = page(1, CHUNKS_PER_PAGE);
        let last = page(2, 1);
        let left = node_digest(first.digest().unwrap(), second.digest().unwrap());
        let last_digest = last.digest().unwrap();
        let header = PagedManifest {
            pointer: LfsPointer {
                id: LfsId([5; 32]),
                epoch: 1,
                bytes: last.offset + MAX_CHUNK as u64,
                version: 2,
            },
            previous: None,
            chunks: (CHUNKS_PER_PAGE * 2 + 1) as u64,
            root: node_digest(left, node_digest(last_digest, last_digest)),
        };
        header.validate().unwrap();
        let proof = PageProof {
            page: last,
            siblings: vec![last_digest, left],
        };
        assert_eq!(proof.verify(&header).unwrap(), header.pointer.bytes());

        let mut bad = proof.clone();
        bad.siblings[0] = left;
        assert!(bad.verify(&header).is_err());
        let mut bad = proof.clone();
        bad.page.offset -= 1;
        assert!(bad.verify(&header).is_err());
        let mut bad = proof.clone();
        bad.page.chunks[0].id = LfsId([6; 32]);
        assert!(bad.verify(&header).is_err());
        let mut bad = proof;
        bad.page.chunks.push(bad.page.chunks[0]);
        assert!(bad.verify(&header).is_err());
    }

    #[test]
    fn v2_supports_large_sizes_while_v1_wire_stays_canonical() {
        let bytes = 12 * 1024 * 1024 * 1024u64;
        let header = PagedManifest {
            pointer: LfsPointer {
                id: LfsId([3; 32]),
                epoch: 1,
                bytes,
                version: 2,
            },
            previous: None,
            chunks: bytes / MAX_CHUNK as u64,
            root: LfsId([4; 32]),
        };
        header.validate().unwrap();
        assert_eq!(header.pages(), 48);
        assert_eq!(
            header.pointer.to_string().parse::<LfsPointer>().unwrap(),
            header.pointer
        );
        let old_json = format!(r#"{{"id":"{}","epoch":7,"bytes":42}}"#, LfsId([9; 32]));
        let old: LfsPointer = serde_json::from_str(&old_json).unwrap();
        assert_eq!(serde_json::to_string(&old).unwrap(), old_json);
        assert!(old.to_string().starts_with("arx-lfs-v1:"));
    }
}
