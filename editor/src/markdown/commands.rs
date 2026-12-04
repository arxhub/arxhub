use super::{
    Error, Preview, Reveal, SpanKind, Transaction, check_range, line_end, newline_for,
    projection::{list_prefix, overlaps},
};
use arx_lezer::markdown::{MarkdownNode, MarkdownNodeKind::TaskMarker, parse};
use std::ops::Range;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Command {
    Bold,
    Italic,
    Strike,
    InlineCode,
    Link { destination: String },
    Heading(u8),
    UnorderedList,
    OrderedList,
    ToggleTask,
    CodeBlock { info: String },
}

/// Apply a Markdown command to a selection expressed in original source bytes.
pub fn command(
    source: &str,
    selection: Range<usize>,
    command: Command,
) -> Result<Transaction, Error> {
    check_range(source, &selection)?;
    match command {
        Command::Bold => mark(source, selection, "**"),
        Command::Italic => mark(source, selection, "*"),
        Command::Strike => mark(source, selection, "~~"),
        Command::InlineCode => {
            reject_opaque(source, &selection)?;
            let snippet = &source[selection.clone()];
            if snippet.contains(['\n', '\r']) {
                return Err(Error::InvalidCommand);
            }
            let fence = "`".repeat(longest_run(snippet, '`') + 1);
            let pad = if (!snippet.trim_matches(' ').is_empty()
                && snippet.starts_with(' ')
                && snippet.ends_with(' '))
                || snippet.starts_with('`')
                || snippet.ends_with('`')
            {
                " "
            } else {
                ""
            };
            wrap(
                source,
                selection,
                format!("{fence}{pad}"),
                format!("{pad}{fence}"),
            )
        }
        Command::Link { destination } => {
            reject_opaque(source, &selection)?;
            if destination.is_empty()
                || destination.chars().any(char::is_control)
                || source[selection.clone()].contains(['\n', '\r'])
                || selection_inside_link(source, &selection)?
            {
                return Err(Error::InvalidCommand);
            }
            let mut url = String::new();
            for c in destination.chars() {
                if "\\<>&".contains(c) {
                    url.push('\\');
                }
                url.push(c);
            }
            wrap(source, selection, "[".to_owned(), format!("](<{url}>)"))
        }
        Command::Heading(level) if level > 6 => Err(Error::InvalidCommand),
        Command::Heading(_) | Command::UnorderedList | Command::OrderedList => {
            lines(source, selection, command)
        }
        Command::ToggleTask => task(source, selection),
        Command::CodeBlock { info } => code_block(source, selection, &info),
    }
}

fn selection_inside_link(source: &str, selection: &Range<usize>) -> Result<bool, Error> {
    Ok(Preview::new(source, Reveal::None)?
        .decorations()
        .iter()
        .any(|d| {
            matches!(d.kind, super::DecorationKind::Link(_))
                && (overlaps(&d.source, selection) || d.source.contains(&selection.start))
        }))
}

fn reject_opaque(source: &str, selection: &Range<usize>) -> Result<(), Error> {
    let preview = Preview::new(source, Reveal::None)?;
    if preview.spans().iter().any(|span| {
        matches!(
            span.kind,
            SpanKind::Opaque | SpanKind::Marker | SpanKind::Task(_)
        ) && (overlaps(&span.source, selection) || span.source.contains(&selection.start))
    }) {
        return Err(Error::Opaque);
    }
    Ok(())
}

fn mark(source: &str, selection: Range<usize>, marker: &str) -> Result<Transaction, Error> {
    reject_opaque(source, &selection)?;
    let len = marker.len();
    let preview = Preview::new(source, Reveal::None)?;
    let existing = preview.decorations().iter().find(|decoration| {
        let expected = match marker {
            "**" => super::DecorationKind::Bold,
            "~~" => super::DecorationKind::Strike,
            _ => super::DecorationKind::Italic,
        };
        decoration.kind == expected
            && decoration.source.start + len == selection.start
            && decoration.source.end.checked_sub(len) == Some(selection.end)
    });
    if let Some(decoration) = existing {
        let raw = &source[decoration.source.clone()];
        let delimiter = raw.as_bytes().first();
        if delimiter == raw.as_bytes().last() {
            return Transaction::new(
                source,
                [
                    (decoration.source.start..selection.start, String::new()),
                    (selection.end..decoration.source.end, String::new()),
                ],
                selection.start - len..selection.end - len,
            );
        }
    }

    let text = &source[selection.clone()];
    if text.contains(['\n', '\r'])
        || text.starts_with(char::is_whitespace)
        || text.ends_with(char::is_whitespace)
    {
        return Err(Error::InvalidCommand);
    }
    wrap(source, selection, marker.into(), marker.into())
}

fn wrap(
    source: &str,
    selection: Range<usize>,
    opening: String,
    closing: String,
) -> Result<Transaction, Error> {
    let after = selection.start + opening.len()..selection.end + opening.len();
    Transaction::new(
        source,
        [
            (selection.start..selection.start, opening),
            (selection.end..selection.end, closing),
        ],
        after,
    )
}

fn line_start(source: &str, at: usize) -> usize {
    source[..at].rfind(['\n', '\r']).map_or(0, |i| i + 1)
}

fn line_bounds(source: &str, selection: &Range<usize>) -> Range<usize> {
    let start = line_start(source, selection.start);
    let at = if !selection.is_empty() && line_start(source, selection.end) == selection.end {
        // A selection ending at column zero does not select that next physical line.
        selection.end
            - if source[..selection.end].ends_with("\r\n") {
                2
            } else {
                1
            }
    } else {
        selection.end
    };
    start..at + line_end(&source[at..])
}

fn line_ranges(source: &str, bounds: Range<usize>) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = bounds.start;
    loop {
        let end = start + line_end(&source[start..bounds.end]);
        ranges.push(start..end);
        if end == bounds.end {
            break;
        }
        start = end
            + if source[end..].starts_with("\r\n") {
                2
            } else {
                1
            };
    }
    ranges
}

fn heading_prefix(line: &str, indent: usize) -> Option<Range<usize>> {
    let hashes = line[indent..].bytes().take_while(|&b| b == b'#').count();
    let rest = &line[indent + hashes..];
    if !(1..=6).contains(&hashes) || !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    Some(indent..indent + hashes + rest.len() - rest.trim_start_matches([' ', '\t']).len())
}

fn lines(source: &str, selection: Range<usize>, command: Command) -> Result<Transaction, Error> {
    let bounds = line_bounds(source, &selection);
    let preview = Preview::new(source, Reveal::None)?;
    if preview
        .spans()
        .iter()
        .any(|s| s.kind == SpanKind::Opaque && overlaps(&s.source, &bounds))
    {
        return Err(Error::Opaque);
    }
    let mut edits = Vec::new();
    let mut index = 1_u64;
    for range in line_ranges(source, bounds) {
        let line = &source[range.clone()];
        if line.trim().is_empty() && !selection.is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        let marker = match command {
            Command::Heading(level) => {
                if indent > 3 || list_prefix(line).is_some() {
                    return Err(Error::InvalidCommand);
                }
                (
                    heading_prefix(line, indent),
                    if level == 0 {
                        String::new()
                    } else {
                        format!("{} ", "#".repeat(level as usize))
                    },
                )
            }
            Command::UnorderedList => (list_prefix(line), "- ".to_owned()),
            Command::OrderedList => {
                let prefix = format!("{index}. ");
                index += 1;
                (list_prefix(line), prefix)
            }
            _ => unreachable!(),
        };
        let existing = marker.0.unwrap_or(indent..indent);
        edits.push((
            range.start + existing.start..range.start + existing.end,
            marker.1,
        ));
    }
    let map = |at: usize| {
        let mut delta = 0_isize;
        for (range, value) in &edits {
            if at < range.start {
                break;
            }
            if at < range.end {
                return range.start.saturating_add_signed(delta) + value.len();
            }
            delta += value.len() as isize - range.len() as isize;
        }
        at.saturating_add_signed(delta)
    };
    let after = map(selection.start)..map(selection.end);
    Transaction::new(source, edits, after)
}

fn task(source: &str, selection: Range<usize>) -> Result<Transaction, Error> {
    let caret = selection.start;
    let start = line_start(source, caret);
    let end = start + line_end(&source[start..]);
    if selection.end > end {
        return Err(Error::InvalidCommand);
    }
    fn marker_on_line(node: &MarkdownNode, start: usize, end: usize) -> Option<Range<usize>> {
        let range = node.range();
        if range.end <= start || range.start > end {
            return None;
        }
        if node.kind() == TaskMarker {
            return Some(range);
        }
        node.children()
            .find_map(|child| marker_on_line(child, start, end))
    }
    if let Some(marker) = marker_on_line(&parse(source), start, end) {
        let checked = source.as_bytes()[marker.start + 1] != b' ';
        return Transaction::new(
            source,
            [(
                marker.start + 1..marker.start + 2,
                if checked { " " } else { "x" }.to_owned(),
            )],
            selection,
        );
    }

    let line = &source[start..end];
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    reject_opaque(source, &(start + indent..end))?;
    let (at, marker) =
        list_prefix(line).map_or((start + indent, "- [ ] "), |m| (start + m.end, "[ ] "));
    let shift = |point| {
        if point < at {
            point
        } else {
            point + marker.len()
        }
    };
    Transaction::new(
        source,
        [(at..at, marker.to_owned())],
        shift(selection.start)..shift(selection.end),
    )
}

fn code_block(source: &str, selection: Range<usize>, info: &str) -> Result<Transaction, Error> {
    if info.chars().any(char::is_control) || info.contains('`') {
        return Err(Error::InvalidCommand);
    }
    let range = line_bounds(source, &selection);
    reject_opaque(source, &range)?;
    let fence = "`".repeat(3.max(longest_run(&source[range.clone()], '`') + 1));
    let newline = newline_for(source, &range);
    let opening = format!("{fence}{info}{newline}");
    let closing = format!("{newline}{fence}");
    let after = range.start + opening.len()..range.end + opening.len();
    Transaction::new(
        source,
        [
            (range.start..range.start, opening),
            (range.end..range.end, closing),
        ],
        after,
    )
}

fn longest_run(text: &str, character: char) -> usize {
    let mut current = 0;
    let mut longest = 0;
    for c in text.chars() {
        current = if c == character { current + 1 } else { 0 };
        longest = longest.max(current);
    }
    longest
}
