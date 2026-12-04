use super::{Role, Token};
use arx_codemirror_languages::{
    LANGUAGES, LanguageDescription, NativeLanguage, TagModifier, Text, parent_tag,
};

pub(super) fn named(name: &str) -> Option<NativeLanguage> {
    let info = name.trim();
    let name = info.split_ascii_whitespace().next()?;
    if name.len() < info.len()
        && let Some(language) = LanguageDescription::match_name(LANGUAGES, info, false)
            .and_then(LanguageDescription::built_in)
    {
        return Some(language);
    }
    if super::is_json(name) {
        return Some(NativeLanguage::Json);
    }
    let name = match name {
        "text/javascript" | "application/javascript" => "javascript",
        "text/typescript" => "typescript",
        "text/html" => "html",
        "text/css" => "css",
        other => other,
    };
    LanguageDescription::match_name(LANGUAGES, name, false)
        .or_else(|| {
            LANGUAGES.iter().find(|desc| {
                desc.extensions
                    .iter()
                    .any(|ext| ext.eq_ignore_ascii_case(name))
            })
        })?
        .built_in()
}

pub(super) fn for_file(path: &str) -> Option<NativeLanguage> {
    let filename = path.rsplit('/').next()?;
    if matches!(filename, ".bashrc" | ".zshrc") {
        return named("sh");
    }
    LanguageDescription::match_filename(LANGUAGES, filename)
        .and_then(LanguageDescription::built_in)
        .or_else(|| named(filename.rsplit_once('.')?.1))
}

fn role(mut tag: &str) -> Option<Role> {
    loop {
        match tag {
            "invalid" | "deleted" => return Some(Role::Error),
            "keyword" | "bool" | "meta" | "heading" | "processingInstruction" => {
                return Some(Role::Keyword);
            }
            "typeName" | "propertyName" | "macroName" | "namespace" | "className" => {
                return Some(Role::Property);
            }
            "string" | "regexp" | "escape" | "url" | "inserted" => return Some(Role::String),
            "number" | "color" | "changed" => return Some(Role::Number),
            "comment" => return Some(Role::Mark),
            "punctuation" | "operator" => return Some(Role::Punctuation),
            _ => tag = parent_tag(tag)?,
        }
    }
}

pub(super) fn tokens(language: NativeLanguage, source: &str, offset: usize, out: &mut Vec<Token>) {
    let Ok(doc) = language.parse(Text::new(source)) else {
        return;
    };
    let Some(spans) = doc.highlights(0..source.len()) else {
        return;
    };
    for span in spans {
        if let Some(role) = span.tags.iter().rev().find_map(|tag| {
            if tag.name() == "variableName" && tag.modifiers().contains(&TagModifier::Function) {
                Some(Role::Property)
            } else {
                role(tag.name())
            }
        }) {
            out.push(Token {
                range: offset + span.range.start..offset + span.range.end,
                role,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::syntax::{Role, highlight, highlight_file};

    #[test]
    fn every_stock_language_is_available_by_name_and_returns_source_byte_ranges() {
        let source = "# ёж🙂\r\nvalue = 42\n/* ok */\n";
        for desc in super::LANGUAGES {
            let language = super::named(desc.name).expect(desc.name);
            assert_eq!(Some(language), desc.built_in(), "{}", desc.name);
            let tokens = highlight(desc.name, source);
            assert!(
                tokens.iter().all(|t| source.get(t.range.clone()).is_some()),
                "{}",
                desc.name
            );
            assert!(
                tokens
                    .windows(2)
                    .all(|t| t[0].range.end <= t[1].range.start),
                "{}",
                desc.name
            );
        }
    }

    #[test]
    fn catalog_languages_keep_the_same_byte_ranges_in_files_and_fences() {
        for (file, label, code, marked, role) in [
            (
                "src/main.rs",
                "rust",
                "fn main() { let n = 42; }",
                "42",
                Role::Number,
            ),
            (
                "main.go",
                "go",
                "package main\r\nvar n = 42",
                "42",
                Role::Number,
            ),
            ("a.c", "c", "int main() { return 42; }", "42", Role::Number),
            ("a.hpp", "c++", "auto n = 42;", "42", Role::Number),
            (
                "a.cs",
                "csharp",
                "class A { int n = 42; }",
                "42",
                Role::Number,
            ),
            (
                "A.java",
                "java",
                "class A { int n = 42; }",
                "42",
                Role::Number,
            ),
            ("main.kt", "kotlin", "val n = 42", "42", Role::Number),
            ("main.swift", "swift", "let n = 42", "42", Role::Number),
            (
                "a.MJS",
                "js",
                "const ёж = '🙂'; // new",
                "const",
                Role::Keyword,
            ),
            (
                "a.jsx",
                "jsx",
                "const el = <b>{42}</b>;",
                "42",
                Role::Number,
            ),
            ("a.cts", "ts", "const n: number = 42;", "42", Role::Number),
            (
                "a.tsx",
                "tsx",
                "const el = <b>{42}</b>;",
                "42",
                Role::Number,
            ),
            (
                "m.py",
                "python",
                "def f():\r\n    return '🙂'",
                "return",
                Role::Keyword,
            ),
            ("m.rb", "ruby", "count = 42", "42", Role::Number),
            ("m.php", "php", "<?php echo 42;", "42", Role::Number),
            ("m.lua", "lua", "local n = 42", "42", Role::Number),
            (
                "m.html",
                "html",
                "<b title=\"ёж\">🙂</b>",
                "title",
                Role::Property,
            ),
            ("m.xml", "xml", "<item id=\"42\"/>", "id", Role::Property),
            (
                "m.css",
                "css",
                ".a { color: red; }",
                "color",
                Role::Property,
            ),
            (
                "m.scss",
                "scss",
                ".a { color: red; }",
                "color",
                Role::Property,
            ),
            ("m.sql", "sql", "select 42", "42", Role::Number),
            ("m.yml", "yaml", "key: 42", "key", Role::Property),
            ("m.toml", "toml", "key = 42", "42", Role::Number),
            ("m.sh", "bash", "# ёж🙂\necho ok", "# ёж🙂", Role::Mark),
            ("m.ps1", "powershell", "$n = 42", "42", Role::Number),
            (
                "build/Dockerfile",
                "dockerfile",
                "FROM scratch",
                "FROM",
                Role::Keyword,
            ),
        ] {
            let tokens = highlight_file(file, code);
            assert!(
                tokens
                    .iter()
                    .any(|t| t.role == role && &code[t.range.clone()] == marked),
                "{file}: {tokens:?}"
            );
            assert!(
                tokens
                    .windows(2)
                    .all(|t| t[0].range.end <= t[1].range.start),
                "{file}"
            );
            assert_eq!(tokens, highlight(label, code), "{label}");
            let prefix = format!("До🙂\r\n\r\n~~~{label} example\r\n");
            let body = format!("{code}\r\n");
            let doc = format!("{prefix}{body}~~~");
            let embedded: Vec<_> = highlight("md", &doc)
                .into_iter()
                .filter(|t| {
                    t.range.start >= prefix.len() && t.range.end <= prefix.len() + body.len()
                })
                .map(|mut t| {
                    t.range = t.range.start - prefix.len()..t.range.end - prefix.len();
                    t
                })
                .collect();
            assert_eq!(embedded, highlight(label, &body), "{label}");
        }
        assert!(highlight("not-javascript", "const a = 42;").is_empty());
        assert!(highlight_file("plain.txt", "const a = 42;").is_empty());
    }
}
