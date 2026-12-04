//! Block precedence and delimiter rules from @lezer/markdown.
use super::{MarkdownDialect, MarkdownNode as Node, MarkdownNodeKind::*, inline};
use std::ops::Range;

#[derive(Clone, Copy)]
struct Line<'a> {
    text: &'a str,
    start: usize,
}

impl<'a> Line<'a> {
    fn end(self) -> usize {
        self.start + self.text.len()
    }
    fn content(self) -> &'a str {
        self.text.trim_start_matches([' ', '\t'])
    }
    fn indent(self) -> usize {
        self.text.len() - self.content().len()
    }
    fn content_start(self) -> usize {
        self.start + self.indent()
    }
}

fn lines(source: &str) -> Vec<Line<'_>> {
    let mut result = Vec::new();
    let mut start = 0;
    while start < source.len() {
        let rest = &source[start..];
        let len = rest.find(['\n', '\r']).unwrap_or(rest.len());
        result.push(Line {
            text: &rest[..len],
            start,
        });
        start += len
            + if rest[len..].starts_with("\r\n") {
                2
            } else {
                usize::from(len < rest.len())
            };
    }
    result
}

fn fence(line: Line<'_>) -> Option<(u8, usize)> {
    let text = line.content();
    let mark = *text.as_bytes().first()?;
    if line.indent() >= 4
        || line.text[..line.indent()].contains('\t')
        || !matches!(mark, b'~' | b'`')
    {
        return None;
    }
    let n = text.bytes().take_while(|b| *b == mark).count();
    (n >= 3 && (mark != b'`' || !text[n..].contains('`'))).then_some((mark, n))
}

fn rule(text: &str) -> bool {
    let mut marks = text.bytes().filter(|b| !matches!(b, b' ' | b'\t'));
    let Some(mark @ (b'*' | b'-' | b'_')) = marks.next() else {
        return false;
    };
    let mut n = 1;
    marks.all(|b| {
        n += 1;
        b == mark
    }) && n >= 3
}

fn setext(line: Line<'_>) -> Option<super::MarkdownNodeKind> {
    let text = line.content().trim_end();
    let mark = *text.as_bytes().first()?;
    if line.indent() > 3 || !text.bytes().all(|b| b == mark) {
        return None;
    }
    match mark {
        b'=' => Some(SetextHeading1),
        b'-' => Some(SetextHeading2),
        _ => None,
    }
}

fn hashes(text: &str) -> Option<usize> {
    let n = text.bytes().take_while(|b| *b == b'#').count();
    ((1..=6).contains(&n) && text.as_bytes().get(n).is_none_or(u8::is_ascii_whitespace))
        .then_some(n)
}

fn list(text: &str) -> Option<usize> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    match (digits, text.as_bytes().get(digits)?) {
        (0, b'*' | b'-' | b'+') | (1..=9, b'.' | b')') => (),
        _ => return None,
    }
    let n = digits + 1;
    text.as_bytes()
        .get(n)
        .is_none_or(u8::is_ascii_whitespace)
        .then_some(n)
}

fn table_delimiter(s: &str) -> bool {
    let cells = s.trim().trim_matches('|');
    !cells.is_empty()
        && cells.split('|').all(|cell| {
            let dashes = cell.trim().trim_matches(':');
            !dashes.is_empty() && dashes.bytes().all(|b| b == b'-')
        })
}

fn inline_nodes(source: &str, range: Range<usize>) -> Vec<Node> {
    let mut nodes = inline::parse(&source[range.clone()], MarkdownDialect::Extended);
    for node in &mut nodes {
        node.shift(range.start as isize);
    }
    nodes
}

fn strip(line: Line<'_>, count: usize) -> Line<'_> {
    Line {
        text: &line.text[count..],
        start: line.start + count,
    }
}

fn list_block(source: &str, lines: &[Line<'_>], i: &mut usize, depth: usize) -> Node {
    let first = lines[*i];
    let marker =
        |line: Line<'_>| list(line.content()).map(|n| (n, line.content().as_bytes()[n - 1]));
    let (_, style) = marker(first).unwrap();
    let mut items = Vec::new();
    while let Some(&line) = lines.get(*i) {
        let Some((n, m)) = marker(line) else { break };
        if m != style || line.indent() >= 4 || rule(line.content()) {
            break;
        }
        *i += 1;
        let start = line.content_start();
        let after = strip(line, line.indent() + n);
        let padding = after.indent();
        let body = strip(after, if padding > 4 { 1 } else { padding });
        let column = line.indent()
            + n
            + if (1..=4).contains(&padding) {
                padding
            } else {
                1
            };
        let mut content = vec![body];
        let mut children = vec![Node::leaf(ListMark, start..body.start)];
        if matches!(body.text.as_bytes(), [b'[', b'x' | b'X' | b' ', b']', rest @ ..] if rest.first().is_none_or(u8::is_ascii_whitespace))
        {
            children.push(Node::leaf(TaskMarker, body.start..body.start + 3));
            content[0] = strip(body, 3);
        }
        let mut j = *i;
        while let Some(&next) = lines.get(j) {
            if next.content().is_empty() {
                content.push(next);
                j += 1;
            } else if next.indent() >= column {
                content.push(strip(next, column));
                j += 1;
                *i = j;
            } else {
                break;
            }
        }
        while content.len() > 1 && content.last().is_some_and(|l| l.content().is_empty()) {
            content.pop();
        }
        let end = content.last().unwrap().end();
        children.extend(blocks(source, &content, end, depth + 1));
        items.push(Node::new(ListItem, start..end, children));
        if lines
            .get(j)
            .and_then(|l| marker(*l))
            .is_some_and(|(_, m)| m == style)
        {
            *i = j;
        }
    }
    let end = items.last().unwrap().range.end;
    Node::new(
        if style == b'.' || style == b')' {
            OrderedList
        } else {
            BulletList
        },
        first.content_start()..end,
        items,
    )
}

fn html_block(s: &str, breaking_paragraph: bool) -> Option<&'static str> {
    use regex::Regex;
    use std::sync::LazyLock;
    if !s.starts_with('<') {
        return None;
    }
    for (open, close) in [("<!--", "-->"), ("<?", "?>"), ("<![CDATA[", "]]>")] {
        if s.starts_with(open) {
            return Some(close);
        }
    }
    if s.starts_with("<!") && s.as_bytes().get(2).is_some_and(u8::is_ascii_uppercase) {
        return Some(">");
    }
    let tag = s[1..].trim_start_matches('/');
    let len = tag.bytes().take_while(u8::is_ascii_alphanumeric).count();
    if len == 0
        || !tag
            .as_bytes()
            .get(len)
            .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
    {
        return None;
    }
    let name = &tag[..len];
    for (open, close) in [
        ("pre", "</pre>"),
        ("script", "</script>"),
        ("style", "</style>"),
        ("textarea", "</textarea>"),
    ] {
        if !s.starts_with("</") && name.eq_ignore_ascii_case(open) {
            return Some(close);
        }
    }
    let known = "address article aside base basefont blockquote body caption center col colgroup dd details dialog dir div dl dt fieldset figcaption figure footer form frame frameset h1 h2 h3 h4 h5 h6 head header hr html iframe legend li link main menu menuitem nav noframes ol optgroup option p param section source summary table tbody td tfoot th thead title tr track ul";
    if known
        .split_whitespace()
        .any(|tag| name.eq_ignore_ascii_case(tag))
    {
        return Some("");
    }
    static COMPLETE_TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)^(?:</[a-z][\w-]*\s*>|<[a-z][\w-]*(?:\s+[a-z:_][\w.:-]*(?:\s*=\s*(?:[^\s"'=<>`]+|'[^']*'|"[^"]*"))?)*\s*/?>)\s*$"#).unwrap()
    });
    (!breaking_paragraph && COMPLETE_TAG.is_match(s)).then_some("")
}

fn definition(source: &str, lines: &[Line<'_>]) -> Option<Node> {
    let line = lines[0];
    if !line.content().starts_with('[') || !line.text.contains("]:") {
        return None;
    }
    // A destination can start on the next line, followed by a quoted title.
    let mut last = 0;
    while last + 1 < lines.len() && !lines[last + 1].content().is_empty() {
        last += 1;
        if last >= 2 && !lines[last].text.contains(['"', '\'', '(']) {
            break;
        }
    }
    let node = inline::definition(source, line.content_start()..lines[last].end())?;
    let end_line = lines.iter().find(|line| line.end() >= node.range.end)?;
    source[node.range.end..end_line.end()]
        .trim()
        .is_empty()
        .then_some(node)
}

pub fn parse(source: &str) -> Node {
    Node::new(
        Document,
        0..source.len(),
        blocks(source, &lines(source), source.len(), 0),
    )
}

fn blocks(source: &str, lines: &[Line<'_>], extent: usize, depth: usize) -> Vec<Node> {
    if depth >= 64 {
        return lines
            .first()
            .map(|l| Node::leaf(CodeBlock, l.start..extent))
            .into_iter()
            .collect();
    }
    let mut blocks = Vec::new();
    let mut i = 0;
    while let Some(&line) = lines.get(i) {
        i += 1;
        let s = line.content();
        let start = line.content_start();
        let end = line.end();
        if s.is_empty() {
            continue;
        }
        if depth == 0
            && line.start == 0
            && matches!(s, "---" | "+++")
            && let Some(n) = lines[i..].iter().position(|l| l.text.trim_end() == s)
        {
            i += n + 1;
            blocks.push(Node::leaf(Metadata, line.start..lines[i - 1].end()));
        } else if let Some((mark, n)) = fence(line) {
            let mut children = vec![Node::leaf(CodeMark, start..start + n)];
            let info = s[n..].trim();
            if !info.is_empty() {
                let at = start + n + s[n..].find(info).unwrap();
                children.push(Node::leaf(CodeInfo, at..at + info.len()));
            }
            let body_start = lines.get(i).map_or(extent, |l| l.start);
            let mut body_end = extent;
            while let Some(&next) = lines.get(i) {
                i += 1;
                if let Some((m, k)) = fence(next)
                    && m == mark
                    && k >= n
                    && next.content()[k..].trim().is_empty()
                {
                    body_end = next.start;
                    children.push(Node::leaf(
                        CodeMark,
                        next.content_start()..next.content_start() + k,
                    ));
                    break;
                }
            }
            if body_start < body_end {
                let at = children.partition_point(|c| c.range.start < body_start);
                children.insert(at, Node::leaf(CodeText, body_start..body_end));
            }
            blocks.push(Node::new(
                FencedCode,
                start..lines[i - 1].end().max(body_end),
                children,
            ));
        } else if line.indent() >= 4 || line.text[..line.indent()].contains('\t') {
            while lines
                .get(i)
                .is_some_and(|l| l.indent() >= 4 || l.text[..l.indent()].contains('\t'))
            {
                i += 1;
            }
            blocks.push(Node::leaf(CodeBlock, line.start..lines[i - 1].end()));
        } else if let Some(n) = hashes(s) {
            let body = s[n..].trim_start();
            let at = end - body.len();
            let trimmed = body.trim_end();
            let before_hash = trimmed.trim_end_matches('#');
            let visible = if before_hash.is_empty() || before_hash.ends_with([' ', '\t']) {
                before_hash.trim_end()
            } else {
                trimmed
            };
            let mut children = vec![Node::leaf(HeaderMark, start..at)];
            children.extend(inline_nodes(source, at..at + visible.len()));
            if at + visible.len() < end {
                children.push(Node::leaf(HeaderMark, at + visible.len()..end));
            }
            blocks.push(Node::new(
                [
                    ATXHeading1,
                    ATXHeading2,
                    ATXHeading3,
                    ATXHeading4,
                    ATXHeading5,
                    ATXHeading6,
                ][n - 1],
                start..end,
                children,
            ));
        } else if rule(s) {
            blocks.push(Node::leaf(HorizontalRule, start..end));
        } else if s.starts_with('>') {
            let mut quoted = Vec::new();
            for current in lines[i - 1..]
                .iter()
                .copied()
                .take_while(|l| l.indent() < 4 && l.content().starts_with('>'))
            {
                let after = strip(current, current.indent() + 1);
                quoted.push(strip(
                    after,
                    usize::from(after.text.starts_with([' ', '\t'])),
                ));
            }
            i += quoted.len() - 1;
            let end = quoted.last().unwrap().end();
            blocks.push(Node::new(
                Blockquote,
                start..end,
                self::blocks(source, &quoted, end, depth + 1),
            ));
        } else if list(s).is_some() {
            i -= 1;
            blocks.push(list_block(source, lines, &mut i, depth));
        } else if let Some(close) = html_block(s, false) {
            if close.is_empty() {
                while lines.get(i).is_some_and(|l| !l.content().is_empty()) {
                    i += 1;
                }
            } else {
                while !lines[i - 1]
                    .text
                    .to_ascii_lowercase()
                    .contains(&close.to_ascii_lowercase())
                    && i < lines.len()
                {
                    i += 1;
                }
            }
            blocks.push(Node::leaf(HTMLBlock, start..lines[i - 1].end()));
        } else if s.starts_with("[^") && s.contains("]:") {
            while lines.get(i).is_some_and(|l| l.indent() >= 4) {
                i += 1;
            }
            blocks.push(Node::leaf(Footnote, start..lines[i - 1].end()));
        } else if let Some(def) = definition(source, &lines[i - 1..]) {
            while lines.get(i).is_some_and(|l| l.start < def.range.end) {
                i += 1;
            }
            blocks.push(def);
        } else if s.contains('|') && lines.get(i).is_some_and(|l| table_delimiter(l.text)) {
            i += 1;
            while lines.get(i).is_some_and(|l| l.text.contains('|')) {
                i += 1;
            }
            blocks.push(Node::leaf(Table, start..lines[i - 1].end()));
        } else {
            while let Some(&next) = lines.get(i) {
                let text = next.content();
                if text.is_empty()
                    || setext(next).is_some()
                    || hashes(text).is_some()
                    || fence(next).is_some()
                    || rule(text)
                    || list(text).is_some()
                    || text.starts_with('>')
                    || html_block(text, true).is_some()
                {
                    break;
                }
                i += 1;
            }
            let end = lines[i - 1].end();
            let mut children = inline_nodes(source, start..end);
            if let Some(&underline) = lines.get(i)
                && let Some(kind) = setext(underline)
            {
                i += 1;
                children.push(Node::leaf(HeaderMark, end..underline.end()));
                blocks.push(Node::new(kind, start..underline.end(), children));
            } else {
                blocks.push(Node::new(Paragraph, start..end, children));
            }
        }
    }
    blocks
}
