#[cfg(not(target_arch = "wasm32"))]
mod native {
    use arx_relay::{
        ATTACHMENT_CHUNK_BYTES, ATTACHMENT_MAX_BYTES, AttachmentResponse, AttachmentStatus,
        AttachmentVersion, ClientProfile, Identity, LfsClient, LfsPointer, Response, SignedRequest,
        SpaceId, SpaceKey, TransferStats, decrypt_attachment_chunk, send,
    };
    use serde::{Deserialize, Serialize, de::DeserializeOwned};
    use sha2::{Digest, Sha256};
    use std::fs::{self, File, OpenOptions};
    use std::io::{self, Read, Seek, SeekFrom, Write};
    use std::path::{Path, PathBuf};

    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

    pub fn run() -> Result<()> {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        let [action, profile, source, target, tail @ ..] = args.as_slice() else {
            return Err(usage().into());
        };
        let profile: ClientProfile = load(Path::new(profile))?;
        let client = Client {
            identity: Identity::import_secret(profile.identity),
            url: profile.relay,
            space: profile.space,
        };
        match (action.to_str(), tail) {
            (Some("upload"), []) => client.upload(Path::new(source), Path::new(target), None),
            (Some("upload"), [previous]) => client.upload(
                Path::new(source),
                Path::new(target),
                Some(Path::new(previous)),
            ),
            (Some("read"), []) => client.read(Path::new(source), Path::new(target), None),
            (Some("read"), [offset, length]) => {
                let offset = offset.to_str().ok_or("offset must be UTF-8")?.parse()?;
                let length = length.to_str().ok_or("length must be UTF-8")?.parse()?;
                client.read(Path::new(source), Path::new(target), Some((offset, length)))
            }
            (Some("put-lfs"), []) => client.put_lfs(Path::new(source), Path::new(target), None),
            (Some("put-lfs"), [previous]) => client.put_lfs(
                Path::new(source),
                Path::new(target),
                Some(Path::new(previous)),
            ),
            (Some("get-lfs"), [cache]) => {
                client.get_lfs(Path::new(source), Path::new(target), Path::new(cache), None)
            }
            (Some("get-lfs"), [cache, offset, length]) => {
                let offset = offset.to_str().ok_or("offset must be UTF-8")?.parse()?;
                let length = length.to_str().ok_or("length must be UTF-8")?.parse()?;
                client.get_lfs(
                    Path::new(source),
                    Path::new(target),
                    Path::new(cache),
                    Some((offset, length)),
                )
            }
            _ => Err(usage().into()),
        }
    }

    fn usage() -> &'static str {
        concat!(
            "Usage: arx-attachment upload PROFILE SOURCE TICKET [PREVIOUS_TICKET]",
            "\n       arx-attachment read PROFILE TICKET OUTPUT [OFFSET LENGTH]",
            "\n       arx-attachment put-lfs PROFILE SOURCE POINTER [PREVIOUS_POINTER]",
            "\n       arx-attachment get-lfs PROFILE POINTER OUTPUT CACHE [OFFSET LENGTH]",
        )
    }

    struct Client {
        identity: Identity,
        url: String,
        space: SpaceId,
    }

    #[derive(Serialize, Deserialize)]
    struct Ticket {
        version: AttachmentVersion,
        source_digest: [u8; 32],
    }

    #[derive(Serialize, Deserialize)]
    struct Transfer {
        version: AttachmentVersion,
        offset: u64,
        length: u64,
        written: u64,
    }

    impl Client {
        fn put_lfs(&self, source: &Path, target: &Path, previous: Option<&Path>) -> Result<()> {
            let _lock = lock_path(&with_suffix(target, ".lock"))?;
            let existing = target
                .try_exists()?
                .then(|| load::<LfsPointer>(target))
                .transpose()?;
            let previous = previous.map(load::<LfsPointer>).transpose()?;
            let keys = self.keys()?;
            let key = keys.last().ok_or("no current space key")?;
            let lfs = LfsClient::new(&self.url, &self.identity, self.space);
            let (pointer, stats) = lfs.put_file(key, source, previous)?;
            match existing {
                Some(known) if known != pointer => {
                    return Err("pointer file already names another LFS version".into());
                }
                Some(_) => {}
                None => save(target, &pointer)?,
            }
            println!("{pointer}");
            print_stats(stats, pointer.bytes());
            Ok(())
        }

        fn get_lfs(
            &self,
            pointer: &Path,
            target: &Path,
            cache: &Path,
            range: Option<(u64, u64)>,
        ) -> Result<()> {
            let pointer = load::<LfsPointer>(pointer)?;
            let keys = self.keys()?;
            let key = keys
                .iter()
                .find(|key| key.epoch() == pointer.epoch())
                .ok_or("this identity lacks the LFS epoch key")?;
            let lfs = LfsClient::new(&self.url, &self.identity, self.space);
            let stats = lfs.get_file(key, pointer, target, range, cache)?;
            print_stats(stats, range.map_or(pointer.bytes(), |(_, length)| length));
            Ok(())
        }

        fn upload(&self, source: &Path, ticket: &Path, previous: Option<&Path>) -> Result<()> {
            let _lock = lock_path(&with_suffix(ticket, ".lock"))?;
            let mut data = Vec::new();
            File::open(source)?
                .take(ATTACHMENT_MAX_BYTES + 1)
                .read_to_end(&mut data)?;
            let digest: [u8; 32] = Sha256::digest(&data).into();
            let keys = self.keys()?;
            let key = keys.last().ok_or("no current space key")?;
            let version = if ticket.try_exists()? {
                let saved: Ticket = load(ticket)?;
                if saved.source_digest != digest || saved.version.bytes() != data.len() as u64 {
                    return Err("upload source changed since the ticket was created".into());
                }
                saved.version
            } else {
                let previous = previous
                    .map(load::<Ticket>)
                    .transpose()?
                    .map(|ticket| ticket.version);
                let version = AttachmentVersion::new(previous, key, data.len() as u64)?;
                save(
                    ticket,
                    &Ticket {
                        version,
                        source_digest: digest,
                    },
                )?;
                version
            };
            let inspect = self.identity.attachment_status(self.space, version)?;
            match send(&self.url, &inspect) {
                Ok(Response::Attachment(AttachmentResponse::Status(status))) => {
                    status.verify(self.space, version)?;
                    if status.complete {
                        return Ok(());
                    }
                }
                Err(arx_relay::Error::NotFound) => {}
                Err(error) => return Err(error.into()),
                Ok(_) => return Err("expected attachment status from the relay".into()),
            }
            if version.epoch() != key.epoch() {
                return Err("the key rotated during upload. Start again with a new ticket".into());
            }
            let status = self.status(self.identity.begin_attachment(self.space, key, version)?)?;
            status.verify(self.space, version)?;
            for (index, chunk) in data.chunks(ATTACHMENT_CHUNK_BYTES).enumerate() {
                let index = index as u32;
                if !status.chunks.contains(&index) {
                    self.accept(
                        self.identity
                            .put_attachment_chunk(self.space, key, version, index, chunk)?,
                    )?;
                }
            }
            self.accept(self.identity.finish_attachment(self.space, version)?)?;
            println!("Uploaded {} bytes.", data.len());
            Ok(())
        }

        fn read(&self, ticket: &Path, output: &Path, range: Option<(u64, u64)>) -> Result<()> {
            if output.try_exists()? {
                return Err("output file already exists".into());
            }
            let Ticket { version, .. } = load(ticket)?;
            let (offset, length) = range.unwrap_or((0, version.bytes()));
            version.chunks_in_range(offset, length)?;

            let keys = self.keys()?;
            let key = keys
                .iter()
                .find(|key| key.epoch() == version.epoch())
                .ok_or("this identity lacks the attachment's epoch key")?;
            let status = self.status(self.identity.attachment_status(self.space, version)?)?;
            status.verify(self.space, version)?;
            if !status.complete {
                return Err("attachment version is still being uploaded".into());
            }

            let partial = with_suffix(output, ".part");
            let checkpoint = with_suffix(output, ".part.json");
            let _lock = lock_path(&with_suffix(output, ".part.lock"))?;
            let mut transfer = if checkpoint.try_exists()? {
                let saved: Transfer = load(&checkpoint)?;
                if (saved.version, saved.offset, saved.length) != (version, offset, length)
                    || saved.written > length
                {
                    return Err("download checkpoint belongs to a different transfer".into());
                }
                saved
            } else {
                if partial.try_exists()? {
                    return Err("a partial output exists without a checkpoint".into());
                }
                let new = Transfer {
                    version,
                    offset,
                    length,
                    written: 0,
                };
                save(&checkpoint, &new)?;
                new
            };
            let mut options = OpenOptions::new();
            options.create(true).truncate(false).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&partial)?;
            if file.metadata()?.len() < transfer.written {
                return Err("the partial output is shorter than its checkpoint".into());
            }
            file.set_len(transfer.written)?;
            file.seek(SeekFrom::Start(transfer.written))?;

            let remaining_start = offset + transfer.written;
            let range_end = offset + length;
            for index in version.chunks_in_range(remaining_start, range_end - remaining_start)? {
                let request = self
                    .identity
                    .get_attachment_chunk(self.space, version, index)?;
                let Response::Attachment(AttachmentResponse::Chunk(chunk)) =
                    send(&self.url, &request)?
                else {
                    return Err("expected attachment data from the relay".into());
                };
                let bytes =
                    decrypt_attachment_chunk(self.space, key, version, index, &status, &chunk)?;
                let chunk_start = u64::from(index) * ATTACHMENT_CHUNK_BYTES as u64;
                let start = remaining_start.max(chunk_start) - chunk_start;
                let end = (chunk_start + bytes.len() as u64).min(range_end) - chunk_start;
                file.write_all(&bytes[start as usize..end as usize])?;
                file.sync_data()?;
                transfer.written += end - start;
                save(&checkpoint, &transfer)?;
            }
            file.sync_all()?;
            drop(file);
            fs::hard_link(&partial, output)?;
            sync_directory(output)?;
            fs::remove_file(&partial)?;
            fs::remove_file(&checkpoint)?;
            println!("Wrote {length} bytes.");
            Ok(())
        }

        fn keys(&self) -> Result<Vec<SpaceKey>> {
            let Response::Snapshot(snapshot) = send(&self.url, &self.identity.pull(self.space)?)?
            else {
                return Err("expected a space snapshot from the relay".into());
            };
            Ok(self.identity.open_keys(self.space, &snapshot)?)
        }

        fn status(&self, request: SignedRequest) -> Result<AttachmentStatus> {
            let Response::Attachment(AttachmentResponse::Status(status)) =
                send(&self.url, &request)?
            else {
                return Err("expected attachment status from the relay".into());
            };
            Ok(status)
        }

        fn accept(&self, request: SignedRequest) -> Result<()> {
            if matches!(send(&self.url, &request)?, Response::Accepted) {
                Ok(())
            } else {
                Err("expected acceptance from the relay".into())
            }
        }
    }

    fn load<T: DeserializeOwned>(path: &Path) -> Result<T> {
        Ok(serde_json::from_reader(File::open(path)?)?)
    }

    fn print_stats(stats: TransferStats, file_bytes: u64) {
        eprintln!(
            "{} of {} chunks transferred, {} chunk bytes for {} file bytes ({} ciphertext bytes excluding JSON)",
            stats.transferred_chunks,
            stats.total_chunks,
            stats.transferred_bytes,
            file_bytes,
            stats.transferred_ciphertext_bytes
        );
    }

    fn lock_path(path: &Path) -> Result<File> {
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        lock.try_lock()?;
        Ok(lock)
    }

    fn save(path: &Path, value: &impl Serialize) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(parent(path))?;
        serde_json::to_writer(&mut file, value)?;
        file.flush()?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        sync_directory(path)?;
        Ok(())
    }

    fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        name.into()
    }

    fn parent(path: &Path) -> &Path {
        path.parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    }

    fn sync_directory(path: &Path) -> io::Result<()> {
        #[cfg(unix)]
        File::open(parent(path))?.sync_all()?;
        #[cfg(not(unix))]
        let _ = path;
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    native::run()
}

#[cfg(target_arch = "wasm32")]
fn main() {}
