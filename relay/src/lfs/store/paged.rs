use super::{
    LfsStore, blob_path, has_blob, load_record, missing, read_blob, reference, require_epoch,
    store_blob, write_record,
};
use crate::lfs::paged::{PageProof, PagedManifest};
use crate::lfs::{CHUNKS_PER_PAGE, LfsCommand, LfsPointer, LfsResponse, SignedManifest};
use crate::protocol::{Command, TAG_BYTES};
use crate::server::sync_parent;
use crate::{Error, Response, Result, SignedRequest};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

impl LfsStore {
    pub(super) fn apply_paged(
        &self,
        request: &SignedRequest,
        action: &LfsCommand,
        pointer: LfsPointer,
        epoch: u64,
        author_grant: &SignedRequest,
    ) -> Result<Response> {
        let space = request.claim.space;
        let scope = self.scope(space, pointer.epoch)?;
        let version = version_path(&scope, pointer);
        let path = version.join("header.json");
        let existing = load_record::<Record>(&path)?;
        if let Some(record) = &existing
            && record.header()?.pointer != pointer
        {
            return Err(Error::conflict(
                "LFS pointer does not match stored manifest",
            ));
        }

        if let LfsCommand::BeginPaged(header) = action {
            header.validate()?;
            if let Some(record) = existing {
                if record.header()? != header.as_ref() {
                    return Err(Error::conflict(
                        "LFS manifest already exists with different content",
                    ));
                }
                if !record.complete {
                    require_epoch(pointer, epoch)?;
                }
                sync_parent(&path)?;
                return Ok(Response::Lfs(LfsResponse::Progress(record.next_page)));
            }

            require_epoch(pointer, epoch)?;
            self.require_previous(space, header.previous)?;
            self.create_version_dirs(space, &scope, &version)?;
            sync_parent(&version)?;
            write_record(
                &path,
                &Record {
                    signed: SignedManifest {
                        request: request.clone(),
                        author_grant: author_grant.clone(),
                    },
                    next_page: 0,
                    next_offset: 0,
                    complete: false,
                },
            )?;
            return Ok(Response::Lfs(LfsResponse::Progress(0)));
        }

        let mut record = existing.ok_or(Error::NotFound)?;
        let header = record.header()?;

        match action {
            LfsCommand::StagePage { proof, .. } => {
                require_epoch(pointer, epoch)?;
                proof.verify(header)?;
                if proof.page.index < record.next_page {
                    return Ok(Response::Lfs(LfsResponse::Missing(Vec::new())));
                }
                record.require_next(proof.page.index, proof.page.offset)?;
                let path = page_path(&version, proof.page.index);
                if let Some(existing) = load_record::<PageProof>(&path)? {
                    if &existing != proof {
                        return Err(Error::conflict(
                            "LFS page is already staged with different content",
                        ));
                    }
                    sync_parent(&path)?;
                } else {
                    write_record(&path, proof)?;
                }
                Ok(Response::Lfs(LfsResponse::Missing(missing(
                    &scope,
                    &proof.page.chunks,
                )?)))
            }
            LfsCommand::PutPageBlob { page, id, blob, .. } => {
                require_epoch(pointer, epoch)?;
                if *page > record.next_page || *page >= header.pages() {
                    return Err(Error::conflict("chunk refers to an unstaged LFS page"));
                }
                let proof = load_page(&version, *page)?;
                let reference = reference(&proof.page.chunks, *id)?;
                if blob.bytes.len() != reference.bytes as usize + TAG_BYTES {
                    return Err(Error::invalid("encrypted LFS chunk has the wrong length"));
                }
                let path = blob_path(&scope, *id);
                if has_blob(&scope, reference)? {
                    sync_parent(&path)?;
                    return Ok(Response::Accepted);
                }
                record.require_next(*page, proof.page.offset)?;
                store_blob(&path, blob)?;
                Ok(Response::Accepted)
            }
            LfsCommand::CommitPage { page, .. } => {
                require_epoch(pointer, epoch)?;
                if *page < record.next_page {
                    sync_parent(&path)?;
                    return Ok(Response::Accepted);
                }
                if *page != record.next_page || *page >= header.pages() {
                    return Err(Error::conflict(
                        "only the next staged LFS page can be committed",
                    ));
                }
                let proof = load_page(&version, *page)?;
                record.require_next(*page, proof.page.offset)?;
                if !missing(&scope, &proof.page.chunks)?.is_empty() {
                    return Err(Error::conflict("LFS page still has missing chunks"));
                }
                record.next_offset = proof.verify(header)?;
                record.next_page += 1;
                write_record(&path, &record)?;
                Ok(Response::Accepted)
            }
            LfsCommand::Finish(_) => {
                if record.complete {
                    sync_parent(&path)?;
                    return Ok(Response::Accepted);
                }
                require_epoch(pointer, epoch)?;
                if record.next_page != header.pages() || record.next_offset != pointer.bytes() {
                    return Err(Error::conflict("LFS file still has uncommitted pages"));
                }
                record.complete = true;
                write_record(&path, &record)?;
                Ok(Response::Accepted)
            }
            LfsCommand::Open(_) => {
                record.require_complete()?;
                Ok(Response::Lfs(LfsResponse::Manifest(Box::new(
                    record.signed,
                ))))
            }
            LfsCommand::OpenPage { page, .. } => {
                record.require_complete()?;
                if *page >= header.pages() {
                    return Err(Error::NotFound);
                }
                Ok(Response::Lfs(LfsResponse::Page(load_page(
                    &version, *page,
                )?)))
            }
            LfsCommand::GetPageBlob { page, id, .. } => {
                record.require_complete()?;
                if *page >= header.pages() {
                    return Err(Error::NotFound);
                }
                let proof = load_page(&version, *page)?;
                let reference = reference(&proof.page.chunks, *id)?;
                let blob = read_blob(&blob_path(&scope, *id))?.ok_or(Error::NotFound)?;
                if blob.bytes.len() != reference.bytes as usize + TAG_BYTES {
                    return Err(Error::Unavailable("invalid stored LFS chunk".into()));
                }
                Ok(Response::Lfs(LfsResponse::Blob(blob)))
            }
            _ => Err(Error::invalid(
                "operation requires a version-one LFS pointer",
            )),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Record {
    signed: SignedManifest,
    next_page: u64,
    next_offset: u64,
    complete: bool,
}

impl Record {
    fn header(&self) -> Result<&PagedManifest> {
        match &self.signed.request.claim.command {
            Command::Lfs(LfsCommand::BeginPaged(header)) => Ok(header),
            _ => Err(Error::Unavailable("invalid stored LFS header".into())),
        }
    }

    fn require_next(&self, page: u64, offset: u64) -> Result<()> {
        if self.complete || self.next_page != page || self.next_offset != offset {
            return Err(Error::conflict(
                "LFS page does not continue the current upload",
            ));
        }
        Ok(())
    }

    fn require_complete(&self) -> Result<()> {
        if !self.complete {
            return Err(Error::NotFound);
        }
        Ok(())
    }
}

pub(super) fn committed(scope: &Path, pointer: LfsPointer) -> Result<bool> {
    let record = load_record::<Record>(&version_path(scope, pointer).join("header.json"))?
        .ok_or(Error::NotFound)?;
    Ok(record.complete && record.header()?.pointer == pointer)
}

fn version_path(scope: &Path, pointer: LfsPointer) -> PathBuf {
    scope.join("paged").join(pointer.id.to_string())
}

fn page_path(version: &Path, page: u64) -> PathBuf {
    version.join(format!("page-{page}.json"))
}

fn load_page(version: &Path, page: u64) -> Result<PageProof> {
    let proof = load_record::<PageProof>(&page_path(version, page))?.ok_or(Error::NotFound)?;
    if proof.page.index != page
        || proof.page.chunks.len() > CHUNKS_PER_PAGE
        || proof.siblings.len() >= u64::BITS as usize
    {
        return Err(Error::Unavailable(
            "stored LFS page has invalid size or index".into(),
        ));
    }
    Ok(proof)
}
