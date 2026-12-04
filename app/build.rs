#[path = "../i18n/catalogs.rs"]
mod catalogs;
mod compose_build;
use std::{
    collections::HashMap,
    env,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

// Each renderer exposes the BlockView inputs and reports edits through edited(field, value).
const VIEWS: &[(&str, &str, &str, bool)] = &[
    ("paragraph", "ParagraphView", "paragraph.slint", true),
    ("heading", "ParagraphView", "paragraph.slint", true),
    ("code_block", "ParagraphView", "paragraph.slint", true),
    ("image_block", "AssetBlock", "compose-blocks.slint", true),
    ("attachment", "AssetBlock", "compose-blocks.slint", true),
    ("conflict", "ConflictBlock", "compose-blocks.slint", true),
    ("select", "ChoiceBlock", "compose-blocks.slint", true),
    ("live_block", "LiveBlock", "live-block.slint", false),
    ("math_block", "FormulaView", "formula.slint", true),
    ("section", "SectionBlock", "compose-blocks.slint", true),
    (
        "horizontal_rule",
        "DividerBlock",
        "reference-blocks.slint",
        false,
    ),
    ("table", "NoteTableView", "note-table.slint", false),
    (
        "spreadsheet_embed",
        "SheetsView",
        "plugins/sheets.slint",
        true,
    ),
    (
        "read_only",
        "ReadOnlyBlock",
        "reference-blocks.slint",
        false,
    ),
    (
        "document_link",
        "DocumentLinkBlock",
        "reference-blocks.slint",
        false,
    ),
];

fn view_condition(kind: &str, requires_rows: bool) -> String {
    let rows = if requires_rows {
        " && root.block.rows.length > 0"
    } else {
        ""
    };
    format!("(root.block.kind == {kind:?}{rows})")
}

const SETTINGS: &[(&str, &str, &str)] = &[
    ("language", "Language", "plugins/language.slint"),
    ("data", "Data", "plugins/data-settings.slint"),
    ("appearance", "Appearance", "plugins/appearance.slint"),
    (
        "attachments",
        "Attachment",
        "plugins/attachment-settings.slint",
    ),
    ("plugins", "Plugin", "plugins/document-settings.slint"),
    ("about", "About", "plugins/about.slint"),
    ("hotkeys", "Hotkey", "plugins/hotkey-settings.slint"),
];

fn settings_views(out: &Path) {
    let mut controls = String::new();
    let mut source = String::from(
        "import { SettingsNavItem, SettingsSection } from \"@demo-ui/settings-section.slint\";\n",
    );
    let mut ids = String::new();
    let mut navigation = String::from(
        "export global SettingsNavigation { private property <SettingsNavItem> empty;\n\
         public pure function item(id: string) -> SettingsNavItem {\n",
    );
    for (id, name, file) in SETTINGS {
        assert_eq!(SETTINGS.iter().filter(|view| view.0 == *id).count(), 1);
        writeln!(
            source,
            "import {{ {name}Controls, {name}Section }} from \"@demo-ui/{file}\";"
        )
        .unwrap();
        writeln!(
            controls,
            "export {{ {name}Controls }} from \"@demo-ui/{file}\";"
        )
        .unwrap();
        writeln!(
            navigation,
            "if id == {id:?} {{ return {name}Controls.navigation; }}"
        )
        .unwrap();
        writeln!(ids, "pub const {}: &str = {id:?};", id.to_ascii_uppercase()).unwrap();
    }
    let built_in: Vec<_> = SETTINGS.iter().map(|view| view.0).collect();
    writeln!(ids, "const BUILT_IN: &[&str] = &{built_in:?};").unwrap();
    fs::write(out.join("settings-ids.rs"), ids).expect("write settings IDs");
    source.push_str("export component SettingsView inherits SettingsSection {\n in property <string> section-id;\n");
    for (id, name, _) in SETTINGS {
        writeln!(
            source,
            "if root.section-id == {id:?}: {name}Section {{
            touch: root.touch;
            page: root.page;
            vault-id <=> root.vault-id;
            open-detail(id,title) => {{ root.open-detail(id,title); }}
        }}"
        )
        .unwrap();
    }
    source.push_str("}\n");
    navigation.push_str("return self.empty; } }\n");
    source.push_str(&navigation);
    let host = out.join("settings-view.slint");
    fs::write(&host, source).expect("write Slint settings renderer");
    fs::write(out.join("settings-controls.slint"), controls).expect("write Slint settings globals");
}

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-arg-cdylib=-Wl,--wrap=AInputQueue_preDispatchEvent");
        android_picker(&out);
    }
    let host = out.join("block-view.slint");
    let mut source = String::from(
        "import { BlockRow } from \"@demo-ui/block-model.slint\";\n\
         import { ExtensionBlock } from \"@demo-ui/compose-blocks.slint\";\n\
         import { UnavailableView } from \"@demo-ui/unavailable.slint\";\n",
    );
    let external = compose_build::load(&out, VIEWS.iter().map(|view| view.0));
    source.push_str(&external.imports);
    let mut imports = std::collections::BTreeSet::new();
    for (kind, component, file, _) in VIEWS {
        assert_eq!(VIEWS.iter().filter(|view| view.0 == *kind).count(), 1);
        if imports.insert(component) {
            writeln!(source, "import {{ {component} }} from \"@demo-ui/{file}\";").unwrap();
        }
    }

    source.push_str(
        "export component BlockView inherits VerticalLayout {\n\
         in property <BlockRow> block;\n\
         in property <string> file;\n\
         in property <bool> touch;\n\
         in property <bool> compact;\n\
         callback activated();\n\
         callback edited-child(string, string, string);\n\
         callback edited(string, string);\n",
    );
    for (kind, component, _, requires_rows) in VIEWS {
        let condition = view_condition(kind, *requires_rows);
        let file = match *component {
            "AssetBlock" => "file: root.file; commit-file: root.file;",
            "ChoiceBlock" | "ConflictBlock" => "commit-file: root.file;",
            "LiveBlock" | "SectionBlock" | "ParagraphView" | "FormulaView" => "file: root.file;",
            "NoteTableView" => {
                "file: root.file; edited-child(id, field, value) => { root.edited-child(id, field, value); }"
            }
            _ => "",
        };
        writeln!(
            source,
            "if {condition} : {component} {{\n\
             block: root.block;\n\
             {file}\n\
             touch: root.touch;\n\
             compact: root.compact;\n\
             activated => {{ root.activated(); }}\n\
             edited(field, value) => {{ root.edited(field, value); }}\n\
             }}"
        )
        .unwrap();
    }

    source.push_str(&external.branches);
    let available = VIEWS
        .iter()
        .map(|(kind, _, _, requires_rows)| view_condition(kind, *requires_rows))
        .chain(
            external
                .kinds
                .iter()
                .map(|kind| format!("(root.block.kind == {kind:?} && root.block.extension-view)")),
        )
        .collect::<Vec<_>>()
        .join(" || ");
    let kinds = VIEWS
        .iter()
        .map(|(kind, _, _, _)| view_condition(kind, false))
        .chain(
            external
                .kinds
                .iter()
                .map(|kind| view_condition(kind, false)),
        )
        .collect::<Vec<_>>()
        .join(" || ");
    let extension = format!("(!({kinds}) && root.block.extension-view)");
    writeln!(
        source,
        "if {extension} : ExtensionBlock {{
             block: root.block; touch: root.touch;
             activated => {{ root.activated(); }}
             edited(field, value) => {{ root.edited(field, value); }}
         }}\nif !({available}) && !{extension} : UnavailableView {{ block: root.block; }}\n}}"
    )
    .unwrap();
    fs::write(&host, source).expect("write Slint block renderer");

    settings_views(&out);
    let translations = out.join("translations");
    let locale_dir = translations.join("ru/LC_MESSAGES");
    fs::create_dir_all(&locale_dir).unwrap();
    fs::write(
        locale_dir.join("arx-demo.po"),
        catalogs::load(Path::new("..")).to_string(),
    )
    .unwrap();
    let config = slint_build::CompilerConfiguration::new()
        .with_default_translation_context(slint_build::DefaultTranslationContext::None)
        .with_bundled_translations(translations)
        .with_library_paths(HashMap::from([
            ("demo-ui".into(), PathBuf::from("ui")),
            ("compose-ui".into(), PathBuf::from("ui/compose-api.slint")),
            ("demo-views".into(), host),
            ("settings-ui".into(), out),
            ("uikit".into(), PathBuf::from(arx_uikit::SLINT_LIBRARY)),
        ]))
        .with_style("fluent".into());
    slint_build::compile_with_config("ui/main.slint", config).expect("compile Slint interface");
}

fn android_picker(out: &Path) {
    use std::process::Command;

    fn location(root: &Path, file: &str) -> PathBuf {
        fs::read_dir(root)
            .expect("read installed Android SDK")
            .filter_map(Result::ok)
            .map(|entry| entry.path().join(file))
            .filter(|path| path.is_file())
            .max_by_key(|path| {
                path.parent()
                    .and_then(Path::file_name)
                    .and_then(|name| name.to_str())
                    .unwrap_or_default()
                    .trim_start_matches("android-")
                    .split('.')
                    .filter_map(|part| part.parse::<u32>().ok())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_else(|| panic!("install {file} under {}", root.display()))
    }

    fn run(command: &mut Command) {
        assert!(
            command
                .status()
                .expect("launch Android build tool")
                .success(),
            "Android build tool failed: {command:?}"
        );
    }

    println!("cargo:rerun-if-changed=android/ArchivePicker.java");
    for variable in ["ANDROID_HOME", "ANDROID_SDK_ROOT", "JAVA_HOME"] {
        println!("cargo:rerun-if-env-changed={variable}");
    }
    let sdk = PathBuf::from(
        env::var_os("ANDROID_HOME")
            .or_else(|| env::var_os("ANDROID_SDK_ROOT"))
            .expect("ANDROID_HOME"),
    );
    let javac = env::var_os("JAVA_HOME")
        .map(|path| PathBuf::from(path).join("bin").join("javac"))
        .unwrap_or_else(|| PathBuf::from("javac"));
    let platform = location(&sdk.join("platforms"), "android.jar");
    let d8 = location(&sdk.join("build-tools"), "d8");
    let classes = out.join("archive-picker-classes");
    let dex = out.join("archive-picker");
    fs::create_dir_all(&classes).expect("create picker classes folder");
    fs::create_dir_all(&dex).expect("create picker dex folder");
    run(Command::new(javac)
        .args([
            "-source",
            "8",
            "-target",
            "8",
            "-Xlint:-options",
            "-classpath",
        ])
        .arg(&platform)
        .arg("-d")
        .arg(&classes)
        .arg("android/ArchivePicker.java"));
    run(Command::new(d8)
        .args(["--min-api", "28", "--lib"])
        .arg(platform)
        .arg("--output")
        .arg(&dex)
        .arg(classes.join("org/arxhub/slintdemo/ArchivePicker.class")));
    fs::copy(dex.join("classes.dex"), out.join("archive-picker.dex")).expect("copy picker dex");
}
