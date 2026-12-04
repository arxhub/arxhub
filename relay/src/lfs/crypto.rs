use super::paged::PagedManifest;
use super::{ChunkRef, LfsBlob, LfsCommand, LfsId, LfsPointer, Manifest, SignedManifest};
use crate::protocol::{Ciphertext, Command, encode};
use crate::{Error, Result, SpaceId, SpaceKey};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use zeroize::ZeroizeOnDrop;

pub(super) fn verify_manifest<'a>(
    space: SpaceId,
    pointer: LfsPointer,
    keys: &Keys,
    signed: &'a SignedManifest,
) -> Result<&'a Manifest> {
    let claim = &signed.request.claim;
    signed.request.verify()?;
    let Command::Lfs(LfsCommand::Begin(manifest)) = &claim.command else {
        return Err(Error::Unauthorized);
    };
    if claim.space != space
        || manifest.pointer != pointer
        || signed.author_grant.member_grant(space, claim.actor)?.0 != pointer.epoch
    {
        return Err(Error::Unauthorized);
    }
    manifest.validate()?;
    if keys.manifest_id(
        pointer.epoch,
        pointer.bytes,
        manifest.previous,
        &manifest.chunks,
    )? != pointer.id
    {
        return Err(Error::Crypto);
    }
    Ok(manifest)
}

pub(super) fn verify_paged_manifest(
    space: SpaceId,
    pointer: LfsPointer,
    keys: &Keys,
    signed: &SignedManifest,
) -> Result<PagedManifest> {
    let claim = &signed.request.claim;
    signed.request.verify()?;
    let Command::Lfs(LfsCommand::BeginPaged(header)) = &claim.command else {
        return Err(Error::Unauthorized);
    };
    if claim.space != space
        || header.pointer != pointer
        || signed.author_grant.member_grant(space, claim.actor)?.0 != pointer.epoch
    {
        return Err(Error::Unauthorized);
    }
    header.validate()?;
    if keys.paged_pointer(
        pointer.epoch,
        pointer.bytes,
        header.previous,
        header.chunks,
        header.root,
    )? != pointer
    {
        return Err(Error::Crypto);
    }
    Ok(header.as_ref().clone())
}

#[derive(ZeroizeOnDrop)]
pub(super) struct Keys {
    fingerprint: [u8; 32],
    encryption: [u8; 32],
}

impl Keys {
    pub(super) fn new(space: SpaceId, key: &SpaceKey) -> Result<Self> {
        if key.space != space {
            return Err(Error::Crypto);
        }
        let salt = encode(&("arx-relay/lfs/v1", space, key.epoch()))?;
        let derived = Hkdf::<Sha256>::new(Some(&salt), &key.secret);
        let mut keys = Self {
            fingerprint: [0; 32],
            encryption: [0; 32],
        };
        derived
            .expand(b"fingerprint", &mut keys.fingerprint)
            .map_err(|_| Error::Crypto)?;
        derived
            .expand(b"encryption", &mut keys.encryption)
            .map_err(|_| Error::Crypto)?;
        Ok(keys)
    }

    pub(super) fn reference(&self, content: &[u8]) -> ChunkRef {
        ChunkRef {
            id: self.fingerprint(b"chunk", content),
            bytes: content.len() as u32,
        }
    }

    pub(super) fn chunk_seed(&self) -> u64 {
        let seed = self.fingerprint(b"boundaries", &[]);
        u64::from_le_bytes(seed.0[..8].try_into().expect("fixed FastCDC seed size"))
    }

    pub(super) fn manifest_id(
        &self,
        epoch: u64,
        bytes: u64,
        previous: Option<LfsPointer>,
        chunks: &[ChunkRef],
    ) -> Result<LfsId> {
        Ok(self.fingerprint(b"manifest", &encode(&(epoch, bytes, previous, chunks))?))
    }

    pub(super) fn paged_pointer(
        &self,
        epoch: u64,
        bytes: u64,
        previous: Option<LfsPointer>,
        chunks: u64,
        root: LfsId,
    ) -> Result<LfsPointer> {
        let id = self.fingerprint(
            b"paged-manifest",
            &encode(&(epoch, bytes, previous, chunks, root))?,
        );
        Ok(LfsPointer {
            id,
            epoch,
            bytes,
            version: 2,
        })
    }

    fn fingerprint(&self, domain: &[u8], value: &[u8]) -> LfsId {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(&self.fingerprint).expect("fixed HMAC key size");
        mac.update(domain);
        mac.update(b"\0");
        mac.update(value);
        LfsId(mac.finalize().into_bytes().into())
    }

    pub(super) fn encrypt(
        &self,
        space: SpaceId,
        epoch: u64,
        reference: ChunkRef,
        bytes: &[u8],
    ) -> Result<LfsBlob> {
        let context = encode(&("arx-relay/lfs/chunk/v1", space, epoch, reference))?;
        let Ciphertext { nonce, bytes } = Ciphertext::seal(&self.encryption, &context, bytes)?;
        Ok(LfsBlob { nonce, bytes })
    }

    pub(super) fn decrypt(
        &self,
        space: SpaceId,
        epoch: u64,
        reference: ChunkRef,
        blob: LfsBlob,
    ) -> Result<Vec<u8>> {
        let context = encode(&("arx-relay/lfs/chunk/v1", space, epoch, reference))?;
        let bytes = Ciphertext {
            nonce: blob.nonce,
            bytes: blob.bytes,
        }
        .open(&self.encryption, &context)?;
        if self.reference(&bytes) != reference {
            return Err(Error::Crypto);
        }
        Ok(bytes)
    }
}
