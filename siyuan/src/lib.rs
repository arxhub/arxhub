//! Imports plaintext SiYuan .sy.zip exports into a replica and stages asset metadata.
mod archive;
mod convert;

use arx_collaboration::{Kind, Replica};
use arx_core::runtime::ServicePlugin;
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, io};

pub use archive::{ImportArchive, ImportAsset, read_zip};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Replica(#[from] arx_collaboration::Error),
}

impl Error {
    fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Default, Serialize)]
pub struct ImportReport {
    pub notes: usize,
    pub assets: usize,
    pub asset_bytes: u64,
    pub issues: Vec<ImportIssue>,
}

#[derive(Debug, Serialize)]
pub struct ImportIssue {
    pub source: String,
    pub kind: &'static str,
    pub detail: String,
}

#[derive(Debug)]
pub struct ImportNote {
    pub source_id: String,
    pub path: String,
    pub bytes: Vec<u8>,
    source_sha256: String,
    document_refs: Vec<String>,
}

#[derive(Debug)]
pub struct ImportPlan {
    pub notes: Vec<ImportNote>,
    pub assets: Vec<ImportAsset>,
    pub report: ImportReport,
}

#[derive(Debug, Default, Serialize)]
pub struct ApplyReport {
    pub created: usize,
    pub already_imported: usize,
    pub conflicts: Vec<ImportIssue>,
    pub objects: BTreeMap<String, String>,
}

impl ImportPlan {
    /// Adds new documents as one replica operation. Reimports never replace existing content.
    pub fn apply(&self, replica: &mut Replica) -> Result<ApplyReport> {
        let mut branch = replica.fork();
        let mut by_path = BTreeMap::new();
        let mut known = BTreeMap::new();
        for object in branch.objects()? {
            by_path.insert(object.path.clone(), ());
            if object.kind != Kind::Arx {
                continue;
            }
            let file: Value = serde_json::from_slice(&branch.file(&object.id)?)?;
            let marker = &file["siyuan"];
            if let (Some(id), Some(digest)) =
                (marker["sourceId"].as_str(), marker["sha256"].as_str())
            {
                known
                    .entry(id.to_owned())
                    .or_insert_with(Vec::new)
                    .push((object.id, digest.to_owned()));
            }
        }
        let mut report = ApplyReport::default();
        let mut created = Vec::new();
        for note in &self.notes {
            match known.get(&note.source_id).map(Vec::as_slice) {
                Some([(id, hash)]) if hash == &note.source_sha256 => {
                    report.already_imported += 1;
                    report.objects.insert(note.source_id.clone(), id.clone());
                }
                Some(_) => report.conflicts.push(conflict(
                    note,
                    "source identity already imported with different or ambiguous content",
                )),
                None if by_path.contains_key(&note.path) => report
                    .conflicts
                    .push(conflict(note, "destination path already used")),
                None => {
                    let id = branch.create(&note.path, &note.bytes)?;
                    by_path.insert(note.path.clone(), ());
                    report.objects.insert(note.source_id.clone(), id.clone());
                    created.push((note, id));
                    report.created += 1;
                }
            }
        }
        for (note, id) in created {
            for target in &note.document_refs {
                if let Some(target_id) = report.objects.get(target)
                    && *target_id != id
                {
                    branch.link(&id, target_id)?;
                }
            }
        }
        if report.created > 0 {
            replica.merge(&mut branch)?;
        }
        Ok(report)
    }
}

fn conflict(note: &ImportNote, detail: &str) -> ImportIssue {
    ImportIssue {
        source: note.source_id.clone(),
        kind: "conflict",
        detail: detail.into(),
    }
}

#[derive(Clone, Copy)]
pub struct SiYuanImporter;

impl SiYuanImporter {
    pub fn read_zip<R: io::Read + io::Seek>(&self, source: R) -> Result<ImportArchive<R>> {
        read_zip(source)
    }
}

pub fn plugin() -> ServicePlugin {
    ServicePlugin::new("siyuan-import", |ctx| ctx.publish(SiYuanImporter))
        .provides::<SiYuanImporter>()
}

/// MIME fallback for a vault attachment whose source offered only a filename.
pub fn attachment_mime(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "aac" => "audio/aac",
        "webm" => "video/webm",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "ogv" => "video/ogg",
        "mkv" => "video/x-matroska",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        _ => "application/octet-stream",
    }
}
