mod attachment;
mod lfs;
mod protocol;

#[cfg(not(target_arch = "wasm32"))]
mod server;

pub use attachment::{
    ATTACHMENT_CHUNK_BYTES, ATTACHMENT_MAX_BYTES, AttachmentChunk, AttachmentResponse,
    AttachmentStatus, AttachmentVersion, decrypt_attachment_chunk,
};
#[cfg(not(target_arch = "wasm32"))]
pub use lfs::client::{LfsClient, TransferStats};
pub use lfs::upload::PreparedUpload;
pub use lfs::{LFS_MAX_BYTES, LfsDownload, LfsPointer, LfsResponse};
pub use protocol::{
    ClientProfile, DeviceBinding, EncryptedChange, Identity, IdentitySecret, Member, Response,
    SignedRequest, Snapshot, SpaceId, SpaceKey, decrypt_change,
};
#[cfg(not(target_arch = "wasm32"))]
pub use server::{Relay, send};

use serde::{Deserialize, Serialize};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error, Serialize, Deserialize)]
pub enum Error {
    #[error("request is unauthorized")]
    Unauthorized,
    #[error("relay resource was not found")]
    NotFound,
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Invalid(String),
    #[error("cryptographic operation failed")]
    Crypto,
    #[error("{0}")]
    Unavailable(String),
}

impl Error {
    fn conflict(message: &str) -> Self {
        Self::Conflict(message.into())
    }

    fn invalid(message: &str) -> Self {
        Self::Invalid(message.into())
    }
}
