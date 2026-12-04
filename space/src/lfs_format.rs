//! Portable repository format for an immutable attachment reference.
use arx_collaboration::{Error, FormatRead, FormatWrite, ObjectFormat, format_plugin};
use arx_core::runtime::ServicePlugin;
use arx_relay::LfsPointer;
use automerge::{ReadDoc, transaction::Transactable};

struct PointerFormat;

pub fn parse_auto_download_limit(value: &str) -> Result<u64, std::num::ParseIntError> {
    value.trim().parse()
}

pub fn auto_download(size: u64, limit: u64) -> bool {
    limit > 0 && size <= limit
}

pub fn parse_pointer(raw: &[u8]) -> arx_collaboration::Result<LfsPointer> {
    let bad = |msg: &str| Error::Invalid(msg.to_owned());
    if raw.len() > 1024 {
        return Err(bad("oversized LFS pointer"));
    }
    std::str::from_utf8(raw)
        .map_err(|_| bad("invalid LFS pointer"))?
        .trim()
        .parse()
        .map_err(|e: arx_relay::Error| bad(&e.to_string()))
}

impl ObjectFormat for PointerFormat {
    fn extension(&self) -> &'static str {
        "arxlfs"
    }

    fn import(&self, mut object: FormatWrite<'_>, bytes: &[u8]) -> arx_collaboration::Result<()> {
        let pointer = parse_pointer(bytes)?.to_string();
        let (doc, entry) = object.state();
        doc.put(entry, "pointer", pointer)?;
        Ok(())
    }

    fn project(&self, object: FormatRead<'_>) -> arx_collaboration::Result<Vec<u8>> {
        let (doc, entry) = object.state();
        let mut versions = std::collections::BTreeSet::new();
        for (value, _) in doc.get_all(entry, "pointer")? {
            let raw = value
                .as_str()
                .ok_or_else(|| Error::Invalid("invalid stored LFS pointer".into()))?;
            versions.insert(parse_pointer(raw.as_bytes())?.to_string());
        }
        if versions.len() != 1 {
            return Err(Error::Invalid(format!(
                "LFS pointer requires resolution: {versions:?}"
            )));
        }
        Ok(format!("{}\n", versions.first().expect("single pointer")).into_bytes())
    }

    fn apply_external(
        &self,
        object: FormatWrite<'_>,
        bytes: &[u8],
    ) -> arx_collaboration::Result<()> {
        self.import(object, bytes)
    }
}

pub fn lfs_format_plugin() -> ServicePlugin {
    format_plugin("lfs-format", PointerFormat)
}
