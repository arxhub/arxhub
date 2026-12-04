use crate::{Error, Kind, Replica, Result, format, text::TextFile};
use arx_core::runtime::ServicePlugin;
use automerge::{ObjId, ReadDoc, transaction::Transactable};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Encodes one file format into Automerge and projects the merged state back to the file.
pub trait ObjectFormat {
    fn extension(&self) -> &'static str;

    fn is_source_text(&self) -> bool {
        false
    }

    fn kind(&self) -> Kind {
        Kind::Other
    }

    fn import(&self, object: FormatWrite<'_>, bytes: &[u8]) -> Result<()>;
    fn project(&self, object: FormatRead<'_>) -> Result<Vec<u8>>;
    fn apply_external(&self, object: FormatWrite<'_>, bytes: &[u8]) -> Result<()>;

    #[cfg(not(target_arch = "wasm32"))]
    fn referenced_paths(&self, _object: FormatRead<'_>) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn equivalent(&self, left: &[u8], right: &[u8]) -> bool {
        left == right
    }
}

pub struct FormatRead<'a> {
    pub(crate) replica: &'a Replica,
    pub(crate) id: &'a str,
    pub(crate) object: ObjId,
}

impl FormatRead<'_> {
    #[must_use]
    pub fn state(&self) -> (&impl ReadDoc, &ObjId) {
        (&self.replica.doc, &self.object)
    }
}

pub struct FormatWrite<'a> {
    pub(crate) replica: &'a mut Replica,
    pub(crate) id: &'a str,
    pub(crate) object: ObjId,
}

impl FormatWrite<'_> {
    /// Formats own their object fields except the repository's `path` and `links`.
    /// The caller commits the transaction after the handler succeeds.
    #[must_use]
    pub fn state(&mut self) -> (&mut impl Transactable, &ObjId) {
        (&mut self.replica.doc, &self.object)
    }
}

#[derive(Clone)]
pub struct FormatContribution(Rc<dyn ObjectFormat>);

impl FormatContribution {
    pub fn new(format: impl ObjectFormat + 'static) -> Self {
        Self(Rc::new(format))
    }
}

#[derive(Clone, Default)]
pub struct FormatRegistry(Rc<BTreeMap<&'static str, FormatContribution>>);

impl FormatRegistry {
    pub fn builtins() -> Self {
        let mut formats = Self::default();
        formats.register(format::Note).expect("unique note format");
        formats
            .register(format::Workbook)
            .expect("unique workbook format");
        for extension in text_file_extensions() {
            formats
                .register(TextFile(extension))
                .expect("unique text format");
        }
        formats
    }

    pub fn register(&mut self, format: impl ObjectFormat + 'static) -> Result<()> {
        self.insert(FormatContribution::new(format))
    }

    fn insert(&mut self, format: FormatContribution) -> Result<()> {
        let extension = format.0.extension();
        if !valid_extension(extension) {
            return Err(Error::invalid(format!(
                "invalid object format extension: {extension}"
            )));
        }
        let formats = Rc::make_mut(&mut self.0);
        if formats.contains_key(extension) {
            return Err(Error::invalid(format!(
                "duplicate object format: .{extension}"
            )));
        }
        formats.insert(extension, format);
        Ok(())
    }

    pub fn handles(&self, path: &str) -> bool {
        self.handler(path).is_some()
    }

    pub fn is_source_extension(&self, extension: &str) -> bool {
        self.0.get(extension).is_some_and(|c| c.0.is_source_text())
    }

    pub(crate) fn handler(&self, path: &str) -> Option<Rc<dyn ObjectFormat>> {
        let extension = extension(path)?;
        self.0
            .get(extension)
            .map(|contribution| contribution.0.clone())
    }
}

pub fn format_registry_plugin() -> ServicePlugin {
    ServicePlugin::new("object-formats", |context| {
        let mut registry = FormatRegistry::default();
        for (extension, contribution) in context.contributions::<FormatContribution>()? {
            if extension != contribution.0.extension() {
                return Err("format contribution key does not match the handler extension".into());
            }
            registry.insert(contribution.clone())?;
        }
        context.publish(registry)
    })
    .collects::<FormatContribution>()
    .provides::<FormatRegistry>()
}

pub fn format_plugin(id: &'static str, format: impl ObjectFormat + 'static) -> ServicePlugin {
    ServicePlugin::new(id, |context| {
        context.contribute(format.extension(), FormatContribution::new(format))
    })
    .contributes::<FormatContribution>()
}

pub fn arx_format_plugin() -> ServicePlugin {
    format_plugin("arx-format", format::Note)
}

pub fn arxs_format_plugin() -> ServicePlugin {
    format_plugin("arxs-format", format::Workbook)
}

const TEXT_FORMATS: &[(&str, &str)] = &[
    ("markdown-format", "md"),
    ("markdown-long-format", "markdown"),
    ("plain-text-format", "txt"),
    ("rust-source-format", "rs"),
    ("json-source-format", "json"),
    ("toml-source-format", "toml"),
    ("javascript-source-format", "js"),
    ("typescript-source-format", "ts"),
    ("css-source-format", "css"),
    ("html-source-format", "html"),
    ("yaml-source-format", "yaml"),
    ("yml-source-format", "yml"),
    ("shell-source-format", "sh"),
    ("python-source-format", "py"),
    ("sql-source-format", "sql"),
];

// These are UTF-8 repository formats. The highlight catalog also contains ambiguous
// extensions (e.g. binary signatures), so it cannot decide what the vault imports.
const CODE_EXTENSIONS: &[&str] = &[
    "c",
    "h",
    "cc",
    "cpp",
    "cxx",
    "hpp",
    "hh",
    "hxx",
    "cs",
    "go",
    "java",
    "kt",
    "kts",
    "swift",
    "m",
    "mm",
    "dart",
    "scala",
    "groovy",
    "gradle",
    "rb",
    "php",
    "phtml",
    "lua",
    "pl",
    "pm",
    "r",
    "jl",
    "pyw",
    "mjs",
    "cjs",
    "jsx",
    "mts",
    "cts",
    "tsx",
    "vue",
    "htm",
    "xml",
    "xsd",
    "xsl",
    "scss",
    "sass",
    "less",
    "bash",
    "zsh",
    "ksh",
    "ps1",
    "psm1",
    "ini",
    "properties",
    "dockerfile",
    "cmake",
    "diff",
    "patch",
    "proto",
    "wat",
    "wast",
    "clj",
    "cljs",
    "hs",
    "fs",
    "erl",
    "ml",
];

pub fn text_format_plugins() -> impl Iterator<Item = ServicePlugin> {
    let code = ServicePlugin::new("source-code-formats", |context| {
        for &extension in CODE_EXTENSIONS {
            context.contribute(extension, FormatContribution::new(TextFile(extension)))?;
        }
        Ok(())
    })
    .contributes::<FormatContribution>();
    TEXT_FORMATS
        .iter()
        .map(|&(id, extension)| format_plugin(id, TextFile(extension)))
        .chain(std::iter::once(code))
}

pub fn text_file_extensions() -> impl Iterator<Item = &'static str> {
    TEXT_FORMATS
        .iter()
        .map(|&(_, extension)| extension)
        .chain(CODE_EXTENSIONS.iter().copied())
}

pub fn extension(path: &str) -> Option<&str> {
    let name = path.rsplit('/').next()?;
    match name {
        "Dockerfile" => return Some("dockerfile"),
        "Jenkinsfile" => return Some("groovy"),
        "PKGBUILD" | ".bashrc" | ".zshrc" => return Some("sh"),
        _ => {}
    }
    let (_, extension) = name.rsplit_once('.')?;
    if extension.bytes().any(|b| b.is_ascii_uppercase())
        && let Some(known) = text_file_extensions().find(|ext| ext.eq_ignore_ascii_case(extension))
    {
        return Some(known);
    }
    valid_extension(extension).then_some(extension)
}

fn valid_extension(extension: &str) -> bool {
    !extension.is_empty()
        && extension.len() <= 32
        && extension
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}
