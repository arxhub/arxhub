# Encrypted relay demo

From the repository root, start the relay and create a space:

```sh
cargo run --locked -p arx-relay --bin arx-relay -- 127.0.0.1:4178 target/relay.json
```

In another terminal:

```sh
cargo run --locked -p arx-space -- create http://127.0.0.1:4178/commands target/owner.json
cargo run --quiet --locked -p arx-space -- address target/owner.json > target/address.json
cargo run --quiet --locked -p arx-space -- device target/address.json target/reader.json > target/reader-member.json
cargo run --locked -p arx-space -- grant target/owner.json target/reader-member.json
```

Profiles contain private keys. The relay sees public device keys, membership, epochs, ciphertext sizes, and attachment version metadata. Documents and attachment contents are encrypted on the sending device. Recipients check the author's signature and the owner's membership grant before opening the ciphertext.

The primary account device can sign a binding for another device with independent keys. The owner accepts it with `grant-device`. Revoking either device rotates the space key once and removes the entire account from that space. Other spaces keep their own membership and keys. Profiles use the same format for primary and secondary devices.

## Large attachments

```sh
cargo run --locked -p arx-relay --bin arx-attachment -- put-lfs target/owner.json input.bin target/attachment.json
cargo run --locked -p arx-relay --bin arx-attachment -- get-lfs target/reader.json target/attachment.json output.bin target/reader-cache
cargo run --locked -p arx-relay --bin arx-attachment -- get-lfs target/reader.json target/attachment.json prefix.bin target/reader-cache 0 128
cargo run --locked -p arx-relay --bin arx-attachment -- put-lfs target/owner.json revised.bin target/revision.json target/attachment.json
```

The pointer is portable JSON. The CLI also prints a stable `arx-lfs-v2` identifier and reports the chunk payload bytes it transferred, excluding JSON and HTTP overhead. The same bytes and previous pointer produce the same version identifier within a space and epoch, even after an interrupted upload or when the source has another local name. Existing `arx-lfs-v1` references remain readable and can serve as the previous version of a new upload.

The client streams files through FastCDC with a 128 KiB minimum, 512 KiB target, and 1 MiB maximum. The file size and byte offsets use unsigned 64-bit integers. Each manifest page holds up to 256 ordered chunk references. The signed header authenticates a Merkle root covering the pages. A range reader verifies the pages it needs and retrieves the chunks that overlap the requested bytes. The native uploader uses temporary disk space for chunk references and hashes.

The relay stores one encrypted blob per keyed chunk ID within each space and epoch. Clients check each chunk's authenticated encryption and keyed fingerprint. Retrying an interrupted upload resumes from the first uncommitted page and requests the missing chunks in that page. Downloads reuse a local encrypted chunk cache across retries and versions. The installation selects its own automatic download threshold. Staging and full downloads need enough local storage, and browser caching is subject to the browser's storage quota.

The relay can observe repeated chunks within a space and epoch, explicit version ancestry, sizes, and access patterns. Chunk boundary seeds and fingerprints change with the space and epoch. Revocation prevents future access to the relay and newer epochs. Devices may retain old keys, ciphertext, or plaintext they already received. The demo retains earlier versions and partial uploads on disk.

## Legacy attachment tickets

```sh
cargo run --locked -p arx-relay --bin arx-attachment -- upload target/owner.json input.bin target/attachment.json
cargo run --locked -p arx-relay --bin arx-attachment -- read target/reader.json target/attachment.json output.bin
cargo run --locked -p arx-relay --bin arx-attachment -- read target/reader.json target/attachment.json prefix.bin 0 128
cargo run --locked -p arx-relay --bin arx-attachment -- upload target/owner.json revised.bin target/revision.json target/attachment.json
```

An upload ticket names one immutable attachment version. Repeat an interrupted upload with the same source and ticket to continue from the uploaded 64 KiB chunks. A resumed download uses its local `.part` and `.part.json` checkpoint and fetches only the relevant chunks. The relay keeps old completed versions. Files up to 16 MiB fit this demo.

Existing tickets continue to work through `read`. To place an older attachment in the deduplicated store, read it with an authorized device and publish the resulting file through `put-lfs`.

A new device receives the current epoch key. It can read attachment versions encrypted in that epoch. Surviving devices retain their earlier envelopes and can open older versions. An upload interrupted by an epoch change needs a new ticket. Revocation stops future relay access and key grants. Devices may already have downloaded earlier keys and contents.

The demo uses loopback HTTP and a single relay process per state file. A relay can omit or replay previously signed data. Profile storage, traffic metadata protection, and deployment authentication are outside this prototype.
