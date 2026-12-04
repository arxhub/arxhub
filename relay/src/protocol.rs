use crate::attachment::{AttachmentCommand, AttachmentResponse};
use crate::lfs::{LfsCommand, LfsResponse};
use crate::{Error, Result};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::{ZeroizeOnDrop, Zeroizing};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub(crate) signing: [u8; 32],
    pub(crate) encryption: [u8; 32],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SpaceId {
    pub(crate) owner: Member,
    nonce: [u8; 16],
}

impl SpaceId {
    pub fn owner(&self) -> Member {
        self.owner
    }

    /// Stable public namespace for object links, independent of relay URL and device.
    pub fn address(&self) -> String {
        use sha2::Digest;
        let digest = Sha256::new()
            .chain_update(self.owner.signing)
            .chain_update(self.owner.encryption)
            .chain_update(self.nonce)
            .finalize();
        format!("{digest:x}")
    }

    pub fn generate(owner: Member) -> Result<Self> {
        Ok(Self {
            owner,
            nonce: random()?,
        })
    }
}

#[derive(ZeroizeOnDrop)]
pub struct SpaceKey {
    #[zeroize(skip)]
    pub(crate) space: SpaceId,
    pub(crate) epoch: u64,
    pub(crate) secret: [u8; 32],
}

impl SpaceKey {
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    fn generate(space: SpaceId, epoch: u64) -> Result<Self> {
        Ok(Self {
            space,
            epoch,
            secret: random()?,
        })
    }
}

pub struct Identity {
    signing: SigningKey,
    encryption: StaticSecret,
}

#[derive(Serialize, Deserialize, ZeroizeOnDrop)]
pub struct IdentitySecret {
    signing: [u8; 32],
    encryption: [u8; 32],
}

#[derive(Serialize, Deserialize)]
pub struct ClientProfile {
    pub relay: String,
    pub space: SpaceId,
    pub identity: IdentitySecret,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceBinding {
    space: SpaceId,
    pub(crate) account: Member,
    pub(crate) device: Member,
    signature: Vec<u8>,
}

impl DeviceBinding {
    fn bytes(&self) -> Result<Vec<u8>> {
        encode(&("arx-relay/device/v1", self.space, self.account, self.device))
    }

    pub(crate) fn verify(&self, space: SpaceId) -> Result<()> {
        if self.space != space
            || self.account.signing == self.device.signing
            || self.account.encryption == self.device.encryption
        {
            return Err(Error::Unauthorized);
        }
        verify_signature(self.account, &self.bytes()?, &self.signature)
    }
}

impl Identity {
    pub fn generate() -> Result<Self> {
        Ok(Self {
            signing: SigningKey::from_bytes(&Zeroizing::new(random()?)),
            encryption: StaticSecret::from(random::<32>()?),
        })
    }

    pub fn member(&self) -> Member {
        Member {
            signing: self.signing.verifying_key().to_bytes(),
            encryption: PublicKey::from(&self.encryption).to_bytes(),
        }
    }

    pub fn export_secret(&self) -> IdentitySecret {
        IdentitySecret {
            signing: self.signing.to_bytes(),
            encryption: self.encryption.to_bytes(),
        }
    }

    pub fn import_secret(secret: IdentitySecret) -> Self {
        Self {
            signing: SigningKey::from_bytes(&secret.signing),
            encryption: StaticSecret::from(secret.encryption),
        }
    }

    pub fn create(&self, space: SpaceId) -> Result<(SignedRequest, SpaceKey)> {
        self.require_owner(space)?;
        let key = SpaceKey::generate(space, 1)?;
        let grant = self.wrap_key(space, &key, self.member())?;
        Ok((self.sign(space, Command::Create { grant })?, key))
    }

    pub fn grant(
        &self,
        space: SpaceId,
        key: &SpaceKey,
        recipient: Member,
    ) -> Result<SignedRequest> {
        self.require_owner(space)?;
        if key.space != space {
            return Err(Error::Crypto);
        }
        self.sign(
            space,
            Command::Grant {
                epoch: key.epoch,
                grant: self.wrap_key(space, key, recipient)?,
            },
        )
    }

    pub fn bind_device(&self, space: SpaceId, device: Member) -> Result<DeviceBinding> {
        let account = self.member();
        if account.signing == device.signing || account.encryption == device.encryption {
            return Err(Error::invalid(
                "the account and additional device must use distinct keys",
            ));
        }
        let mut binding = DeviceBinding {
            space,
            account,
            device,
            signature: Vec::new(),
        };
        binding.signature = self.signing.sign(&binding.bytes()?).to_bytes().to_vec();
        Ok(binding)
    }

    pub fn grant_device(
        &self,
        space: SpaceId,
        key: &SpaceKey,
        binding: DeviceBinding,
    ) -> Result<SignedRequest> {
        self.require_owner(space)?;
        binding.verify(space)?;
        if key.space != space {
            return Err(Error::Crypto);
        }
        self.sign(
            space,
            Command::GrantDevice {
                epoch: key.epoch,
                grant: self.wrap_key(space, key, binding.device)?,
                binding: Box::new(binding),
            },
        )
    }

    pub fn push(&self, space: SpaceId, key: &SpaceKey, payload: &[u8]) -> Result<SignedRequest> {
        if key.space != space {
            return Err(Error::Crypto);
        }
        if payload.is_empty() || payload.len() > MAX_CHANGE_BYTES {
            return Err(Error::invalid("change must contain 1–65536 bytes"));
        }
        let aad = encode(&("arx-relay/change/v1", space, self.member(), key.epoch))?;
        let data = Ciphertext::seal(&key.secret, &aad, payload)?;
        self.sign(
            space,
            Command::Push {
                epoch: key.epoch,
                data,
            },
        )
    }

    pub fn pull(&self, space: SpaceId) -> Result<SignedRequest> {
        self.sign(space, Command::Pull)
    }

    pub fn rotate(
        &self,
        space: SpaceId,
        snapshot: &Snapshot,
        revoked: Member,
    ) -> Result<(SignedRequest, SpaceKey)> {
        self.require_owner(space)?;
        self.open_key(space, snapshot)?;
        let revoked_account = snapshot.account_of(revoked);
        if revoked_account == self.member() || !snapshot.members.contains(&revoked) {
            return Err(Error::invalid(
                "choose an existing member other than the owner",
            ));
        }
        let epoch = next_epoch(snapshot.epoch)?;
        let key = SpaceKey::generate(space, epoch)?;
        let grants = snapshot
            .members
            .iter()
            .filter(|&&member| snapshot.account_of(member) != revoked_account)
            .map(|&member| self.wrap_key(space, &key, member))
            .collect::<Result<Vec<_>>>()?;
        Ok((
            self.sign(
                space,
                Command::Rotate {
                    epoch,
                    revoked,
                    grants,
                },
            )?,
            key,
        ))
    }

    pub fn open_key(&self, space: SpaceId, snapshot: &Snapshot) -> Result<SpaceKey> {
        let request = snapshot.grants.last().ok_or(Error::Unauthorized)?;
        let key = self.unwrap_key(space, request)?;
        if key.epoch == snapshot.epoch {
            Ok(key)
        } else {
            Err(Error::Unauthorized)
        }
    }

    pub fn open_keys(&self, space: SpaceId, snapshot: &Snapshot) -> Result<Vec<SpaceKey>> {
        let keys = snapshot
            .grants
            .iter()
            .map(|request| self.unwrap_key(space, request))
            .collect::<Result<Vec<_>>>()?;
        if keys.last().map(SpaceKey::epoch) == Some(snapshot.epoch)
            && keys.windows(2).all(|pair| pair[0].epoch < pair[1].epoch)
        {
            Ok(keys)
        } else {
            Err(Error::Unauthorized)
        }
    }

    fn unwrap_key(&self, space: SpaceId, request: &SignedRequest) -> Result<SpaceKey> {
        let (epoch, envelope) = request.member_grant(space, self.member())?;
        let aad = envelope.context(space, epoch)?;
        let wrapping_key = self.wrapping_key(space.owner, &aad)?;
        let plaintext = Zeroizing::new(envelope.data.open(&wrapping_key, &aad)?);
        Ok(SpaceKey {
            space,
            epoch,
            secret: plaintext.as_slice().try_into().map_err(|_| Error::Crypto)?,
        })
    }

    fn require_owner(&self, space: SpaceId) -> Result<()> {
        if self.member() == space.owner {
            Ok(())
        } else {
            Err(Error::Unauthorized)
        }
    }

    pub(crate) fn sign(&self, space: SpaceId, command: Command) -> Result<SignedRequest> {
        let claim = Claim {
            space,
            actor: self.member(),
            nonce: random()?,
            command,
        };
        let signature = self.signing.sign(&claim.bytes()?).to_bytes().to_vec();
        Ok(SignedRequest { claim, signature })
    }

    fn wrap_key(&self, space: SpaceId, key: &SpaceKey, recipient: Member) -> Result<Envelope> {
        let context = encode(&("arx-relay/key/v1", space, key.epoch, recipient))?;
        let wrapping_key = self.wrapping_key(recipient, &context)?;
        Ok(Envelope {
            recipient,
            data: Ciphertext::seal(&wrapping_key, &context, &key.secret)?,
        })
    }

    fn wrapping_key(&self, peer: Member, context: &[u8]) -> Result<Zeroizing<[u8; 32]>> {
        let shared = self
            .encryption
            .diffie_hellman(&PublicKey::from(peer.encryption));
        if !shared.was_contributory() {
            return Err(Error::Crypto);
        }
        let mut key = Zeroizing::new([0; 32]);
        Hkdf::<Sha256>::new(None, shared.as_bytes())
            .expand(context, key.as_mut())
            .map_err(|_| Error::Crypto)?;
        Ok(key)
    }
}

pub fn decrypt_change(space: SpaceId, key: &SpaceKey, change: &EncryptedChange) -> Result<Vec<u8>> {
    let request = &change.request;
    request.verify()?;
    let Command::Push { epoch, data } = &request.claim.command else {
        return Err(Error::invalid("expected an encrypted change"));
    };
    if space != request.claim.space || key.space != space || key.epoch != *epoch {
        return Err(Error::Crypto);
    }
    let (authorized_epoch, _) = change
        .author_grant
        .member_grant(space, request.claim.actor)?;
    if authorized_epoch != *epoch {
        return Err(Error::Unauthorized);
    }
    let aad = encode(&("arx-relay/change/v1", space, request.claim.actor, epoch))?;
    data.open(&key.secret, &aad)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EncryptedChange {
    pub(crate) request: SignedRequest,
    pub(crate) author_grant: SignedRequest,
}

impl EncryptedChange {
    pub fn epoch(&self) -> u64 {
        match self.request.claim.command {
            Command::Push { epoch, .. } => epoch,
            _ => 0,
        }
    }

    pub fn author(&self) -> Member {
        self.request.claim.actor
    }

    pub fn id(&self) -> [u8; 16] {
        self.request.claim.nonce
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub epoch: u64,
    pub members: Vec<Member>,
    pub changes: Vec<EncryptedChange>,
    pub(crate) grants: Vec<SignedRequest>,
    #[serde(default)]
    pub(crate) device_accounts: Vec<(Member, Member)>,
}

impl Snapshot {
    pub fn account_of(&self, device: Member) -> Member {
        self.device_accounts
            .iter()
            .find_map(|&(candidate, account)| (candidate == device).then_some(account))
            .unwrap_or(device)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Response {
    Accepted,
    Snapshot(Snapshot),
    Attachment(AttachmentResponse),
    Lfs(LfsResponse),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SignedRequest {
    pub(crate) claim: Claim,
    signature: Vec<u8>,
}

impl SignedRequest {
    pub(crate) fn verify(&self) -> Result<()> {
        verify_signature(self.claim.actor, &self.claim.bytes()?, &self.signature)
    }

    pub(crate) fn member_grant(&self, space: SpaceId, member: Member) -> Result<(u64, &Envelope)> {
        self.verify()?;
        if self.claim.space != space || self.claim.actor != space.owner {
            return Err(Error::Unauthorized);
        }
        let (epoch, envelope) = match &self.claim.command {
            Command::Create { grant } => (1, Some(grant)),
            Command::Grant { epoch, grant } => (*epoch, Some(grant)),
            Command::GrantDevice {
                epoch,
                grant,
                binding,
            } => {
                binding.verify(space)?;
                if binding.device != grant.recipient {
                    return Err(Error::Unauthorized);
                }
                (*epoch, Some(grant))
            }
            Command::Rotate { epoch, grants, .. } => (
                *epoch,
                grants.iter().find(|grant| grant.recipient == member),
            ),
            _ => return Err(Error::Unauthorized),
        };
        let envelope = envelope
            .filter(|envelope| envelope.recipient == member)
            .ok_or(Error::Unauthorized)?;
        Ok((epoch, envelope))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Claim {
    pub space: SpaceId,
    pub actor: Member,
    pub nonce: [u8; 16],
    pub command: Command,
}

impl Claim {
    pub fn bytes(&self) -> Result<Vec<u8>> {
        encode(&("arx-relay/request/v1", self))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) enum Command {
    Create {
        grant: Envelope,
    },
    Grant {
        epoch: u64,
        grant: Envelope,
    },
    GrantDevice {
        epoch: u64,
        grant: Envelope,
        binding: Box<DeviceBinding>,
    },
    Push {
        epoch: u64,
        data: Ciphertext,
    },
    Pull,
    Attachment(AttachmentCommand),
    Lfs(LfsCommand),
    Rotate {
        epoch: u64,
        revoked: Member,
        grants: Vec<Envelope>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Envelope {
    pub recipient: Member,
    pub data: Ciphertext,
}

impl Envelope {
    fn context(&self, space: SpaceId, epoch: u64) -> Result<Vec<u8>> {
        encode(&("arx-relay/key/v1", space, epoch, self.recipient))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Ciphertext {
    pub nonce: [u8; 24],
    pub bytes: Vec<u8>,
}

impl Ciphertext {
    pub(crate) fn seal(key: &[u8; 32], aad: &[u8], plaintext: &[u8]) -> Result<Self> {
        let nonce = random()?;
        let bytes = XChaCha20Poly1305::new(key.into())
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .map_err(|_| Error::Crypto)?;
        Ok(Self { nonce, bytes })
    }

    pub(crate) fn open(&self, key: &[u8; 32], aad: &[u8]) -> Result<Vec<u8>> {
        XChaCha20Poly1305::new(key.into())
            .decrypt(
                XNonce::from_slice(&self.nonce),
                Payload {
                    msg: &self.bytes,
                    aad,
                },
            )
            .map_err(|_| Error::Crypto)
    }
}

pub(crate) const MAX_CHANGE_BYTES: usize = 64 * 1024;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const TAG_BYTES: usize = 16;

pub(crate) fn next_epoch(epoch: u64) -> Result<u64> {
    epoch
        .checked_add(1)
        .ok_or_else(|| Error::conflict("key epoch limit reached"))
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::getrandom(&mut bytes).map_err(|_| Error::Crypto)?;
    Ok(bytes)
}

pub(crate) fn encode(value: &impl Serialize) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|_| Error::invalid("could not encode the request"))
}

fn verify_signature(member: Member, bytes: &[u8], signature: &[u8]) -> Result<()> {
    let key = VerifyingKey::from_bytes(&member.signing).map_err(|_| Error::Unauthorized)?;
    let signature = Signature::from_slice(signature).map_err(|_| Error::Unauthorized)?;
    key.verify_strict(bytes, &signature)
        .map_err(|_| Error::Unauthorized)
}
