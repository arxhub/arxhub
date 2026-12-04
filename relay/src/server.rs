use crate::attachment::storage::AttachmentStore;
use crate::lfs::{MAX_CHUNK, store::LfsStore};
use crate::protocol::{Command, Envelope, MAX_CHANGE_BYTES, TAG_BYTES, encode, next_epoch};
use crate::{EncryptedChange, Error, Member, Response, Result, SignedRequest, Snapshot, SpaceId};
use ed25519_dalek::VerifyingKey;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tiny_http::{Header, Method, Request, Server};

pub(crate) const MAX_REQUEST_BYTES: u64 = (MAX_CHUNK * 2 + 128 * 1024) as u64;
const MAX_MEMBERS: usize = 16;

pub struct Relay {
    file: PathBuf,
    state: State,
    attachments: AttachmentStore,
    lfs: LfsStore,
    _lock: File,
}

impl Relay {
    pub fn open(file: impl AsRef<Path>) -> Result<Self> {
        let file = file.as_ref().to_owned();
        fs::create_dir_all(parent(&file)).map_err(unavailable)?;
        let mut lock_path = file.as_os_str().to_owned();
        lock_path.push(".lock");
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(unavailable)?;
        lock.try_lock().map_err(unavailable)?;
        let state = match fs::read(&file) {
            Ok(data) => serde_json::from_slice(&data).map_err(unavailable)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => State::default(),
            Err(error) => return Err(unavailable(error)),
        };
        Ok(Self {
            attachments: AttachmentStore::new(&file),
            lfs: LfsStore::new(&file),
            file,
            state,
            _lock: lock,
        })
    }

    pub fn run(&mut self, server: &Server) {
        for request in server.incoming_requests() {
            self.respond(request);
        }
    }

    pub fn respond(&mut self, mut request: Request) {
        let response = match (request.method(), request.url()) {
            (&Method::Options, "/commands") => {
                tiny_http::Response::from_string("").with_status_code(204)
            }
            (&Method::Post, "/commands") => response(self.read_request(&mut request)),
            _ => response(Err(Error::NotFound)),
        }
        .with_header(header("Access-Control-Allow-Origin", "*"))
        .with_header(header("Access-Control-Allow-Methods", "POST, OPTIONS"))
        .with_header(header("Access-Control-Allow-Headers", "Content-Type"))
        .with_header(header("Cache-Control", "no-store"));
        let _ = request.respond(response);
    }

    fn read_request(&mut self, request: &mut Request) -> Result<Response> {
        let mut body = Vec::new();
        request
            .as_reader()
            .take(MAX_REQUEST_BYTES + 1)
            .read_to_end(&mut body)
            .map_err(|_| Error::invalid("could not read request body"))?;
        if body.len() as u64 > MAX_REQUEST_BYTES {
            return Err(Error::invalid("request body is too large"));
        }
        let request =
            serde_json::from_slice(&body).map_err(|_| Error::invalid("invalid request JSON"))?;
        self.submit(request)
    }

    pub fn submit(&mut self, request: SignedRequest) -> Result<Response> {
        request.verify()?;
        if let Command::Lfs(command) = &request.claim.command {
            let space = self.state.space(request.claim.space)?;
            let member = space.member(request.claim.actor)?;
            let grant = member.grants.last().ok_or(Error::Unauthorized)?;
            return self.lfs.apply(&request, command, space.epoch, grant);
        }
        if let Command::Attachment(command) = &request.claim.command {
            let space = self.state.space(request.claim.space)?;
            let member = space.member(request.claim.actor)?;
            let grant = member.grants.last().ok_or(Error::Unauthorized)?;
            return self
                .attachments
                .apply(request.clone(), command.clone(), space.epoch, grant);
        }
        if matches!(request.claim.command, Command::Pull) {
            return Ok(Response::Snapshot(self.state.snapshot(&request)?));
        }

        let mut next = self.state.clone();
        if next.apply(request)? {
            commit(&self.file, &next)?;
            self.state = next;
        }
        sync_parent(&self.file)?;
        Ok(Response::Accepted)
    }
}

pub fn send(url: &str, request: &SignedRequest) -> Result<Response> {
    send_on(&http_agent(Duration::from_secs(5)), url, request)
}

pub(crate) fn http_agent(timeout: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_global(Some(timeout))
        .build();
    ureq::Agent::new_with_config(config)
}

pub(crate) fn send_on(agent: &ureq::Agent, url: &str, request: &SignedRequest) -> Result<Response> {
    let body = encode(request)?;
    let mut response = agent
        .post(url)
        .header("Content-Type", "application/json")
        .send(body.as_slice())
        .map_err(unavailable)?;
    if response.status().is_success() {
        response.body_mut().read_json().map_err(unavailable)
    } else {
        Err(response.body_mut().read_json().map_err(unavailable)?)
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct State {
    spaces: Vec<Space>,
}

impl State {
    fn space(&self, id: SpaceId) -> Result<&Space> {
        self.spaces
            .iter()
            .find(|space| space.id == id)
            .ok_or(Error::NotFound)
    }

    fn snapshot(&self, request: &SignedRequest) -> Result<Snapshot> {
        let claim = &request.claim;
        let space = self.space(claim.space)?;
        let member = space.member(claim.actor)?;
        Ok(Snapshot {
            epoch: space.epoch,
            members: space.members.iter().map(|member| member.identity).collect(),
            grants: member.grants.clone(),
            changes: space.changes.clone(),
            device_accounts: space
                .members
                .iter()
                .filter_map(|member| member.account.map(|account| (member.identity, account)))
                .collect(),
        })
    }

    fn apply(&mut self, request: SignedRequest) -> Result<bool> {
        let claim = &request.claim;
        let receipt = Receipt {
            actor: claim.actor,
            nonce: claim.nonce,
            digest: Sha256::digest(claim.bytes()?).into(),
        };
        let space = self.spaces.iter_mut().find(|space| space.id == claim.space);
        match (&claim.command, space) {
            (Command::Create { grant }, None) => {
                if claim.actor != claim.space.owner || grant.recipient != claim.actor {
                    return Err(Error::Unauthorized);
                }
                validate_grant(grant)?;
                self.spaces.push(Space {
                    id: claim.space,
                    epoch: 1,
                    members: vec![ActiveMember {
                        identity: claim.actor,
                        grants: vec![request],
                        account: None,
                    }],
                    changes: Vec::new(),
                    receipts: vec![receipt],
                });
                Ok(true)
            }
            (_, Some(space)) => space.apply(request, receipt),
            _ => Err(Error::NotFound),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Space {
    id: SpaceId,
    epoch: u64,
    members: Vec<ActiveMember>,
    changes: Vec<EncryptedChange>,
    receipts: Vec<Receipt>,
}

impl Space {
    fn member(&self, identity: Member) -> Result<&ActiveMember> {
        self.members
            .iter()
            .find(|member| member.identity == identity)
            .ok_or(Error::Unauthorized)
    }

    fn apply(&mut self, request: SignedRequest, receipt: Receipt) -> Result<bool> {
        let claim = &request.claim;
        let member = self.member(claim.actor)?;
        if let Some(previous) = self
            .receipts
            .iter()
            .find(|seen| seen.actor == receipt.actor && seen.nonce == receipt.nonce)
        {
            return if previous.digest == receipt.digest {
                Ok(false)
            } else {
                Err(Error::conflict("request ID was already used"))
            };
        }

        match &claim.command {
            Command::Create { .. } => return Err(Error::conflict("space already exists")),
            Command::Push { epoch, data } => {
                self.require_epoch(*epoch)?;
                if !(TAG_BYTES + 1..=MAX_CHANGE_BYTES + TAG_BYTES).contains(&data.bytes.len()) {
                    return Err(Error::invalid("invalid encrypted change size"));
                }
                let author_grant = member.grants.last().ok_or(Error::Unauthorized)?.clone();
                self.changes.push(EncryptedChange {
                    request,
                    author_grant,
                });
            }
            Command::Grant { epoch, grant } => {
                self.require_owner(claim.actor)?;
                self.require_epoch(*epoch)?;
                self.require_new_device(grant)?;
                self.members.push(ActiveMember {
                    identity: grant.recipient,
                    grants: vec![request],
                    account: None,
                });
            }
            Command::GrantDevice {
                epoch,
                grant,
                binding,
            } => {
                self.require_owner(claim.actor)?;
                self.require_epoch(*epoch)?;
                binding.verify(self.id)?;
                if binding.device != grant.recipient
                    || self.member(binding.account)?.account.is_some()
                {
                    return Err(Error::Unauthorized);
                }
                self.require_new_device(grant)?;
                self.members.push(ActiveMember {
                    identity: grant.recipient,
                    account: Some(binding.account),
                    grants: vec![request],
                });
            }
            Command::Rotate {
                epoch,
                revoked,
                grants,
            } => {
                self.require_owner(claim.actor)?;
                if *epoch != next_epoch(self.epoch)? {
                    return Err(Error::conflict("rotation must advance the key epoch once"));
                }
                let revoked_account = self.member(*revoked)?.account();
                if revoked_account == self.id.owner {
                    return Err(Error::conflict("the space owner cannot be revoked"));
                }
                let expected = self
                    .members
                    .iter()
                    .filter(|member| member.account() != revoked_account);
                if grants.len() != expected.clone().count()
                    || expected.clone().any(|member| {
                        grants
                            .iter()
                            .filter(|grant| grant.recipient == member.identity)
                            .count()
                            != 1
                    })
                {
                    return Err(Error::conflict(
                        "rotation must cover every remaining member once",
                    ));
                }
                for grant in grants {
                    validate_grant(grant)?;
                }
                self.members
                    .retain(|member| member.account() != revoked_account);
                for member in &mut self.members {
                    member.grants.push(request.clone());
                }
                self.epoch = *epoch;
            }
            Command::Pull | Command::Attachment(_) | Command::Lfs(_) => {
                return Err(Error::invalid("expected a collaboration write request"));
            }
        }

        self.receipts.push(receipt);
        Ok(true)
    }

    fn require_epoch(&self, epoch: u64) -> Result<()> {
        if self.epoch != epoch {
            return Err(Error::conflict("write uses a stale key epoch"));
        }
        Ok(())
    }

    fn require_new_device(&self, grant: &Envelope) -> Result<()> {
        validate_grant(grant)?;
        if self.members.len() == MAX_MEMBERS {
            return Err(Error::conflict("space has reached its device limit"));
        }
        if self.members.iter().any(|member| {
            member.identity.signing == grant.recipient.signing
                || member.identity.encryption == grant.recipient.encryption
        }) {
            return Err(Error::conflict("device is already a space member"));
        }
        Ok(())
    }

    fn require_owner(&self, actor: Member) -> Result<()> {
        if self.id.owner != actor {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct ActiveMember {
    identity: Member,
    #[serde(default)]
    account: Option<Member>,
    grants: Vec<SignedRequest>,
}

impl ActiveMember {
    fn account(&self) -> Member {
        self.account.unwrap_or(self.identity)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Receipt {
    actor: Member,
    nonce: [u8; 16],
    digest: [u8; 32],
}

fn validate_grant(grant: &Envelope) -> Result<()> {
    VerifyingKey::from_bytes(&grant.recipient.signing)
        .map_err(|_| Error::invalid("invalid member identity"))?;
    if grant.data.bytes.len() != 32 + TAG_BYTES {
        return Err(Error::invalid("invalid wrapped key size"));
    }
    Ok(())
}

pub(crate) fn commit(path: &Path, state: &impl Serialize) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(parent(path)).map_err(unavailable)?;
    serde_json::to_writer(&mut temp, state).map_err(unavailable)?;
    temp.flush().map_err(unavailable)?;
    temp.as_file().sync_all().map_err(unavailable)?;
    temp.persist(path).map_err(unavailable)?;
    Ok(())
}

pub(crate) fn sync_parent(path: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(parent(path))
        .and_then(|directory| directory.sync_all())
        .map_err(unavailable)?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub(crate) fn unavailable(error: impl std::fmt::Display) -> Error {
    Error::Unavailable(error.to_string())
}

fn response(result: Result<Response>) -> tiny_http::Response<std::io::Cursor<Vec<u8>>> {
    let (status, body) = match result {
        Ok(response) => (200, serde_json::to_string(&response)),
        Err(error) => {
            let status = match error {
                Error::Unauthorized | Error::Crypto => 403,
                Error::NotFound => 404,
                Error::Conflict(_) => 409,
                Error::Invalid(_) => 400,
                Error::Unavailable(_) => 500,
            };
            let error = if let Error::Unavailable(_) = error {
                eprintln!("relay: {error}");
                Error::Unavailable("relay storage is unavailable".into())
            } else {
                error
            };
            (status, serde_json::to_string(&error))
        }
    };
    tiny_http::Response::from_string(body.expect("response uses serializable wire types"))
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json"))
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("static HTTP header")
}
