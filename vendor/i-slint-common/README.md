
This crate contains internal data structures and code that is shared between
the i-slint-core and the i-slint-compiler crates.

**NOTE**: This library is an **internal** crate of the [Slint project](https://slint.dev).
This crate should **not be used directly** by applications using Slint.
You should use the `slint` crate instead.

**WARNING**: This crate does not follow the semver convention for versioning and can
only be used with `version = "=x.y.z"` in Cargo.toml.

ArxHub pins this copy to Slint 1.18.1. The workspace patch keeps the public
styled-text entry points required by the compiler and runtime. Markdown input
returns a diagnostic, and plain styled text uses the upstream implementation.
The application parses Markdown in arx-lezer. Recheck the upstream markdown
feature and the compiler diagnostic when updating Slint.
