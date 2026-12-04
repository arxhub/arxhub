use super::{Error, Transaction, check_range, line_end, newline_for, normalize_newlines};
use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag};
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
            decorations: Vec::new(),
        };
        if reveal == Reveal::All {
            preview.push(0..source.len(), source, SpanKind::Raw);
            return Ok(preview);
        }

        let (mut patches, decorations) = parse(source);
        preview.decorations = decorations;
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

struct Frame<'a> {
    tag: Tag<'a>,
    range: Range<usize>,
    children: Option<Range<usize>>,
    item_index: Option<u64>,
}

pub(super) fn parser(source: &str) -> Parser<'_> {
    Parser::new_ext(
        source,
        Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_TABLES
            | Options::ENABLE_FOOTNOTES
            | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
            | Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS
            | Options::ENABLE_MATH
            | Options::ENABLE_WIKILINKS
            | Options::ENABLE_GFM,
    )
}

fn parse(source: &str) -> (Vec<Patch>, Vec<Decoration>) {
    let parser = parser(source);
    let mut patches = Vec::new();
    let mut decorations = Vec::new();
    for (_, def) in parser.reference_definitions().iter() {
        patches.push(opaque_patch(source, def.span.clone()));
    }

    let mut stack = Vec::<Frame>::new();
    let mut opaque_depth = 0;
    for (event, mut range) in parser.into_offset_iter() {
        if opaque_depth != 0 {
            match event {
                Event::Start(_) => opaque_depth += 1,
                Event::End(_) => opaque_depth -= 1,
                _ => {}
            }
            continue;
        }
        if matches!(&event, Event::Text(_)) {
            let first = source.as_bytes().get(range.start);
            let backslash = range.start.checked_sub(1);
            // pulldown offsets for escaped ASCII punctuation start *after* the backslash.
            if let Some(i) = backslash
                && first.is_some_and(u8::is_ascii_punctuation)
                && source.as_bytes()[i] == b'\\'
                && stack.last().is_some_and(|frame| {
                    frame.range.start <= i && frame.children.as_ref().is_none_or(|c| c.end <= i)
                })
            {
                range.start = i;
            }
        }
        if !matches!(event, Event::End(_))
            && let Some(parent) = stack.last_mut()
        {
            parent.children = Some(
                parent
                    .children
                    .as_ref()
                    .map_or_else(|| range.clone(), |previous| previous.start..range.end),
            );
        }
        let mut add = |range: Range<usize>, owner: Range<usize>, kind, rendered: &str| {
            if !range.is_empty() {
                patches.push(Patch {
                    range,
                    owner,
                    kind,
                    rendered: rendered.to_owned(),
                });
            }
        };
        let mut decorate = |range: Range<usize>, kind| {
            decorations.push(Decoration {
                source: range,
                kind,
            })
        };
        match event {
            Event::Start(tag) => {
                if let Some(kind) = opaque_block(&tag) {
                    if let Some(kind) = kind {
                        decorate(range.clone(), kind);
                    }
                    add(
                        range.clone(),
                        range.clone(),
                        SpanKind::Opaque,
                        &source[range],
                    );
                    opaque_depth = 1;
                    continue;
                }
                let item_index = match tag {
                    Tag::List(index) => index,
                    Tag::Item => stack.last_mut().and_then(|list| {
                        let index = list.item_index?;
                        list.item_index = Some(index.saturating_add(1));
                        Some(index)
                    }),
                    _ => None,
                };
                stack.push(Frame {
                    tag,
                    range,
                    children: None,
                    item_index,
                });
            }
            Event::End(_) => {
                let frame = stack.pop().expect("balanced parser offsets");
                let Frame {
                    tag,
                    range,
                    children,
                    item_index,
                } = frame;
                let raw = &source[range.clone()];
                let child = children.unwrap_or(range.start..range.start);
                let mut hide = |part| add(part, range.clone(), SpanKind::Syntax, "");
                match tag {
                    Tag::Strong | Tag::Emphasis | Tag::Strikethrough => {
                        let (n, kind) = match tag {
                            Tag::Strong => (2, DecorationKind::Bold),
                            Tag::Strikethrough => (
                                if raw.starts_with("~~") { 2 } else { 1 },
                                DecorationKind::Strike,
                            ),
                            _ => (1, DecorationKind::Italic),
                        };
                        hide(range.start..range.start + n);
                        hide(range.end - n..range.end);
                        decorate(range, kind);
                    }
                    Tag::Heading { level, .. } => {
                        let start = if child.is_empty() {
                            range.start + line_end(raw)
                        } else {
                            child.start
                        };
                        let ending = raw.trim_end_matches(['\r', '\n']).len() + range.start;
                        hide(range.start..start);
                        hide(child.end.max(start)..ending);
                        decorate(range, DecorationKind::Heading(level as u8));
                    }
                    Tag::Link {
                        link_type,
                        dest_url,
                        ..
                    } => {
                        let start = match link_type {
                            LinkType::WikiLink { .. } if !child.is_empty() => child.start,
                            _ => range.start + 1,
                        };
                        hide(range.start..start);
                        hide(child.end.max(start)..range.end);
                        decorate(range, DecorationKind::Link(dest_url.into_string()));
                    }
                    Tag::Item => {
                        let line = &raw[..line_end(raw)];
                        if let Some(prefix) = list_prefix(line) {
                            let owner = range.start..range.start + line.len();
                            let bullet =
                                item_index.map_or_else(|| "• ".to_owned(), |n| format!("{n}. "));
                            add(
                                range.start + prefix.start..range.start + prefix.end,
                                owner,
                                SpanKind::Marker,
                                &bullet,
                            );
                        }
                        let depth = stack
                            .iter()
                            .filter(|frame| matches!(frame.tag, Tag::List(_)))
                            .count();
                        decorate(
                            range,
                            DecorationKind::ListItem {
                                index: item_index,
                                depth,
                            },
                        );
                    }
                    _ => {}
                }
            }
            Event::Text(text) if source[range.clone()] != *text => {
                let start = range.start;
                let raw = &source[range.clone()];
                if raw.starts_with('\\') && raw.get(1..) == Some(&text) && range.len() > 2 {
                    // The remainder stays linear and can be edited independently of the escape.
                    add(
                        start..start + 2,
                        start..start + 2,
                        SpanKind::Escaped,
                        &text[..1],
                    );
                } else {
                    add(range.clone(), range, SpanKind::Escaped, &text);
                }
            }
            Event::Code(text) => {
                decorate(range.clone(), DecorationKind::Code);
                inline_code(source, range, &text, add);
            }
            Event::HardBreak | Event::SoftBreak => {
                add(range.clone(), range, SpanKind::Break, "\n");
            }
            Event::TaskListMarker(checked) => {
                decorate(range.clone(), DecorationKind::Task(checked));
                add(
                    range.clone(),
                    range,
                    SpanKind::Task(checked),
                    if checked { "☑" } else { "☐" },
                );
            }
            Event::Rule => {
                decorate(range.clone(), DecorationKind::Rule);
                add(
                    range.clone(),
                    range.clone(),
                    SpanKind::Opaque,
                    &source[range],
                );
            }
            Event::Html(_)
            | Event::InlineHtml(_)
            | Event::FootnoteReference(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_) => {
                add(
                    range.clone(),
                    range.clone(),
                    SpanKind::Opaque,
                    &source[range],
                );
            }
            _ => {}
        }
    }
    patches.sort_by_key(|patch| (patch.range.start, std::cmp::Reverse(patch.range.end)));
    let mut resolved = Vec::<Patch>::new();
    for patch in patches {
        // Reference definitions may also be reported inside an opaque quote or block.
        if resolved
            .last()
            .is_some_and(|last| last.kind == SpanKind::Opaque && patch.range.end <= last.range.end)
        {
            continue;
        }
        resolved.push(patch);
    }
    (resolved, decorations)
}

fn opaque_patch(source: &str, range: Range<usize>) -> Patch {
    Patch {
        owner: range.clone(),
        kind: SpanKind::Opaque,
        rendered: source[range.clone()].to_owned(),
        range,
    }
}

fn opaque_block(tag: &Tag<'_>) -> Option<Option<DecorationKind>> {
    match tag {
        Tag::CodeBlock(kind) => Some(Some(DecorationKind::CodeBlock {
            info: match kind {
                CodeBlockKind::Fenced(info) => info.to_string(),
                CodeBlockKind::Indented => String::new(),
            },
        })),
        Tag::BlockQuote(_) => Some(Some(DecorationKind::Quote)),
        Tag::HtmlBlock
        | Tag::FootnoteDefinition(_)
        | Tag::Image { .. }
        | Tag::Table(_)
        | Tag::MetadataBlock(_) => Some(None),
        _ => None,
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
