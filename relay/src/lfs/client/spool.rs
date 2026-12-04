use crate::server::unavailable;
use crate::{Error, Result};
use fastcdc::v2020::{Normalization, StreamCDC};
use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};

use super::super::{
    CHUNKS_PER_PAGE, ChunkRef, LfsId, MAX_CHUNK, MIN_CHUNK, TARGET_CHUNK,
    crypto::Keys,
    paged::{ManifestPage, PageProof, empty_root, node_digest},
};

const HASH_BYTES: u64 = 32;
const REF_BYTES: u64 = 8 + HASH_BYTES + 4;

pub(super) struct UploadSpool {
    refs: File,
    tree: MerkleSpool,
    pub(super) bytes: u64,
    pub(super) chunks: u64,
}

impl UploadSpool {
    pub(super) fn build(source: &mut File, keys: &Keys) -> Result<Self> {
        let mut refs = BufWriter::new(tempfile::tempfile().map_err(unavailable)?);
        let mut leaves = BufWriter::new(tempfile::tempfile().map_err(unavailable)?);
        let mut page = ManifestPage {
            index: 0,
            offset: 0,
            chunks: Vec::with_capacity(CHUNKS_PER_PAGE),
        };
        let mut bytes = 0u64;
        let mut chunks = 0u64;
        for chunk in StreamCDC::with_level_and_seed(
            source,
            MIN_CHUNK,
            TARGET_CHUNK,
            MAX_CHUNK,
            Normalization::Level1,
            keys.chunk_seed(),
        ) {
            let chunk = chunk.map_err(unavailable)?;
            let reference = keys.reference(&chunk.data);
            refs.write_all(&bytes.to_le_bytes()).map_err(unavailable)?;
            refs.write_all(&reference.id.0).map_err(unavailable)?;
            refs.write_all(&reference.bytes.to_le_bytes())
                .map_err(unavailable)?;
            bytes = bytes
                .checked_add(u64::from(reference.bytes))
                .ok_or_else(|| {
                    Error::invalid("LFS file length overflows its wire representation")
                })?;
            chunks += 1;
            page.chunks.push(reference);
            if page.chunks.len() == CHUNKS_PER_PAGE {
                leaves.write_all(&page.digest()?.0).map_err(unavailable)?;
                page.index += 1;
                page.offset = bytes;
                page.chunks.clear();
            }
        }
        if !page.chunks.is_empty() {
            leaves.write_all(&page.digest()?.0).map_err(unavailable)?;
            page.index += 1;
        }
        let refs = refs
            .into_inner()
            .map_err(|error| unavailable(error.into_error()))?;
        let leaves = leaves
            .into_inner()
            .map_err(|error| unavailable(error.into_error()))?;
        Ok(Self {
            refs,
            tree: MerkleSpool::build(leaves, page.index)?,
            bytes,
            chunks,
        })
    }

    pub(super) fn root(&mut self) -> Result<LfsId> {
        self.tree.root()
    }

    pub(super) fn page_count(&self) -> u64 {
        self.chunks.div_ceil(CHUNKS_PER_PAGE as u64)
    }

    pub(super) fn proof(&mut self, index: u64) -> Result<PageProof> {
        let first = index * CHUNKS_PER_PAGE as u64;
        let count = (self.chunks - first).min(CHUNKS_PER_PAGE as u64) as usize;
        self.refs
            .seek(SeekFrom::Start(first * REF_BYTES))
            .map_err(unavailable)?;
        let mut record = [0; REF_BYTES as usize];
        let mut chunks = Vec::with_capacity(count);
        let mut offset = 0;
        for item in 0..count {
            self.refs.read_exact(&mut record).map_err(unavailable)?;
            if item == 0 {
                offset = u64::from_le_bytes(record[..8].try_into().expect("fixed byte offset"));
            }
            chunks.push(ChunkRef {
                id: LfsId(record[8..40].try_into().expect("fixed hash size")),
                bytes: u32::from_le_bytes(record[40..].try_into().expect("fixed chunk length")),
            });
        }
        Ok(PageProof {
            page: ManifestPage {
                index,
                offset,
                chunks,
            },
            siblings: self.tree.proof(index)?,
        })
    }
}

struct Level {
    offset: u64,
    count: u64,
}

struct MerkleSpool {
    file: File,
    levels: Vec<Level>,
}

impl MerkleSpool {
    fn build(file: File, count: u64) -> Result<Self> {
        // Keep only level offsets in memory. All hashes and references stay in temporary files.
        let mut tree = Self {
            file,
            levels: vec![Level { offset: 0, count }],
        };
        while let Some(&Level { offset, count }) = tree.levels.last()
            && count > 1
        {
            let next_offset = offset + count * HASH_BYTES;
            for left_index in (0..count).step_by(2) {
                let left = tree.node(offset, left_index)?;
                let right = if left_index + 1 == count {
                    left
                } else {
                    tree.node(offset, left_index + 1)?
                };
                let parent = node_digest(left, right);
                tree.file
                    .seek(SeekFrom::Start(next_offset + (left_index / 2) * HASH_BYTES))
                    .map_err(unavailable)?;
                tree.file.write_all(&parent.0).map_err(unavailable)?;
            }
            tree.levels.push(Level {
                offset: next_offset,
                count: count.div_ceil(2),
            });
        }
        Ok(tree)
    }

    fn node(&mut self, offset: u64, index: u64) -> Result<LfsId> {
        let mut hash = [0; HASH_BYTES as usize];
        self.file
            .seek(SeekFrom::Start(offset + index * HASH_BYTES))
            .map_err(unavailable)?;
        self.file.read_exact(&mut hash).map_err(unavailable)?;
        Ok(LfsId(hash))
    }

    fn root(&mut self) -> Result<LfsId> {
        let &Level { offset, count } = self.levels.last().expect("at least the leaf level");
        if count == 0 {
            Ok(empty_root())
        } else {
            self.node(offset, 0)
        }
    }

    fn proof(&mut self, mut index: u64) -> Result<Vec<LfsId>> {
        let mut proof = Vec::with_capacity(self.levels.len() - 1);
        for level in 0..self.levels.len() - 1 {
            let Level { offset, count } = self.levels[level];
            proof.push(self.node(offset, (index ^ 1).min(count - 1))?);
            index /= 2;
        }
        Ok(proof)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_root_and_proofs_duplicate_the_odd_leaf() -> Result<()> {
        let mut file = tempfile::tempfile().map_err(unavailable)?;
        let leaves = [LfsId([1; 32]), LfsId([2; 32]), LfsId([3; 32])];
        for leaf in leaves {
            file.write_all(&leaf.0).map_err(unavailable)?;
        }
        let mut tree = MerkleSpool::build(file, 3)?;
        let left = node_digest(leaves[0], leaves[1]);
        let right = node_digest(leaves[2], leaves[2]);
        assert_eq!(tree.root()?, node_digest(left, right));
        assert_eq!(tree.proof(0)?, [leaves[1], right]);
        assert_eq!(tree.proof(1)?, [leaves[0], right]);
        assert_eq!(tree.proof(2)?, [leaves[2], left]);
        let mut empty = MerkleSpool::build(tempfile::tempfile().map_err(unavailable)?, 0)?;
        assert_eq!(empty.root()?, empty_root());
        Ok(())
    }
}
