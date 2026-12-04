# Native CodeMirror language catalog

The source is the MIT / Unicode-3.0 distribution of [codemirror-rs 0.1.5](https://crates.io/crates/codemirror-rs/0.1.5).
The catalog and language documents include their upstream editor-service dependencies.
ArxSource consumes the parser and highlight spans through `lib.rs`.
Upstream notices are in [licenses](licenses).

Local changes to carry when refreshing the distribution:

- `components/mod.rs` connects the catalog to the workspace's `arx-lezer` LR runtime.
  The JavaScript grammar, external tokenizers and TypeScript/JSX variants use that runtime.
  The state module shares its parse error type.
- The Markdown catalog adapter reads the workspace's native Markdown tree. ArxSource
  renders Markdown and JSON through its own existing projections.
- Eight atomic updates use the Rust 1.94 spelling `fetch_update`. Four match guards
  use syntax supported by that compiler.
- The catalog exports the parent of a highlight tag for mapping tags to UIKit roles.
