//! Markdown preview and source transactions. All coordinates are UTF-8 byte offsets.
mod commands;
mod projection;
#[cfg(test)]
mod tests;

pub use commands::{Command, command};
pub use projection::{Decoration, DecorationKind, Preview, Reveal, Span, SpanKind};

use std::{fmt, ops::Range};
use unicode_segmentation::GraphemeCursor;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidRange,
    SplitGrapheme,
    HiddenSyntax,
    Opaque,
    StaleSource,
    InvalidCommand,
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::InvalidRange => "range is outside the Markdown text",
            Self::SplitGrapheme => "range splits a grapheme or a CRLF line ending",
            Self::HiddenSyntax => "reveal the Markdown syntax before editing across it",
            Self::Opaque => "reveal this construct before editing it",
            Self::StaleSource => "Markdown changed after the edit was prepared",
            Self::InvalidCommand => "the Markdown command cannot be applied to this selection",
        })
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceEdit {
    pub range: Range<usize>,
    pub expected: String,
    pub replacement: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Transaction {
    base: String,
    edits: Vec<SourceEdit>,
    selection: Range<usize>,
}

impl Transaction {
    /// Edits use original source coordinates and sorted, nonoverlapping ranges.
    pub fn edits(&self) -> &[SourceEdit] {
        &self.edits
    }

    /// The selection in the source after applying the transaction.
    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    /// A preview can change after any concurrent edit, even outside the locally changed bytes.
    pub fn apply(&self, current: &str) -> Result<String, Error> {
        if current != self.base {
            return Err(Error::StaleSource);
        }
        let mut result = String::new();
        let mut offset = 0;
        for edit in &self.edits {
            result.push_str(&current[offset..edit.range.start]);
            result.push_str(&edit.replacement);
            offset = edit.range.end;
        }
        result.push_str(&current[offset..]);
        Ok(result)
    }

    fn new(
        source: &str,
        replacements: impl IntoIterator<Item = (Range<usize>, String)>,
        selection: Range<usize>,
    ) -> Result<Self, Error> {
        let mut end = 0;
        let mut edits = Vec::new();
        for (range, replacement) in replacements {
            check_range(source, &range)?;
            if range.start < end {
                return Err(Error::InvalidRange);
            }
            end = range.end;
            if source[range.clone()] != replacement {
                edits.push(SourceEdit {
                    expected: source[range.clone()].to_owned(),
                    range,
                    replacement,
                });
            }
        }
        let mut txn = Self {
            base: source.to_owned(),
            edits,
            selection: selection.clone(),
        };
        let updated = txn.apply(source)?;
        if selection.start > selection.end || selection.end > updated.len() {
            return Err(Error::InvalidRange);
        }
        // Deleting an intervening character can join clusters. Keep the new caret outside them.
        txn.selection = if selection.is_empty() {
            let at = boundary_after(&updated, selection.start);
            at..at
        } else {
            boundary_before(&updated, selection.start)..boundary_after(&updated, selection.end)
        };
        Ok(txn)
    }
}

fn is_boundary(text: &str, at: usize) -> bool {
    text.is_char_boundary(at)
        && GraphemeCursor::new(at, text.len(), true)
            .is_boundary(text, 0)
            .unwrap_or(false)
}

fn boundary_after(text: &str, mut at: usize) -> usize {
    while !is_boundary(text, at) {
        at += 1;
    }
    at
}

fn boundary_before(text: &str, mut at: usize) -> usize {
    while !is_boundary(text, at) {
        at -= 1;
    }
    at
}

fn check_range(text: &str, range: &Range<usize>) -> Result<(), Error> {
    if range.start > range.end || range.end > text.len() {
        return Err(Error::InvalidRange);
    }
    if !is_boundary(text, range.start) || !is_boundary(text, range.end) {
        return Err(Error::SplitGrapheme);
    }
    Ok(())
}

fn line_end(source: &str) -> usize {
    source.find(['\r', '\n']).unwrap_or(source.len())
}

fn newline_for(source: &str, range: &Range<usize>) -> &'static str {
    // Prefer a line ending adjacent to the insertion when the file has mixed endings.
    let index = source[..range.start].rfind(['\n', '\r']).or_else(|| {
        source[range.end..]
            .find(['\n', '\r'])
            .map(|i| range.end + i)
    });
    match index {
        Some(i)
            if source[i..].starts_with("\r\n")
                || source[..i].ends_with('\r') && source[i..].starts_with('\n') =>
        {
            "\r\n"
        }
        Some(i) if source[i..].starts_with('\r') => "\r",
        _ => "\n",
    }
}

fn normalize_newlines(text: &str, newline: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', newline)
}
