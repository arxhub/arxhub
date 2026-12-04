# SiYuan import

`read_zip` opens a plaintext SiYuan export from a seekable reader. It checks paths and sizes and produces a preview before any workspace change. The archive is never unpacked into a directory. ZIP members use stored or deflate compression. The import limits are 10,000 entries, 8 MiB per note and 128 MiB of note JSON. Asset bodies are streamed.

Notebook settings and parent document paths supply the destination hierarchy. The plan converts text, headings, lists, task marks, tables, code, and references. Unsupported blocks retain an inert copy of the source JSON. The report lists any unsupported constructs and missing targets. Document envelopes use a stable identifier derived from the source document ID, and imported blocks carry their SiYuan IDs as `arxId`. [SiYuan’s .sy format reference](https://github.com/siyuan-note/siyuan/blob/master/docs/SY-FORMAT.md)

Asset links point to deterministic content-addressed `.arxlfs` paths. Callers store or upload each asset with `open_asset` or `copy_asset`. A full read checks the recorded length, ZIP CRC, and SHA-256. The plan retains asset metadata while the reader streams bodies.

`ImportPlan::apply` adds new notes to a replica and leaves previously imported notes intact, including local edits or renames. Updated source documents and occupied destinations appear as conflicts. A caller that wants an aggregate-only, read-only report can run:

```sh
cargo run --locked -p arx-siyuan --example dry_run -- EXPORT.zip
```
