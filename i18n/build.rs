mod catalogs;
use std::{
    env,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

fn main() {
    let catalog = catalogs::load(Path::new(".."));
    let mut plurals = String::new();
    let mut ids = String::new();
    let mut formats = String::new();
    let mut lookup = String::new();
    for entry in catalog.entries {
        let en = entry.msgid;
        if let Some(many) = entry.msgid_plural {
            let forms = entry.msgstr_plural;
            assert!(
                en.contains("{count}"),
                "Plural messages must contain {{count}}"
            );
            writeln!(plurals,
                "({en:?}, $n:expr) => {{ $crate::current().format_plural($n, [{en:?}, {many:?}], {forms:?}) }};"
            ).unwrap();
            continue;
        }
        let ru = entry.msgstr.unwrap();
        writeln!(ids, "({en:?}) => {{ {en:?} }};").unwrap();
        writeln!(lookup, "{en:?} => {ru:?},").unwrap();
        if en.contains('{') {
            let mut names = Vec::new();
            for field in en.split('{').skip(1) {
                let name = field.split([':', '}']).next().unwrap();
                if !name.is_empty()
                    && !name.bytes().all(|c| c.is_ascii_digit())
                    && !names.contains(&name)
                {
                    names.push(name);
                }
            }
            let mut captures = String::new();
            let mut args = String::new();
            for (i, name) in names.iter().enumerate() {
                captures.push_str(if i == 0 { "; " } else { ", " });
                write!(captures, "${name}:expr").unwrap();
                write!(args, ", {name} = ${name}").unwrap();
            }
            writeln!(formats,"({en:?}{captures} $(, $arg:expr)* $(,)?) => {{ match $crate::current() {{ $crate::Language::En => format!({en:?} $(, $arg)* {args}), $crate::Language::Ru => format!({ru:?} $(, $arg)* {args}) }} }};").unwrap();
        }
    }
    let generated = format!(
        "#[macro_export]\nmacro_rules! tr_n {{ {plurals} }}\n#[macro_export]\nmacro_rules! msgid {{ {ids} }}\n#[macro_export]\nmacro_rules! tr {{ {formats} ($id:tt) => {{ $crate::translate($crate::msgid!($id)) }}; }}\npub(crate) fn russian(id:&str)->&str {{ match id {{ {lookup} other=>other }} }}"
    );
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("messages.rs"),
        generated,
    )
    .unwrap();
}
