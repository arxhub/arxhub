//! Highlight ranges always address the original source in UTF-8 bytes.
mod catalog;
use arx_codemirror_languages::NativeLanguage;
use arx_lezer::{
    SyntaxTree, TreeFragment, json,
    markdown::{MarkdownNode, MarkdownNodeKind::*, parse},
};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Property,
    String,
    Number,
    Keyword,
    Punctuation,
    Mark,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub range: Range<usize>,
    pub role: Role,
}

pub fn language_label(name: &str) -> &str {
    use arx_codemirror_languages::{LANGUAGES, LanguageDescription};
    LanguageDescription::match_name(LANGUAGES, name, false).map_or(name, |desc| desc.name)
}

pub fn is_json(language: &str) -> bool {
    language.eq_ignore_ascii_case("json") || language.eq_ignore_ascii_case("application/json")
}

/// Reuse the unchanged prefix and suffix when editing a standalone JSON file.
#[derive(Default)]
pub struct JsonSession {
    tree: Option<SyntaxTree>,
    tokens: Vec<Token>,
    // The last full tree remains available for checkpoint reuse after a local token edit.
    edited_source: Option<String>,
    valid: bool,
}

fn unchanged_ends(old: &str, new: &str) -> (usize, usize) {
    let prefix = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let prefix = new.floor_char_boundary(prefix);
    let suffix = old[prefix..]
        .bytes()
        .rev()
        .zip(new[prefix..].bytes().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (
        prefix,
        new.len() - new.ceil_char_boundary(new.len() - suffix),
    )
}

// In a valid JSON document a whitespace gap or one complete scalar can change
// independently of its enclosing array/object. Let Lezer validate edited scalars.
fn update_json_leaf(
    tokens: &mut [Token],
    old: &str,
    new: &str,
    start: usize,
    suffix: usize,
) -> bool {
    let old_end = old.len() - suffix;
    let new_end = new.len() - suffix;
    let shift = |offset: usize| new.len() - (old.len() - offset);
    let mut index = tokens.partition_point(|t| t.range.end <= start);
    let whitespace = |s: &str| s.bytes().all(|b| matches!(b, b' ' | b'\r' | b'\n' | b'\t'));
    let gap = tokens.get(index).is_none_or(|t| old_end <= t.range.start)
        && whitespace(&new[start..new_end]);
    if !gap {
        // An insertion at the end of a number belongs to the preceding token.
        if index > 0
            && start == old_end
            && tokens[index - 1].range.end == start
            && tokens[index - 1].role == Role::Number
        {
            index -= 1;
        }
        let Some(token) = tokens.get_mut(index) else {
            return false;
        };
        if token.range.start > start
            || token.range.end < old_end
            || !matches!(
                token.role,
                Role::Property | Role::String | Role::Keyword | Role::Number
            )
        {
            return false;
        }
        let end = shift(token.range.end);
        let value = &new[token.range.start..end];
        let Ok(tree) = json::PARSER.parse(value) else {
            return false;
        };
        let Some(node) = tree.root().children().next() else {
            return false;
        };
        if node.range() != (0..value.len()) {
            return false;
        }
        let role = match node.name() {
            "String" if token.role == Role::Property => Role::Property,
            _ if token.role == Role::Property => return false,
            "String" => Role::String,
            "Number" => Role::Number,
            "True" | "False" | "Null" => Role::Keyword,
            _ => return false,
        };
        token.range.end = end;
        token.role = role;
        index += 1;
    }
    for t in &mut tokens[index..] {
        t.range = shift(t.range.start)..shift(t.range.end);
    }
    true
}

impl JsonSession {
    pub fn update(&mut self, source: &str) -> &[Token] {
        let checkpoint = self.tree.as_ref().and_then(SyntaxTree::checkpoint_source);
        if let Some(old) = self.edited_source.as_deref().or(checkpoint) {
            if old == source {
                return &self.tokens;
            }
            let (start, suffix) = unchanged_ends(old, source);
            if self.valid && update_json_leaf(&mut self.tokens, old, source, start, suffix) {
                source.clone_into(self.edited_source.get_or_insert_with(String::new));
                return &self.tokens;
            }
        }
        self.edited_source = None;
        let mut fragments = Vec::new();
        if let (Some(tree), Some(old)) = (&self.tree, checkpoint) {
            let (prefix, suffix) = unchanged_ends(old, source);
            fragments.push(TreeFragment {
                tree,
                old_range: 0..prefix,
                new_range: 0..prefix,
            });
            fragments.push(TreeFragment {
                tree,
                old_range: old.len() - suffix..old.len(),
                new_range: source.len() - suffix..source.len(),
            });
        }
        self.tree = json::PARSER
            .parse_incremental_json_recovering(source, &fragments)
            .ok();
        self.tokens.clear();
        self.valid = self
            .tree
            .as_ref()
            .is_some_and(|tree| collect_json(tree, 0, &mut self.tokens));
        &self.tokens
    }
}

pub fn highlight(language: &str, source: &str) -> Vec<Token> {
    highlight_with(catalog::named(language), source)
}

pub fn highlight_file(path: &str, source: &str) -> Vec<Token> {
    highlight_with(catalog::for_file(path), source)
}

fn highlight_with(language: Option<NativeLanguage>, source: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    if let Some(language) = language {
        append_tokens(language, source, 0, 0, &mut tokens);
    }
    tokens
}

fn append_tokens(
    language: NativeLanguage,
    source: &str,
    offset: usize,
    depth: usize,
    tokens: &mut Vec<Token>,
) {
    match language {
        NativeLanguage::Json => json_tokens(source, offset, tokens),
        NativeLanguage::Markdown => {
            // Unclosed fences labelled Markdown may contain another apparent opener on every line.
            if depth < 8 {
                markdown_node(source, &parse(source), offset, depth, tokens);
            }
        }
        language => catalog::tokens(language, source, offset, tokens),
    }
}

fn json_tokens(source: &str, offset: usize, tokens: &mut Vec<Token>) {
    let Ok(tree) = json::PARSER.parse_incremental_json_recovering(source, &[]) else {
        return;
    };
    collect_json(&tree, offset, tokens);
}

fn collect_json(tree: &SyntaxTree, offset: usize, tokens: &mut Vec<Token>) -> bool {
    let mut valid = true;
    let mut pending = vec![tree.root()];
    while let Some(node) = pending.pop() {
        let role = match node.name() {
            "PropertyName" => Role::Property,
            "String" => Role::String,
            "Number" => Role::Number,
            "True" | "False" | "Null" => Role::Keyword,
            "⚠" => {
                valid = false;
                Role::Error
            }
            "[" | "]" | "{" | "}" | "," | ":" => Role::Punctuation,
            _ => {
                pending.extend(node.children().rev());
                continue;
            }
        };
        let r = node.range();
        if !r.is_empty() {
            tokens.push(Token {
                range: offset + r.start..offset + r.end,
                role,
            });
        }
    }
    valid
}

pub(crate) fn markdown_tokens(source: &str, node: &MarkdownNode, tokens: &mut Vec<Token>) {
    markdown_node(source, node, 0, 0, tokens);
}

fn markdown_node(
    source: &str,
    node: &MarkdownNode,
    offset: usize,
    depth: usize,
    tokens: &mut Vec<Token>,
) {
    if node.kind() == FencedCode {
        let language = node
            .children()
            .find(|c| c.kind() == CodeInfo)
            .and_then(|c| catalog::named(&source[c.range()]));
        for child in node.children() {
            if child.kind() == CodeText
                && let Some(language) = language
            {
                let range = child.range();
                let start = offset + range.start;
                append_tokens(language, &source[range], start, depth + 1, tokens);
            } else {
                markdown_node(source, child, offset, depth, tokens);
            }
        }
        return;
    }
    let role = match node.kind() {
        HeaderMark | EmphasisMark | CodeMark | LinkMark | QuoteMark | ListMark | TaskMarker
        | StrikethroughMark => Some(Role::Mark),
        URL | LinkLabel => Some(Role::String),
        CodeInfo => Some(Role::Keyword),
        _ => None,
    };
    if let Some(role) = role {
        tokens.push(Token {
            range: offset + node.range().start..offset + node.range().end,
            role,
        });
    } else {
        for c in node.children() {
            markdown_node(source, c, offset, depth, tokens);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_json_edits_match_lezer_at_every_character_boundary() {
        for original in [
            r#"{"ёж":["🙂", -1.2e3, true, null], "b":false}"#,
            "[1,2",
            "{:}",
            " 42 ",
        ] {
            let positions = original
                .char_indices()
                .map(|(i, _)| i)
                .chain([original.len()])
                .collect::<Vec<_>>();
            let mut session = JsonSession::default();
            for (i, &start) in positions.iter().enumerate() {
                for &end in &positions[i..] {
                    for insert in ["", " ", "\t\r\n", "7", "true", r#""a""#, "🙂", ","] {
                        assert_eq!(session.update(original), highlight("json", original));
                        let mut source = original.to_owned();
                        source.replace_range(start..end, insert);
                        assert_eq!(
                            session.update(&source),
                            highlight("json", &source),
                            "{source:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn cached_edits_agree_with_fresh_recovery() {
        let mut session = JsonSession::default();
        let data = (0..1800)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let mut source = format!("[{data},\"ёж🙂\"]");
        assert_eq!(session.update(&source), highlight("json", &source));
        for (old, new) in [
            ("1740", "-22"),
            ("ёж🙂", "終"),
            ("1600,", "1600,,"),
            (",,", ","),
            ("[", "[ "),
            ("終", "🙂"),
            ("]", ""),
            ("🙂\"", "🙂\"]"),
        ] {
            source = source.replacen(old, new, 1);
            assert_eq!(session.update(&source), highlight("json", &source));
        }
    }

    #[test]
    fn embedded_json_uses_the_standalone_grammar_and_original_byte_positions() {
        let json = r#"{"ключ": [true, null, 2, "🙂"]}"#;
        let expected = highlight("JSON", json);
        assert!(
            expected
                .iter()
                .any(|t| t.role == Role::Property && &json[t.range.clone()] == "\"ключ\"")
        );
        assert!(
            expected
                .iter()
                .any(|t| t.role == Role::Number && &json[t.range.clone()] == "2")
        );
        let prefix = "до🙂\r\n\r\n~~~~JSON title\r\n";
        for suffix in ["\r\n~~~~\r\n", "\r\n", "\r\n~~~\r\n~~~~"] {
            let text = format!("{prefix}{json}{suffix}");
            let embedded: Vec<_> = highlight("md", &text)
                .into_iter()
                .filter(|t| {
                    t.range.start >= prefix.len() && t.range.end <= prefix.len() + json.len()
                })
                .map(|t| Token {
                    range: t.range.start - prefix.len()..t.range.end - prefix.len(),
                    role: t.role,
                })
                .collect();
            assert_eq!(embedded, expected);
        }
        assert!(highlight("unknown", json).is_empty());
    }
}
