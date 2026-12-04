//! Runtime half of the build-time ArxCompose block contract.
pub use arx_collaboration::{BlockCommand, NoteBlock, Replica};
pub use serde_json::Value;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub type Field = (String, String, String);

/// The view receives rows of (key, label, value) fields and emits edits by key.
/// The owning plugin validates edits against the current block and uses document history.
pub trait Block {
    const KIND: &'static str;
    const LABEL: &'static str;
    const ORDER: u8;
    fn template() -> Value;
    fn read(block: &NoteBlock) -> Result<(String, Vec<Vec<Field>>)>;
    fn edit(
        replica: &mut Replica,
        note: &str,
        block: &NoteBlock,
        key: &str,
        value: &str,
    ) -> Result<()>;
}
