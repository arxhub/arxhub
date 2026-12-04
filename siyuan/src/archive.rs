use crate::{Error, ImportIssue, ImportPlan, ImportReport, Result, convert};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read, Seek, SeekFrom, Write},
};
use zip::ZipArchive;

const MAX_ENTRIES: usize = 10_000;
const MAX_DOCUMENT_BYTES: u64 = 8 * 1024 * 1024;
const MAX_TOTAL_DOCUMENT_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct ImportAsset {
    pub source_path: String,
    pub path: String,
    pub size: u64,
    pub sha256: String,
    #[serde(skip)]
    index: usize,
}

pub struct ImportArchive<R> {
    pub plan: ImportPlan,
    archive: ZipArchive<R>,
}

pub fn read_zip<R: Read + Seek>(mut source: R) -> Result<ImportArchive<R>> {
    let members = member_count(&mut source)?;
    let mut archive = ZipArchive::new(source)?;
    if members != archive.len() || archive.offset() != 0 {
        return Err(Error::invalid(arx_i18n::tr!(
            "duplicate ZIP names or a prefixed archive"
        )));
    }
    if archive.has_overlapping_files()? {
        return Err(Error::invalid(arx_i18n::tr!(
            "overlapping members in the SiYuan export"
        )));
    }
    let mut drafts = Vec::new();
    let mut assets = Vec::new();
    let mut notebooks = BTreeMap::new();
    let mut paths = BTreeSet::new();
    let mut doc_bytes = 0;
    let mut report = ImportReport::default();
    for index in 0..archive.len() {
        let raw = archive.by_index_raw(index)?;
        let name = std::str::from_utf8(raw.name_raw())
            .map_err(|_| Error::invalid(arx_i18n::tr!("archive member name is not UTF-8")))?;
        let path = name.strip_suffix('/').unwrap_or(name);
        let mode = raw.unix_mode().unwrap_or(0) & 0o170000;
        if !valid_path(path)
            || !paths.insert(path.to_lowercase())
            || raw.enclosed_name().is_none()
            || raw.is_symlink()
            || !(matches!(mode, 0 | 0o100000 | 0o040000))
            || raw.encrypted()
        {
            return Err(Error::invalid(
                arx_i18n::tr!("unsafe or duplicate archive member: {name:?}"; name),
            ));
        }
        if raw.is_dir() {
            continue;
        }
        let path = path.to_owned();
        let size = raw.size();
        drop(raw);
        if path
            .rsplit_once('/')
            .is_some_and(|(directory, _)| directory.split('/').any(|part| part == "assets"))
        {
            report.asset_bytes = report
                .asset_bytes
                .checked_add(size)
                .ok_or_else(|| Error::invalid(arx_i18n::tr!("asset size overflow")))?;
            let sha256 = stream(&mut archive.by_index(index)?, size, io::sink())?;
            let name = convert::safe_label(path.rsplit('/').next().unwrap_or("file"), 80);
            assets.push(ImportAsset {
                source_path: path,
                path: format!("Siyuan/assets/{sha256}/{name}.arxlfs"),
                size,
                sha256,
                index,
            });
        } else if let Some(book) = path.strip_suffix("/.siyuan/conf.json") {
            add_budget(0, size, MAX_DOCUMENT_BYTES, "notebook metadata")?;
            let mut data = vec![];
            stream(&mut archive.by_index(index)?, size, &mut data)?;
            match serde_json::from_slice::<serde_json::Value>(&data)
                .ok()
                .and_then(|v| v.get("name")?.as_str().map(str::to_owned))
            {
                Some(name) => {
                    notebooks.insert(book.to_owned(), name);
                }
                None => report.issues.push(ImportIssue {
                    source: path,
                    kind: "notebook_name",
                    detail: "using notebook directory name".into(),
                }),
            }
        } else if path.ends_with(".sy") {
            add_budget(0, size, MAX_DOCUMENT_BYTES, "document")?;
            doc_bytes = add_budget(doc_bytes, size, MAX_TOTAL_DOCUMENT_BYTES, "document total")?;
            let mut bytes = Vec::new();
            let sha256 = stream(&mut archive.by_index(index)?, size, &mut bytes)?;
            match convert::Draft::parse(path.clone(), &bytes, sha256) {
                Ok(draft) => drafts.push(draft),
                Err(_) => report.issues.push(ImportIssue {
                    source: path,
                    kind: "unreadable_document",
                    detail: "invalid or encrypted SiYuan document".into(),
                }),
            }
        } else {
            report.issues.push(ImportIssue {
                source: path,
                kind: "unsupported_entry",
                detail: "only .sy documents and assets/ files were imported".into(),
            });
        }
    }
    if drafts.is_empty() {
        return Err(Error::invalid(arx_i18n::tr!(
            "ZIP contains no plaintext .sy documents"
        )));
    }
    convert::assign_paths(&mut drafts, notebooks);
    let notes = convert::build(drafts, &assets, &mut report)?;
    assets.sort_by(|a, b| a.source_path.cmp(&b.source_path));
    assets.retain(|asset| paths.insert(format!("pointer:{}", asset.path)));
    report.notes = notes.len();
    report.assets = assets.len();
    report.asset_bytes = assets.iter().map(|asset| asset.size).sum();
    Ok(ImportArchive {
        plan: ImportPlan {
            notes,
            assets,
            report,
        },
        archive,
    })
}

// Read the directory count before letting the ZIP library allocate its entry index.
fn member_count(source: &mut (impl Read + Seek)) -> Result<usize> {
    let end = source.seek(SeekFrom::End(0))?;
    let size = end.min(65_535 + 22) as usize;
    let origin = end - size as u64;
    source.seek(SeekFrom::Start(origin))?;
    let mut tail = vec![0; size];
    source.read_exact(&mut tail)?;
    let Some(index) = (0..=size.saturating_sub(22)).rev().find(|index| {
        let record = &tail[*index..];
        record.len() >= 22
            && record.starts_with(b"PK\x05\x06")
            && 22 + usize::from(u16::from_le_bytes([record[20], record[21]])) == record.len()
    }) else {
        return Err(Error::invalid(arx_i18n::tr!(
            "missing ZIP directory record"
        )));
    };
    let record = &tail[index..];
    let short = u16::from_le_bytes([record[10], record[11]]);
    let count = if short == u16::MAX || record[16..20] == [255; 4] {
        let position = (origin + index as u64)
            .checked_sub(20)
            .ok_or_else(|| Error::invalid(arx_i18n::tr!("missing ZIP64 locator")))?;
        source.seek(SeekFrom::Start(position))?;
        let mut locator = [0; 20];
        source.read_exact(&mut locator)?;
        if !locator.starts_with(b"PK\x06\x07") {
            return Err(Error::invalid(arx_i18n::tr!("missing ZIP64 locator")));
        }
        let offset = u64::from_le_bytes(locator[8..16].try_into().expect("fixed record"));
        if offset.checked_add(56).is_none_or(|end| end > position) {
            return Err(Error::invalid(arx_i18n::tr!(
                "invalid ZIP64 directory offset"
            )));
        }
        source.seek(SeekFrom::Start(offset))?;
        let mut directory = [0; 56];
        source.read_exact(&mut directory)?;
        if !directory.starts_with(b"PK\x06\x06") {
            return Err(Error::invalid(arx_i18n::tr!(
                "missing ZIP64 directory record"
            )));
        }
        u64::from_le_bytes(directory[32..40].try_into().expect("fixed record"))
    } else {
        u64::from(short)
    };
    if count > MAX_ENTRIES as u64 {
        return Err(Error::invalid(arx_i18n::tr!(
            "too many entries in the SiYuan export"
        )));
    }
    Ok(count as usize)
}

impl<R: Read + Seek> ImportArchive<R> {
    /// Writes one validated asset without retaining its body in the import plan.
    /// The caller publishes the output only on success.
    pub fn copy_asset(&mut self, asset: &ImportAsset, mut output: impl Write) -> Result<u64> {
        Ok(io::copy(&mut self.open_asset(asset)?, &mut output)?)
    }

    /// Opens a bounded asset reader. Read through EOF to verify the recorded digest.
    pub fn open_asset(&mut self, asset: &ImportAsset) -> Result<impl Read + '_> {
        let Some(expected) = self
            .plan
            .assets
            .iter()
            .find(|item| item.index == asset.index)
        else {
            return Err(Error::invalid(arx_i18n::tr!(
                "asset does not belong to this archive"
            )));
        };
        if expected.source_path != asset.source_path
            || expected.sha256 != asset.sha256
            || expected.path != asset.path
            || expected.size != asset.size
        {
            return Err(Error::invalid(arx_i18n::tr!("asset metadata changed")));
        }
        Ok(VerifiedAsset {
            entry: self.archive.by_index(asset.index)?,
            remaining: asset.size,
            digest: Sha256::new(),
            expected: asset.sha256.clone(),
        })
    }
}

struct VerifiedAsset<R> {
    entry: R,
    remaining: u64,
    digest: Sha256,
    expected: String,
}

impl<R: Read> Read for VerifiedAsset<R> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() {
            return Ok(0);
        }
        let bound = output.len().min(
            self.remaining
                .saturating_add(1)
                .try_into()
                .unwrap_or(usize::MAX),
        );
        let read = self.entry.read(&mut output[..bound])?;
        self.remaining = self.remaining.checked_sub(read as u64).ok_or_else(|| {
            io::Error::other(arx_i18n::tr!("asset expands beyond its declared length"))
        })?;
        if read == 0
            && (self.remaining != 0
                || format!("{:x}", self.digest.clone().finalize()) != self.expected)
        {
            return Err(io::Error::other(arx_i18n::tr!(
                "asset length or digest changed after planning"
            )));
        }
        self.digest.update(&output[..read]);
        Ok(read)
    }
}

fn add_budget(current: u64, next: u64, max: u64, name: &str) -> Result<u64> {
    current
        .checked_add(next)
        .filter(|total| *total <= max)
        .ok_or_else(|| {
            Error::invalid(
                arx_i18n::tr!("{name} exceeds the import limit of {max} bytes"; name, max),
            )
        })
}

pub(crate) fn valid_path(path: &str) -> bool {
    path.len() <= 2048
        && !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".." | ".arxhub"))
}

fn stream(input: &mut impl Read, expected: u64, mut output: impl Write) -> Result<String> {
    let mut hash = Sha256::new();
    let mut bytes = [0; 64 * 1024];
    let mut total = 0u64;
    let mut input = input.take(expected.saturating_add(1));
    loop {
        let read = input.read(&mut bytes)?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > expected {
            return Err(Error::invalid(arx_i18n::tr!(
                "member expands beyond its declared length"
            )));
        }
        hash.update(&bytes[..read]);
        output.write_all(&bytes[..read])?;
    }
    if total != expected {
        return Err(Error::invalid(arx_i18n::tr!(
            "member ended before its declared length"
        )));
    }
    Ok(format!("{:x}", hash.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncated_zip64_asset_is_an_error_at_any_declared_size() {
        assert!(stream(&mut io::empty(), u64::MAX, io::sink()).is_err());
    }
}
