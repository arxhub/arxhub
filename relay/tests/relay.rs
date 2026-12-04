#![cfg(not(target_arch = "wasm32"))]

use arx_relay::{
    ATTACHMENT_CHUNK_BYTES, AttachmentResponse, AttachmentStatus, AttachmentVersion, ClientProfile,
    DeviceBinding, EncryptedChange, Error, Identity, LfsClient, LfsDownload, LfsPointer, Relay,
    Response, SignedRequest, Snapshot, SpaceId, decrypt_attachment_chunk, decrypt_change, send,
};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use tiny_http::Server;

struct TestRelay {
    server: Arc<Server>,
    worker: Option<JoinHandle<()>>,
}

#[test]
fn account_revocation_removes_every_independently_signed_device_in_one_epoch() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("relay.json");
    let relay = TestRelay::start(&path);
    let owner = Identity::generate().unwrap();
    let primary = Identity::generate().unwrap();
    let second = Identity::generate().unwrap();
    let separate = Identity::generate().unwrap();
    let space = SpaceId::generate(owner.member()).unwrap();
    let other_space = SpaceId::generate(owner.member()).unwrap();
    let (create, key) = owner.create(space).unwrap();
    let (other_create, other_key) = owner.create(other_space).unwrap();
    relay.accept(&create);
    relay.accept(&other_create);
    relay.accept(&owner.grant(space, &key, primary.member()).unwrap());
    relay.accept(&owner.grant(space, &key, separate.member()).unwrap());
    relay.accept(
        &owner
            .grant(other_space, &other_key, second.member())
            .unwrap(),
    );

    let binding = primary.bind_device(space, second.member()).unwrap();
    assert!(matches!(
        owner.grant_device(other_space, &other_key, binding.clone()),
        Err(Error::Unauthorized)
    ));
    let mut forged = serde_json::to_value(&binding).unwrap();
    forged["account"] = serde_json::to_value(separate.member()).unwrap();
    let forged: DeviceBinding = serde_json::from_value(forged).unwrap();
    assert!(matches!(
        owner.grant_device(space, &key, forged),
        Err(Error::Unauthorized)
    ));
    assert!(matches!(
        send(&relay.url(), &second.pull(space).unwrap()),
        Err(Error::Unauthorized)
    ));
    let grant = owner.grant_device(space, &key, binding).unwrap();
    relay.accept(&grant);
    relay.accept(&grant);
    let second_snapshot = relay.snapshot(&second, space);
    assert_eq!(
        second_snapshot.account_of(second.member()),
        primary.member()
    );
    let second_key = second.open_key(space, &second_snapshot).unwrap();
    let old = second
        .push(space, &second_key, b"second device signed this")
        .unwrap();
    relay.accept(&old);
    drop(relay);

    let relay = TestRelay::start(&path);
    let owner_snapshot = relay.snapshot(&owner, space);
    let recovered = owner.open_key(space, &owner_snapshot).unwrap();
    assert_eq!(
        decrypt_change(space, &recovered, &owner_snapshot.changes[0]).unwrap(),
        b"second device signed this"
    );
    let (rotate, key2) = owner
        .rotate(space, &owner_snapshot, second.member())
        .unwrap();
    relay.accept(&rotate);
    relay.accept(&rotate);
    assert_eq!(key2.epoch(), 2);
    for identity in [&primary, &second] {
        assert!(matches!(
            send(&relay.url(), &identity.pull(space).unwrap()),
            Err(Error::Unauthorized)
        ));
        let push = identity.push(space, &key, b"revoked account").unwrap();
        assert!(matches!(
            send(&relay.url(), &push),
            Err(Error::Unauthorized)
        ));
    }
    let separate_snapshot = relay.snapshot(&separate, space);
    assert_eq!(
        separate
            .open_key(space, &separate_snapshot)
            .unwrap()
            .epoch(),
        2
    );
    assert_eq!(
        second
            .open_key(other_space, &relay.snapshot(&second, other_space))
            .unwrap()
            .epoch(),
        1
    );
}

#[test]
fn accepts_browser_preflight_for_signed_json_commands() {
    let temp = tempfile::tempdir().unwrap();
    let relay = TestRelay::start(&temp.path().join("relay.json"));
    let response = ureq::Agent::new_with_defaults()
        .options(&relay.url())
        .header("Origin", "http://127.0.0.1:4176")
        .header("Access-Control-Request-Method", "POST")
        .header("Access-Control-Request-Headers", "Content-Type")
        .call()
        .unwrap();
    assert_eq!(response.status(), 204);
    assert_eq!(
        response
            .headers()
            .get("Access-Control-Allow-Origin")
            .unwrap(),
        "*"
    );
    assert_eq!(
        response
            .headers()
            .get("Access-Control-Allow-Headers")
            .unwrap(),
        "Content-Type"
    );
}

#[test]
fn attachment_cli_restarts_from_its_download_checkpoint() {
    let temp = tempfile::tempdir().unwrap();
    let relay = TestRelay::start(&temp.path().join("relay.json"));
    let owner = Identity::generate().unwrap();
    let reader = Identity::generate().unwrap();
    let space = SpaceId::generate(owner.member()).unwrap();
    let (create, key) = owner.create(space).unwrap();
    relay.accept(&create);
    relay.accept(&owner.grant(space, &key, reader.member()).unwrap());

    for (name, identity) in [("owner.json", &owner), ("reader.json", &reader)] {
        let profile = ClientProfile {
            relay: relay.url(),
            space,
            identity: identity.export_secret(),
        };
        std::fs::write(
            temp.path().join(name),
            serde_json::to_vec(&profile).unwrap(),
        )
        .unwrap();
    }
    let content: Vec<_> = (0..ATTACHMENT_CHUNK_BYTES * 2)
        .map(|offset| (offset % 251) as u8)
        .collect();
    std::fs::write(temp.path().join("input.bin"), &content).unwrap();
    let cli = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_arx-attachment"))
            .current_dir(temp.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    cli(&["upload", "owner.json", "input.bin", "ticket.json"]);
    cli(&["upload", "owner.json", "input.bin", "ticket.json"]);

    let ticket: serde_json::Value =
        serde_json::from_slice(&std::fs::read(temp.path().join("ticket.json")).unwrap()).unwrap();
    let offset = ATTACHMENT_CHUNK_BYTES - 9;
    let length = 100;
    let checkpoint = serde_json::json!({
        "version": ticket["version"],
        "offset": offset,
        "length": length,
        "written": 9,
    });
    std::fs::write(
        temp.path().join("out.bin.part.json"),
        serde_json::to_vec(&checkpoint).unwrap(),
    )
    .unwrap();
    let mut partial = content[offset..offset + 9].to_vec();
    partial.extend(b"uncommitted tail");
    std::fs::write(temp.path().join("out.bin.part"), partial).unwrap();
    cli(&[
        "read",
        "reader.json",
        "ticket.json",
        "out.bin",
        &offset.to_string(),
        &length.to_string(),
    ]);
    assert_eq!(
        std::fs::read(temp.path().join("out.bin")).unwrap(),
        &content[offset..offset + length]
    );
    assert!(!temp.path().join("out.bin.part").exists());
    assert!(!temp.path().join("out.bin.part.json").exists());

    cli(&["put-lfs", "owner.json", "input.bin", "lfs-pointer.json"]);
    cli(&["put-lfs", "owner.json", "input.bin", "lfs-pointer.json"]);
    let pointer: LfsPointer =
        serde_json::from_slice(&std::fs::read(temp.path().join("lfs-pointer.json")).unwrap())
            .unwrap();
    assert_eq!(pointer.bytes(), content.len() as u64);
    cli(&[
        "get-lfs",
        "reader.json",
        "lfs-pointer.json",
        "lfs-range",
        "lfs-cache",
        "5",
        "23",
    ]);
    assert_eq!(
        std::fs::read(temp.path().join("lfs-range")).unwrap(),
        &content[5..28]
    );
}

impl TestRelay {
    fn start(path: &Path) -> Self {
        Self::start_with_interruption(path, None)
    }

    fn start_with_interruption(path: &Path, interrupt: Option<usize>) -> Self {
        let mut relay = Relay::open(path).unwrap();
        let server = Arc::new(Server::http("127.0.0.1:0").unwrap());
        let listener = Arc::clone(&server);
        let worker = thread::spawn(move || {
            for (index, request) in listener.incoming_requests().enumerate() {
                if interrupt == Some(index + 1) {
                    let body = serde_json::to_string(&Error::Unavailable(
                        "injected connection loss".into(),
                    ))
                    .unwrap();
                    let _ = request
                        .respond(tiny_http::Response::from_string(body).with_status_code(503));
                } else {
                    relay.respond(request);
                }
            }
        });
        Self {
            server,
            worker: Some(worker),
        }
    }

    fn url(&self) -> String {
        format!("http://{}/commands", self.server.server_addr())
    }

    fn snapshot(&self, identity: &Identity, space: SpaceId) -> Snapshot {
        let request = identity.pull(space).unwrap();
        let Response::Snapshot(snapshot) = send(&self.url(), &request).unwrap() else {
            panic!("expected a snapshot");
        };
        snapshot
    }

    fn accept(&self, request: &SignedRequest) {
        assert!(matches!(
            send(&self.url(), request).unwrap(),
            Response::Accepted
        ));
    }

    fn attachment_status(&self, request: &SignedRequest) -> AttachmentStatus {
        let Response::Attachment(AttachmentResponse::Status(status)) =
            send(&self.url(), request).unwrap()
        else {
            panic!("expected attachment status")
        };
        status
    }
}

#[test]
fn lfs_reuses_shifted_and_repeated_chunks_and_isolates_spaces_and_epochs() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let relay = TestRelay::start(&dir.join("relay.json"));
    let url = relay.url();
    let owner = Identity::generate().unwrap();
    let reader = Identity::generate().unwrap();
    let space = SpaceId::generate(owner.member()).unwrap();
    let (create, key) = owner.create(space).unwrap();
    relay.accept(&create);
    relay.accept(&owner.grant(space, &key, reader.member()).unwrap());
    let reader_key = reader
        .open_key(space, &relay.snapshot(&reader, space))
        .unwrap();
    let upload = LfsClient::new(&url, &owner, space);
    let download = LfsClient::new(&url, &reader, space);

    let source = dir.join("source");
    let repeated = dir.join("same-bytes-new-name");
    let modified = dir.join("shifted");
    let unrelated = dir.join("different");
    let cache = dir.join("cache");
    let marker = b"private LFS content marker";
    let mut bytes = fixture(101, 8 * 1024 * 1024);
    bytes[100..100 + marker.len()].copy_from_slice(marker);
    std::fs::write(&source, &bytes).unwrap();
    std::fs::write(&repeated, &bytes).unwrap();
    let (original, initial) = upload.put_file(&key, &source, None).unwrap();
    let printable = original.to_string();
    assert_eq!(printable.parse::<LfsPointer>().unwrap(), original);
    assert_eq!(
        serde_json::from_slice::<LfsPointer>(&serde_json::to_vec(&original).unwrap()).unwrap(),
        original
    );
    assert_eq!(initial.transferred_bytes, original.bytes());
    assert!(initial.transferred_chunks >= 8);
    let blob_root = dir.join("relay.json.lfs");
    assert_eq!(
        stored_blobs(&blob_root).len() as u64,
        initial.transferred_chunks
    );
    let (same, repeat_upload) = upload.put_file(&key, &repeated, None).unwrap();
    assert_eq!(same, original);
    assert_eq!(repeat_upload.transferred_chunks, 0);
    assert_eq!(
        stored_blobs(&blob_root).len() as u64,
        initial.transferred_chunks
    );

    let original_output = dir.join("original-output");
    let initial_download = download
        .get_file(&reader_key, original, &original_output, None, &cache)
        .unwrap();
    assert_eq!(initial_download.transferred_bytes, original.bytes());
    assert_eq!(std::fs::read(original_output).unwrap(), bytes);
    let inserted = 190_003;
    let mut changed = bytes.clone();
    changed.splice(
        inserted..inserted,
        b"an insertion shifts the remainder".iter().copied(),
    );
    std::fs::write(&modified, &changed).unwrap();
    let (new, shifted_upload) = upload.put_file(&key, &modified, Some(original)).unwrap();
    assert_ne!(new, original);
    assert!(shifted_upload.transferred_chunks > 0);
    assert!(shifted_upload.transferred_bytes < new.bytes() / 2);
    assert_eq!(
        stored_blobs(&blob_root).len() as u64,
        initial.transferred_chunks + shifted_upload.transferred_chunks
    );
    let new_output = dir.join("shifted-output");
    let shifted_download = download
        .get_file(&reader_key, new, &new_output, None, &cache)
        .unwrap();
    assert_eq!(
        shifted_upload.transferred_bytes,
        shifted_download.transferred_bytes
    );
    assert_eq!(std::fs::read(new_output).unwrap(), changed);
    assert_eq!(
        upload
            .put_file(&key, &modified, Some(original))
            .unwrap()
            .1
            .transferred_chunks,
        0
    );

    std::fs::write(&unrelated, fixture(202, bytes.len())).unwrap();
    let (_, unrelated_stats) = upload.put_file(&key, &unrelated, None).unwrap();
    assert_eq!(unrelated_stats.transferred_bytes, original.bytes());

    let offset = 12_345;
    let length = 777;
    let range = Some((offset, length));
    let ranged_output = dir.join("range-output");
    let range_stats = download
        .get_file(
            &reader_key,
            original,
            &ranged_output,
            range,
            &dir.join("range-cache"),
        )
        .unwrap();
    assert_eq!(range_stats.transferred_chunks, 1);
    let expected = &bytes[offset as usize..(offset + length) as usize];
    assert_eq!(std::fs::read(ranged_output).unwrap(), expected);
    let mut portable = LfsDownload::new(&reader, space, &reader_key, original, range).unwrap();
    let mut portable_bytes = Vec::new();
    while let Some(request) = portable.next_request().unwrap() {
        let response = send(&url, &request).unwrap();
        if portable.pending_cache_key().is_some() {
            let mut corrupted = serde_json::to_value(&response).unwrap();
            let serialized = corrupted["Lfs"]["Blob"]["bytes"].as_str().unwrap();
            let changed = if serialized.starts_with('0') {
                "1"
            } else {
                "0"
            };
            corrupted["Lfs"]["Blob"]["bytes"] = format!("{changed}{}", &serialized[1..]).into();
            let forged: Response = serde_json::from_value(corrupted).unwrap();
            assert!(matches!(portable.accept(forged), Err(Error::Crypto)));
        }
        if let Some(chunk) = portable.accept(response).unwrap() {
            portable_bytes.extend(chunk);
        }
    }
    assert_eq!(portable_bytes, expected);

    let second_space = SpaceId::generate(owner.member()).unwrap();
    let (create, second_key) = owner.create(second_space).unwrap();
    relay.accept(&create);
    let another = LfsClient::new(&url, &owner, second_space);
    let (other, other_stats) = another.put_file(&second_key, &source, None).unwrap();
    assert_ne!(other, original);
    assert_eq!(other_stats.transferred_bytes, original.bytes());
    assert!(matches!(
        another.get_file(&second_key, original, &dir.join("cross"), None, &cache),
        Err(Error::NotFound)
    ));

    let (rotate, epoch2) = owner
        .rotate(space, &relay.snapshot(&owner, space), reader.member())
        .unwrap();
    relay.accept(&rotate);
    let (rotated, rotated_stats) = upload.put_file(&epoch2, &source, Some(original)).unwrap();
    assert_ne!(rotated, original);
    assert_eq!(rotated.epoch(), 2);
    assert_eq!(rotated_stats.transferred_bytes, original.bytes());
    assert!(matches!(
        download.get_file(&reader_key, original, &dir.join("revoked"), None, &cache),
        Err(Error::Unauthorized)
    ));
    assert_eq!(
        stored_blobs(&dir.join("relay.json.lfs"))
            .iter()
            .filter(|blob| {
                std::fs::read(blob)
                    .unwrap()
                    .windows(marker.len())
                    .any(|window| window == marker)
            })
            .count(),
        0
    );

    println!(
        "LFS {} initial chunks ({} bytes), shifted {} of {} chunks ({} bytes), duplicate {} chunks, unrelated {} bytes, range {} chunk ({} bytes), new space {} bytes, rotated {} bytes",
        initial.transferred_chunks,
        initial.transferred_bytes,
        shifted_upload.transferred_chunks,
        shifted_upload.total_chunks,
        shifted_upload.transferred_bytes,
        repeat_upload.transferred_chunks,
        unrelated_stats.transferred_bytes,
        range_stats.transferred_chunks,
        range_stats.transferred_bytes,
        other_stats.transferred_bytes,
        rotated_stats.transferred_bytes
    );
}

const MIB: u64 = 1024 * 1024;

#[test]
fn lfs_range_crosses_authenticated_manifest_pages_and_reuses_cached_bodies() {
    use std::io::{Read, Seek, SeekFrom, Write};

    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let state = dir.join("relay.json");
    let relay = TestRelay::start(&state);
    let owner = Identity::generate().unwrap();
    let reader = Identity::generate().unwrap();
    let space = SpaceId::generate(owner.member()).unwrap();
    let (create, key) = owner.create(space).unwrap();
    relay.accept(&create);
    relay.accept(&owner.grant(space, &key, reader.member()).unwrap());
    let reader_key = reader
        .open_key(space, &relay.snapshot(&reader, space))
        .unwrap();
    let source = dir.join("paged-source");
    let bytes = 257 * MIB + 23;
    let mut file = std::fs::File::create(&source).unwrap();
    file.set_len(bytes).unwrap();
    // Two repeating marker patterns keep the transfer small while making the range check nontrivial.
    for index in 0..=257 {
        file.seek(SeekFrom::Start(index * MIB)).unwrap();
        file.write_all(if index % 2 == 0 { b"EVEN" } else { b"ODD!" })
            .unwrap();
    }
    drop(file);
    let url = relay.url();
    let (pointer, upload) = LfsClient::new(&url, &owner, space)
        .put_file(&key, &source, None)
        .unwrap();
    assert!(pointer.to_string().starts_with("arx-lfs-v2:"));
    assert_eq!(pointer.bytes(), bytes);
    assert!(upload.total_chunks > 256);
    assert!(upload.transferred_bytes < bytes / 4);

    // Probe the actual first page end. The chunking seed comes from the space key.
    let mut probe = LfsDownload::new(&reader, space, &reader_key, pointer, Some((0, 1))).unwrap();
    let first = send(&url, &probe.next_request().unwrap().unwrap()).unwrap();
    assert!(probe.accept(first).unwrap().is_none());
    let end = loop {
        let response = send(&url, &probe.next_request().unwrap().unwrap()).unwrap();
        let value = serde_json::to_value(&response).unwrap();
        let page = &value["Lfs"]["Page"]["page"];
        let index = page["index"].as_u64().unwrap();
        assert!(probe.accept(response).unwrap().is_none());
        if index == 0 {
            let chunks = page["chunks"].as_array().unwrap();
            assert_eq!(chunks.len(), 256);
            break chunks
                .iter()
                .map(|chunk| chunk["bytes"].as_u64().unwrap())
                .sum::<u64>();
        }
    };
    let start = end - 7;
    let length = 20;
    let mut source = std::fs::File::open(&source).unwrap();
    source.seek(SeekFrom::Start(start)).unwrap();
    let mut expected = vec![0; length as usize];
    source.read_exact(&mut expected).unwrap();

    let mut stream =
        LfsDownload::new(&reader, space, &reader_key, pointer, Some((start, length))).unwrap();
    let mut pages = Vec::new();
    let mut output = Vec::new();
    while let Some(request) = stream.next_request().unwrap() {
        let response = send(&url, &request).unwrap();
        if let Response::Lfs(arx_relay::LfsResponse::Page(_)) = &response {
            let mut proof = serde_json::to_value(&response).unwrap();
            let page = &mut proof["Lfs"]["Page"];
            pages.push(page["page"]["index"].as_u64().unwrap());
            let sibling = page["siblings"][0].as_str().unwrap();
            let replacement = if sibling.starts_with('0') { "1" } else { "0" };
            page["siblings"][0] = format!("{replacement}{}", &sibling[1..]).into();
            let forged = serde_json::from_value(proof).unwrap();
            assert!(matches!(stream.accept(forged), Err(Error::Crypto)));
        }
        if let Some(chunk) = stream.accept(response).unwrap() {
            output.extend(chunk);
        }
    }
    assert!(pages.windows(2).any(|pages| pages == [0, 1]));
    assert_eq!(output, expected);

    let client = LfsClient::new(&url, &reader, space);
    let out = dir.join("range-output");
    let cache = dir.join("cache");
    let stats = client
        .get_file(&reader_key, pointer, &out, Some((start, length)), &cache)
        .unwrap();
    assert_eq!(stats.total_chunks, 2);
    assert_eq!(std::fs::read(out).unwrap(), expected);
    let cached = dir.join("range-output-cached");
    let stats = client
        .get_file(&reader_key, pointer, &cached, Some((start, length)), &cache)
        .unwrap();
    assert_eq!(stats.transferred_chunks, 0);
    assert_eq!(std::fs::read(cached).unwrap(), expected);
    println!(
        "LFS range crossed the authenticated page boundary at byte {end}; metadata page requests {pages:?}"
    );
}

#[test]
#[ignore = "streams a sparse fixture of roughly 26 GiB to exceed both legacy manifest bounds"]
fn lfs_streams_past_one_gib_and_legacy_inline_manifest_limits() {
    use std::io::{Seek, SeekFrom, Write};

    const LEGACY_MAX_CHUNKS: u64 = 8192;
    const LEGACY_HTTP_BYTES: u64 = 2 * MIB + 128 * 1024;
    const LEGACY_MIN_REF_BYTES: u64 =
        br#"{"id":"0000000000000000000000000000000000000000000000000000000000000000","bytes":1},"#
            .len() as u64;
    let min_count = LEGACY_HTTP_BYTES / LEGACY_MIN_REF_BYTES + 2;
    let bytes = min_count * MIB + 37;
    let tail = b"LAST real byte range beyond 1 GiB";
    let tail_read = 128;

    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let state = dir.join("relay.json");
    let relay = TestRelay::start(&state);
    let owner = Identity::generate().unwrap();
    let reader = Identity::generate().unwrap();
    let space = SpaceId::generate(owner.member()).unwrap();
    let (create, key) = owner.create(space).unwrap();
    relay.accept(&create);
    relay.accept(&owner.grant(space, &key, reader.member()).unwrap());
    let source = dir.join("sparse-beyond-legacy");
    let mut file = std::fs::File::create(&source).unwrap();
    file.set_len(bytes).unwrap();
    file.seek(SeekFrom::End(-(tail.len() as i64))).unwrap();
    file.write_all(tail).unwrap();
    drop(file);
    let url = relay.url();
    let (pointer, upload) = LfsClient::new(&url, &owner, space)
        .put_file(&key, &source, None)
        .unwrap();
    assert_eq!(pointer.bytes(), bytes);
    assert!(pointer.to_string().starts_with("arx-lfs-v2:"));
    assert!(upload.total_chunks > LEGACY_MAX_CHUNKS);
    assert!(upload.total_chunks * LEGACY_MIN_REF_BYTES > LEGACY_HTTP_BYTES);
    assert!(upload.transferred_chunks < 10, "{upload:?}");
    assert!(upload.transferred_bytes <= 10 * MIB);
    drop(relay);

    let relay = TestRelay::start(&state);
    let reader_key = reader
        .open_key(space, &relay.snapshot(&reader, space))
        .unwrap();
    let output = dir.join("last-bytes");
    let download = LfsClient::new(&relay.url(), &reader, space)
        .get_file(
            &reader_key,
            pointer,
            &output,
            Some((bytes - tail_read, tail_read)),
            &dir.join("late-cache"),
        )
        .unwrap();
    assert!(download.total_chunks <= 2);
    let mut expected = vec![0; tail_read as usize - tail.len()];
    expected.extend(tail);
    assert_eq!(std::fs::read(output).unwrap(), expected);
    let url = relay.url();
    let mut portable = LfsDownload::new(
        &reader,
        space,
        &reader_key,
        pointer,
        Some((bytes - tail_read, tail_read)),
    )
    .unwrap();
    let mut actual = Vec::new();
    let mut page_reads = 0;
    while let Some(request) = portable.next_request().unwrap() {
        let response = send(&url, &request).unwrap();
        if matches!(response, Response::Lfs(arx_relay::LfsResponse::Page(_))) {
            page_reads += 1;
        }
        if let Some(chunk) = portable.accept(response).unwrap() {
            actual.extend(chunk);
        }
    }
    assert_eq!(actual, expected);
    assert!((1..=15).contains(&page_reads), "{page_reads} page reads");
    println!(
        "LFS sparse {} logical bytes, {} refs (at least {} bytes as legacy JSON), {} stored blobs ({} chunk bytes), verified last {} bytes after relay restart with {} portable page reads",
        bytes,
        upload.total_chunks,
        upload.total_chunks * LEGACY_MIN_REF_BYTES,
        upload.transferred_chunks,
        upload.transferred_bytes,
        tail_read,
        page_reads,
    );
}

#[test]
fn old_lfs_store_can_be_opened_and_extended_with_a_paged_version() {
    #[derive(serde::Deserialize)]
    struct HistoricFile {
        path: String,
        bytes: String,
    }
    #[derive(serde::Deserialize)]
    struct Historical {
        profile: ClientProfile,
        pointer: LfsPointer,
        content: String,
        relay: serde_json::Value,
        files: Vec<HistoricFile>,
    }

    // Recorded by the previous relay and attachment CLI using a synthetic identity.
    let fixture: Historical = serde_json::from_str(include_str!("fixtures/lfs-v1.json")).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let state = dir.join("relay.json");
    std::fs::write(&state, serde_json::to_vec(&fixture.relay).unwrap()).unwrap();
    for file in fixture.files {
        let path = dir.join(file.path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, hex::decode(file.bytes).unwrap()).unwrap();
    }
    let old_text = fixture.pointer.to_string();
    assert!(old_text.starts_with("arx-lfs-v1:"));
    assert_eq!(old_text.parse::<LfsPointer>().unwrap(), fixture.pointer);
    let owner = Identity::import_secret(fixture.profile.identity);
    let relay = TestRelay::start(&state);
    let space = fixture.profile.space;
    let key = owner
        .open_key(space, &relay.snapshot(&owner, space))
        .unwrap();
    let url = relay.url();
    let client = LfsClient::new(&url, &owner, space);
    let destination = dir.join("legacy-output");
    client
        .get_file(
            &key,
            fixture.pointer,
            &destination,
            None,
            &dir.join("cache"),
        )
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&destination).unwrap(),
        fixture.content
    );
    let (unchanged, reused) = client
        .put_file(&key, &destination, Some(fixture.pointer))
        .unwrap();
    assert!(unchanged.to_string().starts_with("arx-lfs-v2:"));
    assert_eq!(reused.transferred_chunks, 0);

    let source = dir.join("updated");
    let changed = format!("{}Updated by paged LFS.\n", fixture.content);
    std::fs::write(&source, &changed).unwrap();
    let (updated, _) = client
        .put_file(&key, &source, Some(fixture.pointer))
        .unwrap();
    assert!(updated.to_string().starts_with("arx-lfs-v2:"));
    for (pointer, expected) in [(fixture.pointer, fixture.content), (updated, changed)] {
        let output = dir.join(pointer.to_string().replace(':', "-"));
        client
            .get_file(&key, pointer, &output, None, &dir.join("cache"))
            .unwrap();
        assert_eq!(std::fs::read_to_string(output).unwrap(), expected);
    }
}

#[test]
fn lfs_resumes_interrupted_http_and_does_not_install_partial_output() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let state = dir.join("relay.json");
    let relay = TestRelay::start(&state);
    let owner = Identity::generate().unwrap();
    let space = SpaceId::generate(owner.member()).unwrap();
    let (create, key) = owner.create(space).unwrap();
    relay.accept(&create);
    drop(relay);

    let bytes = fixture(303, 4 * 1024 * 1024);
    let source = dir.join("source");
    let output = dir.join("output");
    let cache = dir.join("cache");
    std::fs::write(&source, &bytes).unwrap();
    let relay = TestRelay::start_with_interruption(&state, Some(4));
    let attempt = LfsClient::new(&relay.url(), &owner, space).put_file(&key, &source, None);
    assert!(matches!(attempt, Err(Error::Unavailable(_))));
    drop(relay);
    assert_eq!(stored_blobs(&dir.join("relay.json.lfs")).len(), 1);
    let relay = TestRelay::start(&state);
    let url = relay.url();
    let client = LfsClient::new(&url, &owner, space);
    let (pointer, resumed_upload) = client.put_file(&key, &source, None).unwrap();
    assert!(resumed_upload.transferred_chunks > 0);
    assert_eq!(
        resumed_upload.transferred_chunks + 1,
        resumed_upload.total_chunks
    );
    assert!(resumed_upload.transferred_bytes < pointer.bytes());
    let (same, retry) = client.put_file(&key, &source, None).unwrap();
    assert_eq!(same, pointer);
    assert_eq!(retry.transferred_bytes, 0);
    drop(relay);

    let relay = TestRelay::start_with_interruption(&state, Some(4));
    let attempt =
        LfsClient::new(&relay.url(), &owner, space).get_file(&key, pointer, &output, None, &cache);
    assert!(matches!(attempt, Err(Error::Unavailable(_))));
    assert!(!output.exists());
    drop(relay);
    let relay = TestRelay::start(&state);
    let resumed_read = LfsClient::new(&relay.url(), &owner, space)
        .get_file(&key, pointer, &output, None, &cache)
        .unwrap();
    assert_eq!(
        resumed_read.transferred_chunks + 1,
        resumed_read.total_chunks
    );
    assert_eq!(
        resumed_upload.transferred_bytes,
        resumed_read.transferred_bytes
    );
    assert_eq!(std::fs::read(output).unwrap(), bytes);
    println!(
        "LFS reconnect reused 1 of {} chunks each way and transferred {} of {} bytes",
        resumed_read.total_chunks,
        resumed_read.transferred_bytes,
        pointer.bytes()
    );
}

fn fixture(seed: u64, length: usize) -> Vec<u8> {
    let mut value = seed;
    (0..length)
        .map(|_| {
            value ^= value << 13;
            value ^= value >> 7;
            value ^= value << 17;
            value as u8
        })
        .collect()
}

fn stored_blobs(root: &Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(root)
        .unwrap()
        .flat_map(|space| {
            std::fs::read_dir(space.unwrap().path())
                .unwrap()
                .flat_map(|epoch| {
                    std::fs::read_dir(epoch.unwrap().path().join("blobs"))
                        .unwrap()
                        .map(|blob| blob.unwrap().path())
                })
        })
        .collect()
}

#[test]
fn attachments_resume_across_restarts_serve_ranges_and_keep_older_versions() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("relay.json");
    let relay = TestRelay::start(&path);
    let owner = Identity::generate().unwrap();
    let reader = Identity::generate().unwrap();
    let space = SpaceId::generate(owner.member()).unwrap();
    let (create, key) = owner.create(space).unwrap();
    relay.accept(&create);
    relay.accept(&owner.grant(space, &key, reader.member()).unwrap());

    let secret = b"CONFIDENTIAL ATTACHMENT";
    let data: Vec<u8> = secret
        .iter()
        .copied()
        .cycle()
        .take(ATTACHMENT_CHUNK_BYTES * 2 + 23)
        .collect();
    let version = AttachmentVersion::new(None, &key, data.len() as u64).unwrap();
    let begin = owner.begin_attachment(space, &key, version).unwrap();
    assert!(relay.attachment_status(&begin).chunks.is_empty());
    let first = owner
        .put_attachment_chunk(space, &key, version, 0, &data[..ATTACHMENT_CHUNK_BYTES])
        .unwrap();
    relay.accept(&first);
    relay.accept(&first);
    let finish = owner.finish_attachment(space, version).unwrap();
    assert!(matches!(
        send(&relay.url(), &finish),
        Err(Error::Conflict(_))
    ));
    let premature = reader.get_attachment_chunk(space, version, 0).unwrap();
    assert!(matches!(
        send(&relay.url(), &premature),
        Err(Error::NotFound)
    ));
    let wrong_author = reader
        .put_attachment_chunk(space, &key, version, 1, &data[..ATTACHMENT_CHUNK_BYTES])
        .unwrap();
    assert!(matches!(
        send(&relay.url(), &wrong_author),
        Err(Error::Unauthorized)
    ));
    drop(relay);

    let relay = TestRelay::start(&path);
    let resume = owner.begin_attachment(space, &key, version).unwrap();
    assert_eq!(relay.attachment_status(&resume).chunks, [0]);
    for (index, chunk) in data.chunks(ATTACHMENT_CHUNK_BYTES).enumerate().skip(1) {
        relay.accept(
            &owner
                .put_attachment_chunk(space, &key, version, index as u32, chunk)
                .unwrap(),
        );
    }
    relay.accept(&finish);
    relay.accept(&finish);
    let overwrite = owner
        .put_attachment_chunk(space, &key, version, 0, &vec![0; ATTACHMENT_CHUNK_BYTES])
        .unwrap();
    assert!(matches!(
        send(&relay.url(), &overwrite),
        Err(Error::Conflict(_))
    ));
    assert!(relay.snapshot(&reader, space).changes.is_empty());

    let request = reader.attachment_status(space, version).unwrap();
    let status = relay.attachment_status(&request);
    assert!(status.complete);
    status.verify(space, version).unwrap();
    let reader_key = reader
        .open_key(space, &relay.snapshot(&reader, space))
        .unwrap();
    let offset = ATTACHMENT_CHUNK_BYTES as u64 - 17;
    let length = 50;
    let mut indexes = version.chunks_in_range(offset, length).unwrap();
    assert_eq!(indexes, 0..2);
    let mut downloaded = Vec::new();
    let mut fetch = |relay: &TestRelay, index| {
        let request = reader.get_attachment_chunk(space, version, index).unwrap();
        let Response::Attachment(AttachmentResponse::Chunk(chunk)) =
            send(&relay.url(), &request).unwrap()
        else {
            panic!("expected attachment chunk")
        };
        assert!(
            !serde_json::to_string(&chunk)
                .unwrap()
                .contains(std::str::from_utf8(secret).unwrap())
        );
        downloaded.extend(
            decrypt_attachment_chunk(space, &reader_key, version, index, &status, &chunk).unwrap(),
        );
    };
    fetch(&relay, indexes.next().unwrap());
    drop(relay);
    let relay = TestRelay::start(&path);
    fetch(&relay, indexes.next().unwrap());
    assert_eq!(
        &downloaded[offset as usize..(offset + length) as usize],
        &data[offset as usize..(offset + length) as usize]
    );

    let second = AttachmentVersion::new(Some(version), &key, 3).unwrap();
    let begin = owner.begin_attachment(space, &key, second).unwrap();
    relay.attachment_status(&begin);
    relay.accept(
        &owner
            .put_attachment_chunk(space, &key, second, 0, b"new")
            .unwrap(),
    );
    relay.accept(&owner.finish_attachment(space, second).unwrap());
    assert!(relay.attachment_status(&request).complete);
    assert!(
        relay
            .attachment_status(&reader.attachment_status(space, second).unwrap())
            .complete
    );
}

#[test]
fn rotation_blocks_stale_attachment_uploads_and_new_members_cannot_read_old_ciphertext() {
    let temp = tempfile::tempdir().unwrap();
    let relay = TestRelay::start(&temp.path().join("relay.json"));
    let owner = Identity::generate().unwrap();
    let revoked = Identity::generate().unwrap();
    let newcomer = Identity::generate().unwrap();
    let space = SpaceId::generate(owner.member()).unwrap();
    let (create, key) = owner.create(space).unwrap();
    relay.accept(&create);
    relay.accept(&owner.grant(space, &key, revoked.member()).unwrap());

    let version = AttachmentVersion::new(None, &key, 3).unwrap();
    relay.attachment_status(&owner.begin_attachment(space, &key, version).unwrap());
    relay.accept(
        &owner
            .put_attachment_chunk(space, &key, version, 0, b"old")
            .unwrap(),
    );
    relay.accept(&owner.finish_attachment(space, version).unwrap());
    let pending = AttachmentVersion::new(Some(version), &key, 3).unwrap();
    relay.attachment_status(&owner.begin_attachment(space, &key, pending).unwrap());
    let (rotate, key2) = owner
        .rotate(space, &relay.snapshot(&owner, space), revoked.member())
        .unwrap();
    relay.accept(&rotate);
    relay.accept(&owner.grant(space, &key2, newcomer.member()).unwrap());
    let stale = owner
        .put_attachment_chunk(space, &key, pending, 0, b"bad")
        .unwrap();
    assert!(matches!(
        send(&relay.url(), &stale),
        Err(Error::Conflict(_))
    ));
    let request = revoked.get_attachment_chunk(space, version, 0).unwrap();
    assert!(matches!(
        send(&relay.url(), &request),
        Err(Error::Unauthorized)
    ));
    let keys = newcomer
        .open_keys(space, &relay.snapshot(&newcomer, space))
        .unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].epoch(), key2.epoch());

    let request = newcomer.get_attachment_chunk(space, version, 0).unwrap();
    let Response::Attachment(AttachmentResponse::Chunk(chunk)) =
        send(&relay.url(), &request).unwrap()
    else {
        panic!("expected attachment chunk")
    };
    let status = relay.attachment_status(&newcomer.attachment_status(space, version).unwrap());
    assert!(matches!(
        decrypt_attachment_chunk(space, &keys[0], version, 0, &status, &chunk),
        Err(Error::Crypto)
    ));
}

impl Drop for TestRelay {
    fn drop(&mut self) {
        self.server.unblock();
        self.worker.take().unwrap().join().unwrap();
    }
}

#[test]
fn authorized_clients_exchange_updates_and_can_restart() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("relay.json");
    let relay = TestRelay::start(&path);
    let owner = Identity::generate().unwrap();
    let editor = Identity::generate().unwrap();
    let space = SpaceId::generate(owner.member()).unwrap();

    let (create, owner_key) = owner.create(space).unwrap();
    relay.accept(&create);
    let grant = owner.grant(space, &owner_key, editor.member()).unwrap();
    relay.accept(&grant);
    relay.accept(&grant);

    let owner_text = b"private-document-owner-update";
    let editor_text = b"private-document-editor-update";
    let owner_push = owner.push(space, &owner_key, owner_text).unwrap();
    relay.accept(&owner_push);
    let snapshot = relay.snapshot(&editor, space);
    let editor_key = editor.open_key(space, &snapshot).unwrap();
    assert_eq!(
        decrypt_change(space, &editor_key, &snapshot.changes[0]).unwrap(),
        owner_text
    );

    let editor_push = editor.push(space, &editor_key, editor_text).unwrap();
    relay.accept(&editor_push);
    relay.accept(&editor_push);
    drop(relay);

    let state = std::fs::read_to_string(&path).unwrap();
    assert!(!state.contains(std::str::from_utf8(owner_text).unwrap()));
    assert!(!state.contains(std::str::from_utf8(editor_text).unwrap()));
    let snapshot_wire = serde_json::to_string(&snapshot).unwrap();
    assert!(!snapshot_wire.contains(std::str::from_utf8(owner_text).unwrap()));
    let relay = TestRelay::start(&path);
    relay.accept(&editor_push);
    let snapshot = relay.snapshot(&owner, space);
    assert_eq!(snapshot.changes.len(), 2);
    let key = owner.open_key(space, &snapshot).unwrap();
    assert_eq!(
        decrypt_change(space, &key, &snapshot.changes[1]).unwrap(),
        editor_text
    );

    let profile = serde_json::to_vec(&ClientProfile {
        relay: relay.url(),
        space,
        identity: editor.export_secret(),
    })
    .unwrap();
    let loaded: ClientProfile = serde_json::from_slice(&profile).unwrap();
    let loaded_editor = Identity::import_secret(loaded.identity);
    assert_eq!(editor.member(), loaded_editor.member());
    assert_eq!(loaded.space, space);
    assert!(matches!(Relay::open(&path), Err(Error::Unavailable(_))));
}

#[test]
fn outsider_and_revoked_writes_fail_and_remaining_members_get_rotated_keys() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("relay.json");
    let relay = TestRelay::start(&path);
    let owner = Identity::generate().unwrap();
    let revoked = Identity::generate().unwrap();
    let survivor = Identity::generate().unwrap();
    let outsider = Identity::generate().unwrap();
    let space = SpaceId::generate(owner.member()).unwrap();

    let (create, old_key) = owner.create(space).unwrap();
    relay.accept(&create);
    let outsider_pull = outsider.pull(space).unwrap();
    let outsider_push = outsider.push(space, &old_key, b"unauthorized").unwrap();
    assert!(matches!(
        send(&relay.url(), &outsider_pull),
        Err(Error::Unauthorized)
    ));
    assert!(matches!(
        send(&relay.url(), &outsider_push),
        Err(Error::Unauthorized)
    ));
    relay.accept(&owner.grant(space, &old_key, revoked.member()).unwrap());
    relay.accept(&owner.grant(space, &old_key, survivor.member()).unwrap());
    let old_text = b"old authorized change";
    relay.accept(&revoked.push(space, &old_key, old_text).unwrap());

    let initial = relay.snapshot(&owner, space);
    let (rotate, new_key) = owner.rotate(space, &initial, revoked.member()).unwrap();
    relay.accept(&rotate);
    relay.accept(&rotate);
    assert_eq!(new_key.epoch(), 2);
    let stale_push = survivor.push(space, &old_key, b"stale").unwrap();
    assert!(matches!(
        send(&relay.url(), &stale_push),
        Err(Error::Conflict(_))
    ));
    let revoked_pull = revoked.pull(space).unwrap();
    let revoked_push = revoked.push(space, &old_key, b"revoked").unwrap();
    assert!(matches!(
        send(&relay.url(), &revoked_pull),
        Err(Error::Unauthorized)
    ));
    assert!(matches!(
        send(&relay.url(), &revoked_push),
        Err(Error::Unauthorized)
    ));

    let new_text = b"new epoch change";
    relay.accept(&owner.push(space, &new_key, new_text).unwrap());
    let snapshot = relay.snapshot(&survivor, space);
    assert!(!snapshot.members.contains(&revoked.member()));
    let keys = survivor.open_keys(space, &snapshot).unwrap();
    assert_eq!(keys.len(), 2);
    assert_eq!(
        decrypt_change(space, &keys[0], &snapshot.changes[0]).unwrap(),
        old_text
    );
    assert_eq!(
        decrypt_change(space, &keys[1], &snapshot.changes[1]).unwrap(),
        new_text
    );
    assert!(matches!(
        revoked.open_key(space, &snapshot),
        Err(Error::Unauthorized)
    ));
    assert!(matches!(
        decrypt_change(space, &old_key, &snapshot.changes[1]),
        Err(Error::Crypto)
    ));
}

#[test]
fn client_and_relay_reject_tampered_signatures_and_membership_proofs() {
    let temp = tempfile::tempdir().unwrap();
    let relay = TestRelay::start(&temp.path().join("relay.json"));
    let owner = Identity::generate().unwrap();
    let editor = Identity::generate().unwrap();
    let space = SpaceId::generate(owner.member()).unwrap();
    let (create, key) = owner.create(space).unwrap();
    relay.accept(&create);
    relay.accept(&owner.grant(space, &key, editor.member()).unwrap());
    assert!(matches!(
        editor.grant(space, &key, editor.member()),
        Err(Error::Unauthorized)
    ));

    let push = owner.push(space, &key, b"original").unwrap();
    let mut tampered = serde_json::to_value(&push).unwrap();
    tampered["claim"]["command"]["Push"]["epoch"] = 2.into();
    let tampered: SignedRequest = serde_json::from_value(tampered).unwrap();
    assert!(matches!(
        send(&relay.url(), &tampered),
        Err(Error::Unauthorized)
    ));
    relay.accept(&push);
    relay.accept(&editor.push(space, &key, b"editor update").unwrap());
    let snapshot = relay.snapshot(&owner, space);
    let mut wrong_proof = serde_json::to_value(&snapshot.changes[1]).unwrap();
    wrong_proof["author_grant"] = serde_json::to_value(&create).unwrap();
    let wrong_proof: EncryptedChange = serde_json::from_value(wrong_proof).unwrap();
    assert!(matches!(
        decrypt_change(space, &key, &wrong_proof),
        Err(Error::Unauthorized)
    ));
}
