// The app and its Rust message accessors consume the same module-owned PO entries.
use std::{collections::BTreeMap, path::Path};

pub fn load(root: &Path) -> rspolib::POFile {
    let mut catalogs = include_str!("modules.txt").lines().map(|module| {
        let path = root.join(module).join("i18n/ru.po");
        println!("cargo:rerun-if-changed={}", path.display());
        rspolib::pofile(path.as_path()).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    });
    let mut catalog = catalogs.next().unwrap();
    let mut entries = BTreeMap::new();
    for entry in catalog
        .entries
        .drain(..)
        .chain(catalogs.flat_map(|po| po.entries))
    {
        let placeholders = |s: &str| {
            let mut vars: Vec<_> = s
                .split('{')
                .skip(1)
                .filter_map(|s| s.split_once('}').map(|(name, _)| name.to_owned()))
                .collect();
            vars.sort();
            vars
        };
        let check = |text: &str| {
            assert!(
                !text.is_empty() && !entry.flags.iter().any(|f| f == "fuzzy"),
                "Missing translation for {}",
                entry.msgid
            );
            assert_eq!(
                placeholders(&entry.msgid),
                placeholders(text),
                "Arguments differ for {}",
                entry.msgid
            );
        };
        if let Some(plural) = &entry.msgid_plural {
            check(plural);
            assert_eq!(
                entry.msgstr_plural.len(),
                3,
                "Missing Russian plural forms for {}",
                entry.msgid
            );
            for form in &entry.msgstr_plural {
                check(form);
            }
        } else {
            check(entry.msgstr.as_deref().unwrap_or(""));
        }
        if let Some(other) = entries.insert(entry.msgid.clone(), entry.clone()) {
            assert_eq!(
                (&other.msgstr, &other.msgid_plural, &other.msgstr_plural),
                (&entry.msgstr, &entry.msgid_plural, &entry.msgstr_plural),
                "Conflicting translations for {}",
                entry.msgid
            );
        }
    }
    catalog.entries = entries.into_values().collect();
    catalog
}
