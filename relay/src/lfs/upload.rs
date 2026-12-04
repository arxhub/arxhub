//! A paged upload that can rewind by reopening a sequential source such as a ZIP member.
use super::{
    CHUNKS_PER_PAGE, Command, LfsCommand, LfsId, LfsPointer, LfsResponse, MAX_CHUNK, MIN_CHUNK,
    TARGET_CHUNK,
    crypto::Keys,
    paged::{ManifestPage, PageProof, PagedManifest, empty_root, node_digest},
};
use crate::{Error, Identity, Response, Result, SignedRequest, SpaceId, SpaceKey};
use fastcdc::v2020::{Normalization, StreamCDC};
use std::{
    collections::HashSet,
    io::{self, Read},
};

pub struct PreparedUpload {
    space: SpaceId,
    header: PagedManifest,
    pages: Vec<ManifestPage>,
    levels: Vec<Vec<LfsId>>,
}

impl PreparedUpload {
    pub fn new(space: SpaceId, key: &SpaceKey, input: impl Read) -> Result<Self> {
        let keys = Keys::new(space, key)?;
        let mut pages = Vec::new();
        let mut bytes = 0u64;
        let mut chunks = 0u64;
        for chunk in StreamCDC::with_level_and_seed(
            input,
            MIN_CHUNK,
            TARGET_CHUNK,
            MAX_CHUNK,
            Normalization::Level1,
            keys.chunk_seed(),
        ) {
            let chunk = chunk.map_err(read_error)?;
            if chunks.is_multiple_of(CHUNKS_PER_PAGE as u64) {
                pages.push(ManifestPage {
                    index: pages.len() as u64,
                    offset: bytes,
                    chunks: Vec::new(),
                });
            }
            let reference = keys.reference(&chunk.data);
            bytes = bytes
                .checked_add(u64::from(reference.bytes))
                .ok_or_else(|| {
                    Error::invalid("LFS file length overflows its wire representation")
                })?;
            chunks += 1;
            pages
                .last_mut()
                .expect("a chunk always has a page")
                .chunks
                .push(reference);
        }
        let mut levels = vec![
            pages
                .iter()
                .map(ManifestPage::digest)
                .collect::<Result<Vec<_>>>()?,
        ];
        while let Some(previous) = levels.last().filter(|level| level.len() > 1) {
            levels.push(
                previous
                    .chunks(2)
                    .map(|pair| node_digest(pair[0], *pair.get(1).unwrap_or(&pair[0])))
                    .collect(),
            );
        }
        let root = levels
            .last()
            .and_then(|level| level.first())
            .copied()
            .unwrap_or_else(empty_root);
        let pointer = keys.paged_pointer(key.epoch(), bytes, None, chunks, root)?;
        let header = PagedManifest {
            pointer,
            previous: None,
            chunks,
            root,
        };
        Ok(Self {
            space,
            header,
            pages,
            levels,
        })
    }

    pub fn pointer(&self) -> LfsPointer {
        self.header.pointer
    }

    pub async fn put(
        &self,
        identity: &Identity,
        key: &SpaceKey,
        mut input: impl Read,
        mut send: impl AsyncFnMut(SignedRequest) -> Result<Response>,
    ) -> Result<LfsPointer> {
        let pointer = self.header.pointer;
        let keys = Keys::new(self.space, key)?;
        if keys.paged_pointer(
            key.epoch(),
            pointer.bytes(),
            None,
            self.header.chunks,
            self.header.root,
        )? != pointer
        {
            return Err(Error::Crypto);
        }
        let sign = |command| identity.sign(self.space, Command::Lfs(command));
        let Response::Lfs(LfsResponse::Progress(page)) =
            send(sign(LfsCommand::BeginPaged(Box::new(self.header.clone())))?).await?
        else {
            return Err(Error::invalid("expected paged LFS upload status"));
        };
        if page > self.header.pages() {
            return Err(Error::invalid("invalid LFS upload position"));
        }
        let mut bytes = Vec::new();
        let offset = self
            .pages
            .get(page as usize)
            .map_or(pointer.bytes(), |page| page.offset);
        skip(&mut input, offset)?;
        for page in &self.pages[page as usize..] {
            let mut index = page.index as usize;
            let siblings = self.levels[..self.levels.len() - 1]
                .iter()
                .map(|level| {
                    let sibling = *level.get(index ^ 1).unwrap_or(&level[index]);
                    index /= 2;
                    sibling
                })
                .collect();
            let proof = PageProof {
                page: page.clone(),
                siblings,
            };
            let Response::Lfs(LfsResponse::Missing(missing)) =
                send(sign(LfsCommand::StagePage { pointer, proof })?).await?
            else {
                return Err(Error::invalid("expected LFS page upload status"));
            };
            let mut missing: HashSet<_> = missing.into_iter().collect();
            for &reference in &page.chunks {
                if missing.remove(&reference.id) {
                    bytes.resize(reference.bytes as usize, 0);
                    input.read_exact(&mut bytes).map_err(read_error)?;
                    if keys.reference(&bytes) != reference {
                        return Err(Error::conflict("LFS source changed while uploading"));
                    }
                    let blob = keys.encrypt(self.space, pointer.epoch(), reference, &bytes)?;
                    accepted(
                        send(sign(LfsCommand::PutPageBlob {
                            pointer,
                            page: page.index,
                            id: reference.id,
                            blob,
                        })?)
                        .await?,
                    )?;
                } else {
                    skip(&mut input, u64::from(reference.bytes))?;
                }
            }
            if !missing.is_empty() {
                return Err(Error::invalid(
                    "relay requested chunks outside the LFS page",
                ));
            }
            accepted(
                send(sign(LfsCommand::CommitPage {
                    pointer,
                    page: page.index,
                })?)
                .await?,
            )?;
        }
        if input.read(&mut [0]).map_err(read_error)? != 0 {
            return Err(Error::conflict("LFS source changed while uploading"));
        }
        accepted(send(sign(LfsCommand::Finish(pointer))?).await?)?;
        Ok(pointer)
    }
}

fn read_error(error: impl std::fmt::Display) -> Error {
    Error::Unavailable(error.to_string())
}

fn skip(input: &mut impl Read, bytes: u64) -> Result<()> {
    if io::copy(&mut input.take(bytes), &mut io::sink()).map_err(read_error)? != bytes {
        return Err(Error::conflict("LFS source changed while uploading"));
    }
    Ok(())
}

fn accepted(response: Response) -> Result<()> {
    if matches!(response, Response::Accepted) {
        Ok(())
    } else {
        Err(Error::invalid("expected LFS acceptance"))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{LfsDownload, Relay};
    use std::{
        future::Future,
        pin::pin,
        task::{Context, Poll, Waker},
    };

    fn immediate<T>(future: impl Future<Output = T>) -> T {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("the in-process relay does not yield"),
        }
    }

    #[test]
    fn sequential_upload_retries_and_yields_verified_original() -> Result<()> {
        let dir = tempfile::tempdir().map_err(read_error)?;
        let mut relay = Relay::open(dir.path().join("relay.json"))?;
        let identity = Identity::generate()?;
        let space = SpaceId::generate(identity.member())?;
        let (create, key) = identity.create(space)?;
        relay.submit(create)?;
        let mut random = 107u32;
        let data: Vec<u8> = (0..3 * MAX_CHUNK)
            .map(|_| {
                random ^= random << 13;
                random ^= random >> 17;
                random ^= random << 5;
                random as u8
            })
            .collect();
        let upload = PreparedUpload::new(space, &key, data.as_slice())?;
        let mut sends = 0;
        let cut = immediate(upload.put(
            &identity,
            &key,
            data.as_slice(),
            async |request: SignedRequest| {
                if matches!(
                    request.claim.command,
                    Command::Lfs(LfsCommand::PutPageBlob { .. })
                ) {
                    sends += 1;
                    if sends == 2 {
                        return Err(Error::Unavailable("connection interrupted".into()));
                    }
                }
                relay.submit(request)
            },
        ));
        assert!(cut.is_err());
        assert_eq!(sends, 2);

        let pointer = immediate(
            upload.put(&identity, &key, data.as_slice(), async |request| {
                relay.submit(request)
            }),
        )?;
        assert_eq!(pointer, upload.pointer());
        immediate(upload.put(
            &identity,
            &key,
            data.as_slice(),
            async |request: SignedRequest| {
                assert!(!matches!(
                    request.claim.command,
                    Command::Lfs(LfsCommand::PutPageBlob { .. })
                ));
                relay.submit(request)
            },
        ))?;
        let mut download = LfsDownload::new(&identity, space, &key, pointer, None)?;
        let mut downloaded = Vec::new();
        while let Some(request) = download.next_request()? {
            if let Some(chunk) = download.accept(relay.submit(request)?)? {
                downloaded.extend(chunk);
            }
        }
        assert_eq!(data, downloaded);
        Ok(())
    }
}
