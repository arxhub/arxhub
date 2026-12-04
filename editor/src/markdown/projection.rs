use super::{Error, Transaction, check_range, newline_for, normalize_newlines};
use crate::syntax::Token;
use arx_lezer::markdown::{MarkdownNode, MarkdownNodeKind::*, parse as tree};
use std::collections::HashMap;
use std::ops::Range;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Reveal {
    #[default]
    None,
    /// Reveal syntax for constructs touched by a source caret or selection.
    Source(Range<usize>),
    /// Show the exact source, including its original line endings.
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanKind {
    Text,
    Raw,
    Syntax,
    Escaped,
    Code,
    Break,
    Marker,
    Task(bool),
    /// An unsupported or structurally ambiguous construct. Reveal for source edits.
    Opaque,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub source: Range<usize>,
    pub visible: Range<usize>,
    pub kind: SpanKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecorationKind {
    Heading(u8),
    Bold,
    Italic,
    Strike,
    Link(String),
    Code,
    CodeBlock { info: String },
    ListItem { index: Option<u64>, depth: usize },
    Task(bool),
    Quote,
    Rule,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoration {
    pub source: Range<usize>,
    pub kind: DecorationKind,
}

#[derive(Debug)]
pub struct Preview<'a> {
    source: &'a str,
    reveal: Option<Range<usize>>,
    text: String,
    spans: Vec<Span>,
    tokens: Vec<Token>,
    decorations: Vec<Decoration>,
}

impl<'a> Preview<'a> {
    pub fn new(source: &'a str, reveal: Reveal) -> Result<Self, Error> {
        let selection = match &reveal {
            Reveal::Source(selection) => {
                check_range(source, selection)?;
                Some(selection)
            }
            _ => None,
        };
        let mut preview = Self {
            source,
            reveal: selection.cloned(),
            text: String::new(),
            spans: Vec::new(),
            tokens: Vec::new(),
            decorations: Vec::new(),
        };
        if reveal == Reveal::All {
            preview.push(0..source.len(), source, SpanKind::Raw);
            return Ok(preview);
        }

        let projected = parse(source);
        let mut patches = projected.patches;
        preview.tokens = projected.tokens;
        preview.decorations = projected.decorations;
        let mut revealed = Vec::new();
        if let Some(selection) = selection {
            // Including the actual selection supplies a literal target in ordinary text as well.
            revealed.push(selection.clone());
            revealed.extend(
                patches
                    .iter()
                    .filter(|patch| touches(&patch.owner, selection))
                    .map(|patch| patch.owner.clone()),
            );
        }
        revealed.sort_by_key(|r| r.start);
        let mut merged = Vec::<Range<usize>>::new();
        for r in revealed.into_iter().filter(|r| !r.is_empty()) {
            match merged.last_mut() {
                Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
                _ => merged.push(r),
            }
        }
        patches.retain(|patch| {
            let first = merged.partition_point(|range| range.end <= patch.range.start);
            merged
                .get(first)
                .is_none_or(|range| !overlaps(range, &patch.range))
        });
        patches.extend(merged.into_iter().map(|range| Patch {
            rendered: source[range.clone()].to_owned(),
            kind: SpanKind::Raw,
            owner: range.clone(),
            range,
        }));
        patches.sort_by_key(|patch| patch.range.start);

        let mut at = 0;
        for patch in patches {
            if patch.range.start < at {
                // Unexpected parser overlap never discards source bytes.
                return Ok(Self::opaque(source));
            }
            preview.plain(at..patch.range.start);
            at = patch.range.end;
            preview.push(patch.range, &patch.rendered, patch.kind);
        }
        preview.plain(at..source.len());
        Ok(preview)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn tokens(&self) -> &[Token] {
        &self.tokens
    }

    pub fn spans(&self) -> &[Span] {
        &self.spans
    }

    /// Styling metadata in source coordinates. Raw spans display original syntax.
    pub fn decorations(&self) -> &[Decoration] {
        &self.decorations
    }

    /// Map visible UTF-8 bytes to source UTF-8 bytes, excluding hidden delimiters at each end.
    pub fn source_selection(&self, visible: Range<usize>) -> Result<Range<usize>, Error> {
        check_range(&self.text, &visible)?;
        let start = self.source_at(visible.start, true)?;
        let end = if visible.is_empty() {
            start
        } else {
            self.source_at(visible.end, false)?
        };
        let selection = start..end;
        check_range(self.source, &selection)?;
        Ok(selection)
    }

    /// Map a source caret to its visible position after changing the reveal state.
    pub fn visible_position(&self, source: usize) -> Result<usize, Error> {
        check_range(self.source, &(source..source))?;
        let visible = self
            .spans
            .iter()
            .find(|span| span.source.start <= source && source <= span.source.end)
            .map_or(0, |span| {
                if span.source.len() == span.visible.len() {
                    span.visible.start + source - span.source.start
                } else if source == span.source.end {
                    span.visible.end
                } else {
                    span.visible.start
                }
            });
        Ok(super::boundary_before(&self.text, visible))
    }

    /// Replace visible text. Opaque constructs and ranges crossing hidden syntax require source reveal.
    pub fn replace(&self, visible: Range<usize>, text: &str) -> Result<Transaction, Error> {
        let source = self.source_selection(visible)?;
        let mut raw = source.is_empty() && self.reveal.as_ref() == Some(&source);
        let mut code = false;
        let mut plain = false;
        for span in self.spans.iter().filter(|span| {
            overlaps(&span.source, &source)
                || (source.is_empty()
                    && span.source.start < source.start
                    && source.start < span.source.end)
        }) {
            match span.kind {
                SpanKind::Syntax => return Err(Error::HiddenSyntax),
                SpanKind::Marker | SpanKind::Task(_) | SpanKind::Opaque => {
                    return Err(Error::Opaque);
                }
                SpanKind::Raw => raw = true,
                SpanKind::Code => code = true,
                _ => plain = true,
            }
        }
        if source.is_empty() {
            // An empty selection inherits the span used by source_selection at the boundary.
            if let Some(span) = self.span_at(source.start, &source) {
                raw |= span.kind == SpanKind::Raw;
                code |= span.kind == SpanKind::Code;
            }
        }
        if !source.is_empty() && ((raw && (code || plain)) || (code && plain)) {
            return Err(Error::HiddenSyntax);
        }
        if code && text.contains(['`', '\r', '\n']) {
            return Err(Error::HiddenSyntax);
        }
        let text = if raw || code {
            text.to_owned()
        } else {
            let text = normalize_newlines(text, newline_for(self.source, &source));
            escape_text(&text)
        };
        let at = source.start + text.len();
        Transaction::new(self.source, [(source, text)], at..at)
    }

    fn span_at(&self, offset: usize, source: &Range<usize>) -> Option<&Span> {
        self.spans
            .iter()
            .find(|s| s.source.contains(&offset) && !s.visible.is_empty())
            .or_else(|| {
                self.spans.iter().rev().find(|s| {
                    s.source.end == source.end && (!s.visible.is_empty() || s.kind == SpanKind::Raw)
                })
            })
    }

    fn source_at(&self, visible: usize, leading: bool) -> Result<usize, Error> {
        let span = if leading {
            self.spans.iter().find(|s| s.visible.contains(&visible))
        } else {
            self.spans
                .iter()
                .rev()
                .find(|s| s.visible.start < visible && visible <= s.visible.end)
        };
        if let Some(span) = span {
            if visible == span.visible.start {
                return Ok(span.source.start);
            }
            if visible == span.visible.end {
                return Ok(span.source.end);
            }
            if span.source.len() == span.visible.len() {
                return Ok(span.source.start + visible - span.visible.start);
            }
            return Err(Error::Opaque);
        }
        if leading {
            let prior = self.spans.iter().rev().find(|s| !s.visible.is_empty());
            return Ok(prior.map_or(0, |s| s.source.end));
        }
        Ok(self
            .spans
            .iter()
            .find(|s| !s.visible.is_empty())
            .map_or(0, |s| s.source.start))
    }

    fn opaque(source: &'a str) -> Self {
        Self {
            source,
            reveal: None,
            text: source.to_owned(),
            spans: vec![Span {
                source: 0..source.len(),
                visible: 0..source.len(),
                kind: SpanKind::Opaque,
            }],
            tokens: Vec::new(),
            decorations: Vec::new(),
        }
    }

    fn push(&mut self, source: Range<usize>, rendered: &str, kind: SpanKind) {
        let start = self.text.len();
        self.text.push_str(rendered);
        self.spans.push(Span {
            source,
            visible: start..self.text.len(),
            kind,
        });
    }

    fn plain(&mut self, source: Range<usize>) {
        let mut start = source.start;
        for (index, _) in self.source[source.clone()].match_indices('\r') {
            let index = source.start + index;
            if start < index {
                self.push(start..index, &self.source[start..index], SpanKind::Text);
            }
            let end = index
                + if index + 1 < source.end && self.source.as_bytes()[index + 1] == b'\n' {
                    2
                } else {
                    1
                };
            self.push(index..end, "\n", SpanKind::Break);
            start = end;
        }
        if start < source.end {
            self.push(
                start..source.end,
                &self.source[start..source.end],
                SpanKind::Text,
            );
        }
    }
}

fn touches(a: &Range<usize>, b: &Range<usize>) -> bool {
    if b.is_empty() {
        a.start <= b.start && b.start <= a.end
    } else {
        overlaps(a, b)
    }
}

pub(super) fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

fn escape_text(text: &str) -> String {
    let mut escaped = String::new();
    for ch in text.chars() {
        // The usual Markdown punctuation, including extensions enabled below.
        if "\\`*_{}[]<>#+-.!|~&$:)".contains(ch) {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

#[derive(Debug)]
struct Patch {
    range: Range<usize>,
    owner: Range<usize>,
    kind: SpanKind,
    rendered: String,
}

fn normalized_label(label: &str) -> String {
    label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn parse(source: &str) -> Projection<'_> {
    let root = tree(source);
    let mut defs = HashMap::new();
    for def in root.children().filter(|n| n.kind() == LinkReference) {
        if let (Some(label), Some(url)) = (
            def.children().find(|c| c.kind() == LinkLabel),
            def.children().find(|c| c.kind() == URL),
        ) {
            defs.entry(normalized_label(
                source[label.range()].trim_matches(['[', ']']),
            ))
            .or_insert(&source[url.range()]);
        }
    }
    let mut tokens = Vec::new();
    crate::syntax::markdown_tokens(source, &root, &mut tokens);
    let mut out = Projection {
        tokens,
        source,
        defs,
        lists: Vec::new(),
        patches: Vec::new(),
        decorations: Vec::new(),
    };
    out.visit(&root);
    out
}

struct Projection<'a> {
    source: &'a str,
    defs: HashMap<String, &'a str>,
    lists: Vec<Option<u64>>,
    patches: Vec<Patch>,
    tokens: Vec<Token>,
    decorations: Vec<Decoration>,
}

impl Projection<'_> {
    fn visit(&mut self, node: &MarkdownNode) {
        let source = self.source;
        let r = node.range();
        let kind = node.kind();
        let raw = &source[r.clone()];
        let mut decorate = |kind| {
            self.decorations.push(Decoration {
                source: r.clone(),
                kind,
            })
        };
        let mut add = |range: Range<usize>, owner: Range<usize>, kind, rendered: &str| {
            if !range.is_empty() {
                self.patches.push(Patch {
                    range,
                    owner,
                    kind,
                    rendered: rendered.to_owned(),
                });
            }
        };
        match kind {
            FencedCode
            | CodeBlock
            | HTMLBlock
            | Blockquote
            | Image
            | Table
            | LinkReference
            | Metadata
            | Math
            | Footnote
            | HTMLTag
            | Comment
            | ProcessingInstruction
            | HorizontalRule => {
                match kind {
                    FencedCode | CodeBlock => decorate(DecorationKind::CodeBlock {
                        info: node
                            .children()
                            .find(|c| c.kind() == CodeInfo)
                            .map_or("", |c| &source[c.range()])
                            .into(),
                    }),
                    Blockquote => decorate(DecorationKind::Quote),
                    HorizontalRule => decorate(DecorationKind::Rule),
                    _ => {}
                }
                if kind == FencedCode {
                    let first = self.tokens.partition_point(|t| t.range.end <= r.start);
                    let mut at = r.start;
                    for token in self.tokens[first..]
                        .iter()
                        .take_while(|t| t.range.start < r.end)
                    {
                        add(
                            at..token.range.start,
                            r.clone(),
                            SpanKind::Opaque,
                            &source[at..token.range.start],
                        );
                        add(
                            token.range.clone(),
                            r.clone(),
                            SpanKind::Opaque,
                            &source[token.range.clone()],
                        );
                        at = token.range.end;
                    }
                    add(at..r.end, r.clone(), SpanKind::Opaque, &source[at..r.end]);
                    return;
                }
                add(r.clone(), r, SpanKind::Opaque, raw);
                return;
            }
            Escape => add(r.clone(), r, SpanKind::Escaped, &raw[1..]),
            Entity => {
                let decoded = html_escape::decode_html_entities(raw);
                if decoded != raw {
                    add(r.clone(), r, SpanKind::Escaped, &decoded);
                }
            }
            HardBreak => add(r.clone(), r, SpanKind::Break, "\n"),
            TaskMarker => {
                let checked = raw.as_bytes()[1] != b' ';
                decorate(DecorationKind::Task(checked));
                add(
                    r.clone(),
                    r,
                    SpanKind::Task(checked),
                    if checked { "☑" } else { "☐" },
                );
            }
            InlineCode => {
                let marks = raw.bytes().take_while(|&b| b == b'`').count();
                let text = raw[marks..raw.len() - marks]
                    .replace("\r\n", " ")
                    .replace(['\n', '\r'], " ");
                let text = if text.starts_with(' ')
                    && text.ends_with(' ')
                    && !text.trim_matches(' ').is_empty()
                {
                    &text[1..text.len() - 1]
                } else {
                    &text
                };
                decorate(DecorationKind::Code);
                inline_code(source, r, text, add);
                return;
            }
            WikiLink => {
                let dest = node.children().next().unwrap().range();
                let at = if dest.end + 2 == r.end {
                    dest.start
                } else {
                    dest.end + 1
                };
                decorate(DecorationKind::Link(source[dest].to_owned()));
                add(r.start..at, r.clone(), SpanKind::Syntax, "");
                add(r.end - 2..r.end, r, SpanKind::Syntax, "");
                return;
            }
            Link | Autolink => {
                let mut marks = node.children().filter(|c| c.kind() == LinkMark);
                if let (Some(first), Some(close)) = (marks.next(), marks.next()) {
                    let body = first.range().end..close.range().start;
                    let dest = node
                        .children()
                        .find(|c| c.kind() == URL)
                        .map(|c| &source[c.range()])
                        .or_else(|| {
                            if raw[close.range().end - r.start..].starts_with("()") {
                                Some("")
                            } else {
                                None
                            }
                        })
                        .or_else(|| {
                            let label = node
                                .children()
                                .find(|c| c.kind() == LinkLabel)
                                .map(|c| source[c.range()].trim_matches(['[', ']']))
                                .filter(|l| !l.is_empty())
                                .unwrap_or(&source[body.clone()]);
                            self.defs.get(&normalized_label(label)).copied()
                        });
                    if let Some(dest) = dest {
                        decorate(DecorationKind::Link(
                            dest.trim_matches(['<', '>']).to_owned(),
                        ));
                        add(r.start..body.start, r.clone(), SpanKind::Syntax, "");
                        add(body.end..r.end, r.clone(), SpanKind::Syntax, "");
                    }
                    for c in node.children().filter(|c| {
                        c.range().start >= body.start
                            && c.range().end <= body.end
                            && c.kind() != URL
                    }) {
                        self.visit(c);
                    }
                }
                return;
            }
            BulletList | OrderedList => {
                let index = if kind == OrderedList {
                    raw.split(|c: char| !c.is_ascii_digit())
                        .next()
                        .and_then(|n| n.parse().ok())
                } else {
                    None
                };
                self.lists.push(index);
                for child in node.children() {
                    self.visit(child);
                }
                self.lists.pop();
                return;
            }
            ListItem => {
                let mark = node.children().next().unwrap().range();
                let index = self.lists.last().copied().flatten();
                let bullet = index.map_or_else(|| "• ".into(), |n| format!("{n}. "));
                decorate(DecorationKind::ListItem {
                    index,
                    depth: self.lists.len(),
                });
                if let Some(Some(n)) = self.lists.last_mut() {
                    *n = n.saturating_add(1);
                }
                add(
                    mark,
                    r.start..r.start + super::line_end(raw),
                    SpanKind::Marker,
                    &bullet,
                );
            }
            StrongEmphasis | Emphasis | Strikethrough => {
                decorate(match kind {
                    StrongEmphasis => DecorationKind::Bold,
                    Emphasis => DecorationKind::Italic,
                    _ => DecorationKind::Strike,
                });
            }
            _ if kind.heading_level().is_some() => {
                decorate(DecorationKind::Heading(kind.heading_level().unwrap()))
            }
            _ => {}
        }
        for child in node.children() {
            if matches!(child.kind(), HeaderMark | StrikethroughMark | EmphasisMark) {
                self.patches.push(Patch {
                    range: child.range(),
                    owner: node.range(),
                    kind: SpanKind::Syntax,
                    rendered: String::new(),
                });
            } else {
                self.visit(child);
            }
        }
    }
}

fn inline_code(
    source: &str,
    range: Range<usize>,
    text: &str,
    mut add: impl FnMut(Range<usize>, Range<usize>, SpanKind, &str),
) {
    let raw = &source[range.clone()];
    let delimiter = raw.bytes().take_while(|&b| b == b'`').count();
    let inside = &raw[delimiter..raw.len() - delimiter];
    let Some(offset) = inside.find(text).filter(|_| !text.is_empty()) else {
        add(range.clone(), range, SpanKind::Opaque, text);
        return;
    };
    let start = range.start + delimiter + offset;
    let end = start + text.len();
    add(range.start..start, range.clone(), SpanKind::Syntax, "");
    add(start..end, range.clone(), SpanKind::Code, text);
    add(end..range.end, range, SpanKind::Syntax, "");
}

/// Byte range of an existing first-line Markdown list marker, including its spacing.
pub(super) fn list_prefix(line: &str) -> Option<Range<usize>> {
    let i = line
        .bytes()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    let marker = &line.as_bytes()[i..];
    let digits = marker.iter().take_while(|b| b.is_ascii_digit()).count();
    let len = match marker.get(digits).copied() {
        Some(b'+' | b'-' | b'*') if digits == 0 => 1,
        Some(b'.' | b')') if (1..=9).contains(&digits) => digits + 1,
        _ => return None,
    };
    let whitespace = marker[len..]
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    if whitespace == 0 && len < marker.len() {
        return None;
    }
    Some(i..i + len + whitespace)
}
