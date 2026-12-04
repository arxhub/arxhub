use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
struct Plugin {
    #[serde(rename = "crate")]
    name: String,
    blocks: Vec<Renderer>,
}
#[derive(Deserialize)]
struct Renderer {
    kind: String,
    rust: String,
    component: String,
    file: PathBuf,
}

fn ident(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

pub struct ExternalViews {
    pub imports: String,
    pub branches: String,
    pub kinds: Vec<String>,
}

pub fn load(out: &Path, builtin: impl Iterator<Item = &'static str>) -> ExternalViews {
    let list = Path::new("compose-plugins.json");
    println!("cargo:rerun-if-changed={}", list.display());
    let manifests: Vec<PathBuf> =
        serde_json::from_slice(&fs::read(list).expect("read compose-plugins.json"))
            .expect("parse compose-plugins.json");
    let mut views = ExternalViews {
        imports: String::new(),
        branches: String::new(),
        kinds: vec![],
    };
    let mut kinds: BTreeSet<String> = builtin.map(str::to_owned).collect();
    let mut imports = BTreeMap::new();
    let mut packages = BTreeSet::new();
    let mut registrations = String::from(
        "fn external_compose_plugins() -> Vec<arx_core::runtime::ServicePlugin> { vec![\n",
    );
    for path in manifests {
        println!("cargo:rerun-if-changed={}", path.display());
        let plugin: Plugin = serde_json::from_slice(
            &fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
        )
        .expect("parse Compose plugin");
        assert!(
            ident(&plugin.name) && packages.insert(plugin.name.clone()),
            "duplicate or invalid Rust crate identifier"
        );
        let root = path.canonicalize().expect("resolve plugin manifest");
        let root = root.parent().expect("plugin manifest directory");
        writeln!(
            registrations,
            "arx_core::runtime::ServicePlugin::new({:?}, |ctx| {{",
            plugin.name
        )
        .unwrap();
        for r in plugin.blocks {
            assert!(
                ident(&r.component) && ident(&r.rust),
                "invalid Compose component or Rust block type"
            );
            assert!(
                r.kind
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
                    && !r.kind.is_empty()
                    && kinds.insert(r.kind.clone()),
                "duplicate or invalid Compose type {}",
                r.kind
            );
            let slint = root
                .join(r.file)
                .canonicalize()
                .expect("resolve plugin Slint file");
            assert!(
                slint.starts_with(root) && slint.extension().is_some_and(|ext| ext == "slint"),
                "expected a .slint file inside the plugin package"
            );
            println!("cargo:rerun-if-changed={}", slint.display());
            let next = imports.len();
            let alias = imports
                .entry((slint.clone(), r.component.clone()))
                .or_insert_with(|| {
                    let alias = format!("PluginBlock{next}");
                    writeln!(
                        views.imports,
                        "import {{ {} as {alias} }} from {:?};",
                        r.component,
                        slint.to_str().expect("UTF-8 Slint path")
                    )
                    .unwrap();
                    alias
                });
            views.kinds.push(r.kind.clone());
            writeln!(
                views.branches,
                "if root.block.kind == {:?} && root.block.extension-view: {alias} {{
                block: root.block; file: root.file; touch: root.touch; compact: root.compact;
                activated => {{ root.activated(); }}
                edited(field,value) => {{ root.edited(field,value); }}
            }}",
                r.kind
            )
            .unwrap();
            writeln!(
                registrations,
                "crate::compose_blocks::register_external::<{}::{}>(ctx, {:?})?;",
                plugin.name, r.rust, r.kind
            )
            .unwrap();
        }
        registrations.push_str("Ok(()) }).contributes::<crate::BlockAction>().contributes::<crate::ComposeBlockHandlers>(),\n");
    }
    registrations.push_str("] }\n");
    fs::write(out.join("external-compose.rs"), registrations)
        .expect("write static Compose plugin composition");
    views
}
