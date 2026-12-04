mod spool;

use super::{
    LfsBlob, LfsCommand, LfsDownload, LfsPointer, LfsResponse,
    crypto::Keys,
    paged::PagedManifest,
    space_scope,
    store::{read_blob, store_blob},
};
use crate::protocol::Command;
use crate::server::{http_agent, send_on, sync_parent, unavailable};
use crate::{Error, Identity, Response, Result, SpaceId, SpaceKey};
use spool::UploadSpool;
use std::collections::HashSet;
use std::fs::{self, File, Metadata};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Duration;

pub struct LfsClient<'a> {
    url: &'a str,
    identity: &'a Identity,
    space: SpaceId,
    agent: ureq::Agent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TransferStats {
    pub total_chunks: u64,
    pub transferred_chunks: u64,
    pub transferred_bytes: u64,
    pub transferred_ciphertext_bytes: u64,
}

impl TransferStats {
    fn record(&mut self, plaintext_bytes: u32, blob: &LfsBlob) {
        self.transferred_chunks += 1;
        self.transferred_bytes += u64::from(plaintext_bytes);
        self.transferred_ciphertext_bytes = self
            .transferred_ciphertext_bytes
            .saturating_add((blob.nonce.len() + blob.bytes.len()) as u64);
    }
}

impl<'a> LfsClient<'a> {
    pub fn new(url: &'a str, identity: &'a Identity, space: SpaceId) -> Self {
        Self {
            url,
            identity,
            space,
            agent: http_agent(Duration::from_secs(60)),
        }
    }

    pub fn put_file(
        &self,
        key: &SpaceKey,
        source: &Path,
        previous: Option<LfsPointer>,
    ) -> Result<(LfsPointer, TransferStats)> {
        let keys = Keys::new(self.space, key)?;
        let mut file = File::open(source).map_err(unavailable)?;
        let metadata = file.metadata().map_err(unavailable)?;
        if !metadata.is_file() {
            return Err(Error::invalid("LFS source must be a regular file"));
        }

        let mut spool = UploadSpool::build(&mut file, &keys)?;
        verify_source(&file, &metadata, spool.bytes)?;
        let root = spool.root()?;
        let pointer = keys.paged_pointer(key.epoch(), spool.bytes, previous, spool.chunks, root)?;
        let manifest = PagedManifest {
            pointer,
            previous,
            chunks: spool.chunks,
            root,
        };
        let Response::Lfs(LfsResponse::Progress(next_page)) =
            self.request(LfsCommand::BeginPaged(Box::new(manifest)))?
        else {
            return Err(Error::invalid("expected paged LFS upload status"));
        };
        if next_page > spool.page_count() {
            return Err(Error::invalid("invalid LFS upload position"));
        }

        let mut stats = TransferStats {
            total_chunks: spool.chunks,
            ..TransferStats::default()
        };
        let mut bytes = Vec::new();
        for page in next_page..spool.page_count() {
            let proof = spool.proof(page)?;
            let mut offset = proof.page.offset;
            let refs = proof.page.chunks.clone();
            let Response::Lfs(LfsResponse::Missing(missing)) =
                self.request(LfsCommand::StagePage { pointer, proof })?
            else {
                return Err(Error::invalid("expected LFS page upload status"));
            };
            let mut missing: HashSet<_> = missing.into_iter().collect();
            for reference in refs {
                if missing.remove(&reference.id) {
                    bytes.resize(reference.bytes as usize, 0);
                    file.seek(SeekFrom::Start(offset)).map_err(unavailable)?;
                    file.read_exact(&mut bytes).map_err(unavailable)?;
                    if keys.reference(&bytes) != reference {
                        return Err(Error::conflict("LFS source changed while uploading"));
                    }
                    let blob = keys.encrypt(self.space, pointer.epoch(), reference, &bytes)?;
                    stats.record(reference.bytes, &blob);
                    self.accept(LfsCommand::PutPageBlob {
                        pointer,
                        page,
                        id: reference.id,
                        blob,
                    })?;
                }
                offset += u64::from(reference.bytes);
            }
            if !missing.is_empty() {
                return Err(Error::invalid(
                    "relay requested chunks outside the LFS page",
                ));
            }
            self.accept(LfsCommand::CommitPage { pointer, page })?;
        }
        verify_source(&file, &metadata, spool.bytes)?;
        self.accept(LfsCommand::Finish(pointer))?;
        Ok((pointer, stats))
    }

    pub fn get_file(
        &self,
        key: &SpaceKey,
        pointer: LfsPointer,
        target: &Path,
        range: Option<(u64, u64)>,
        cache: &Path,
    ) -> Result<TransferStats> {
        let mut stream = LfsDownload::new(self.identity, self.space, key, pointer, range)?;
        if target.try_exists().map_err(unavailable)? {
            return Err(Error::conflict("LFS output file already exists"));
        }
        let cache = cache
            .join(space_scope(self.space)?)
            .join(pointer.epoch().to_string());
        fs::create_dir_all(&cache).map_err(unavailable)?;
        let parent = target
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let mut output = tempfile::NamedTempFile::new_in(parent).map_err(unavailable)?;
        let mut stats = TransferStats::default();
        loop {
            let Some(id) = stream.pending_chunk_id() else {
                let Some(request) = stream.next_request()? else {
                    break;
                };
                stream.accept(send_on(&self.agent, self.url, &request)?)?;
                continue;
            };
            let plaintext_bytes = stream
                .pending_chunk_bytes()
                .expect("pending chunk has a size");
            stats.total_chunks += 1;
            let cache_path = cache.join(id.to_string());
            let chunk = if let Some(blob) = read_blob(&cache_path)? {
                stream.accept(Response::Lfs(LfsResponse::Blob(blob)))?
            } else {
                let request = stream.next_request()?.expect("pending chunk has a request");
                let Response::Lfs(LfsResponse::Blob(blob)) =
                    send_on(&self.agent, self.url, &request)?
                else {
                    return Err(Error::invalid("expected an encrypted LFS chunk"));
                };
                let bytes = stream.accept(Response::Lfs(LfsResponse::Blob(blob.clone())))?;
                store_blob(&cache_path, &blob)?;
                stats.record(plaintext_bytes, &blob);
                bytes
            };
            let chunk = chunk.ok_or_else(|| Error::invalid("LFS chunk did not contain data"))?;
            output.write_all(&chunk).map_err(unavailable)?;
        }
        let expected = range.map_or(pointer.bytes(), |(_, length)| length);
        if output.as_file().metadata().map_err(unavailable)?.len() != expected {
            return Err(Error::invalid("incomplete LFS download"));
        }
        output.as_file().sync_all().map_err(unavailable)?;
        output.persist_noclobber(target).map_err(unavailable)?;
        sync_parent(target)?;
        Ok(stats)
    }

    fn request(&self, command: LfsCommand) -> Result<Response> {
        let request = self.identity.sign(self.space, Command::Lfs(command))?;
        send_on(&self.agent, self.url, &request)
    }

    fn accept(&self, command: LfsCommand) -> Result<()> {
        if matches!(self.request(command)?, Response::Accepted) {
            Ok(())
        } else {
            Err(Error::invalid("expected LFS acceptance"))
        }
    }
}

fn verify_source(file: &File, original: &Metadata, bytes: u64) -> Result<()> {
    let current = file.metadata().map_err(unavailable)?;
    if original.len() != bytes
        || current.len() != bytes
        || current.modified().map_err(unavailable)? != original.modified().map_err(unavailable)?
    {
        return Err(Error::conflict("LFS source changed while uploading"));
    }
    Ok(())
}
