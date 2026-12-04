//! Slint library entry point for applications and UI plugins.

/// File to register as the `uikit` path in Slint's compiler configuration.
pub const SLINT_LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/index.slint");
