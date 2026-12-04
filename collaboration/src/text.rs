use crate::{Error, FormatRead, FormatWrite, ObjectFormat, Replica, Result};
use automerge::{ObjId, ObjType, ReadDoc, transaction::Transactable};
use std::ops::Range;
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

const CONTENT: &str = "file-text";

/// A plugin can register another UTF-8 extension using the same editable CRDT representation.
pub struct TextFile(pub &'static str);

impl ObjectFormat for TextFile {
    fn is_source_text(&self) -> bool {
        true
    }

    fn extension(&self) -> &'static str {
        self.0
    }

    fn import(&self, mut object: FormatWrite<'_>, bytes: &[u8]) -> Result<()> {
        let value = utf8(bytes)?;
        let (doc, entry) = object.state();
        let text = doc.put_object(entry, CONTENT, ObjType::Text)?;
        doc.splice_text(&text, 0, 0, value)?;
        Ok(())
    }

    fn project(&self, object: FormatRead<'_>) -> Result<Vec<u8>> {
        let (doc, entry) = object.state();
        Ok(doc.text(content_object(doc, entry)?)?.into_bytes())
    }

    fn apply_external(&self, mut object: FormatWrite<'_>, bytes: &[u8]) -> Result<()> {
        let value = utf8(bytes)?;
        let (doc, entry) = object.state();
        let text = content_object(doc, entry)?;
        doc.update_text(&text, value)?;
        Ok(())
    }
}

fn content_object(doc: &impl ReadDoc, entry: &ObjId) -> Result<ObjId> {
    match doc.get_all(entry, CONTENT)?.as_slice() {
        [(automerge::Value::Object(ObjType::Text), id)] => Ok(id.clone()),
        _ => Err(Error::invalid("missing or conflicting source text")),
    }
}

fn utf8(bytes: &[u8]) -> Result<&str> {
    std::str::from_utf8(bytes).map_err(|_| Error::invalid("source file must be UTF-8"))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextSource<'a> {
    File(&'a str),
    CodeBlock { note: &'a str, block: &'a str },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TextAddress {
    pub(super) object: String,
    pub(super) block: Option<String>,
}

pub(super) struct SourceRevision {
    target: TextAddress,
    heads: Vec<automerge::ChangeHash>,
    text: String,
}

impl From<TextSource<'_>> for TextAddress {
    fn from(source: TextSource<'_>) -> Self {
        match source {
            TextSource::File(object) => Self {
                object: object.into(),
                block: None,
            },
            TextSource::CodeBlock { note, block } => Self {
                object: note.into(),
                block: Some(block.into()),
            },
        }
    }
}

/// Byte-indexed boundaries for editor text. Each extended grapheme, including CRLF, is atomic.
#[derive(Clone, Copy, Debug)]
pub struct TextBuffer<'a>(&'a str);

impl<'a> TextBuffer<'a> {
    pub fn new(source: &'a str) -> Self {
        Self(source)
    }

    pub fn is_boundary(self, offset: usize) -> bool {
        self.0.is_char_boundary(offset)
            && GraphemeCursor::new(offset, self.0.len(), true)
                .is_boundary(self.0, 0)
                .unwrap_or(false)
    }

    pub fn previous_boundary(self, offset: usize) -> Option<usize> {
        if offset > self.0.len() {
            return None;
        }
        self.0
            .grapheme_indices(true)
            .rev()
            .find_map(|(index, _)| (index < offset).then_some(index))
    }

    pub fn next_boundary(self, offset: usize) -> Option<usize> {
        self.0
            .grapheme_indices(true)
            .map(|(index, _)| index)
            .chain([self.0.len()])
            .find(|&index| index > offset)
    }

    pub fn splice(self, range: Range<usize>, insert: &str) -> Result<String> {
        self.validate(&range)?;
        let mut result = self.0.to_owned();
        result.replace_range(range, insert);
        Ok(result)
    }

    fn validate(self, range: &Range<usize>) -> Result<()> {
        if range.start > range.end || !self.is_boundary(range.start) || !self.is_boundary(range.end)
        {
            return Err(Error::invalid(
                "source range is outside text or splits a grapheme",
            ));
        }
        Ok(())
    }
}

/// Character-indexed splices for one indentation command and its resulting selection.
pub fn indent_lines(
    text: &str,
    selected: Range<usize>,
    outdent: bool,
) -> Result<(Vec<Range<usize>>, Range<usize>)> {
    if selected.start > selected.end || selected.end > text.chars().count() {
        return Err(Error::invalid("invalid indentation range"));
    }
    if !outdent && selected.is_empty() {
        let caret = selected.start + 1;
        return Ok((std::iter::once(selected).collect(), caret..caret));
    }
    let chars: Vec<_> = text.chars().collect();
    let first = chars[..selected.start]
        .iter()
        .rposition(|c| matches!(c, '\r' | '\n'))
        .map_or(0, |i| i + 1);
    let mut starts = vec![first];
    for at in first..selected.end {
        if at + 1 < selected.end
            && (chars[at] == '\n' || chars[at] == '\r' && chars.get(at + 1) != Some(&'\n'))
        {
            starts.push(at + 1);
        }
    }
    let mut result = selected.clone();
    let mut edits = Vec::new();
    for at in starts {
        if outdent {
            let count = if chars.get(at) == Some(&'\t') {
                1
            } else {
                chars[at..]
                    .iter()
                    .take(4)
                    .take_while(|c| **c == ' ')
                    .count()
            };
            if count > 0 {
                edits.push(at..at + count);
                result.start -= selected.start.saturating_sub(at).min(count);
                result.end -= selected.end.saturating_sub(at).min(count);
            }
        } else {
            edits.push(at..at);
            result.start += usize::from(at <= selected.start);
            result.end += 1;
        }
    }
    Ok((edits, result))
}

/// Smallest single splice between two source snapshots, at whole grapheme boundaries.
pub fn changed_range<'a>(before: &str, after: &'a str) -> (Range<usize>, &'a str) {
    let old = TextBuffer::new(before);
    let new = TextBuffer::new(after);
    let prefix = before
        .bytes()
        .zip(after.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let mut start = before.floor_char_boundary(prefix);
    while !old.is_boundary(start) || !new.is_boundary(start) {
        start = before.floor_char_boundary(start - 1);
    }
    let suffix = before[start..]
        .bytes()
        .rev()
        .zip(after[start..].bytes().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let mut end = before.ceil_char_boundary(before.len() - suffix);
    let mut new_end = after.len() - (before.len() - end);
    // Identical suffix bytes may join different graphemes on either side of the edit.
    while !old.is_boundary(end) || !new.is_boundary(new_end) {
        let n = before[end..].chars().next().unwrap().len_utf8();
        end += n;
        new_end += n;
    }
    (start..end, &after[start..new_end])
}

impl Replica {
    pub fn read_source(&self, source: TextSource<'_>) -> Result<String> {
        match source {
            TextSource::File(id) => Ok(self.doc.text(self.file_text_object(id)?)?),
            TextSource::CodeBlock { note, block } => self
                .open_note_block(note, block)?
                .filter(|block| block.kind == "code_block")
                .and_then(|block| crate::notes::rich_text(&block.raw).map(|(text, _)| text))
                .ok_or_else(|| Error::invalid("editable code block not found")),
        }
    }

    pub fn replace_source(&mut self, source: TextSource<'_>, replacement: &str) -> Result<bool> {
        let previous = self.read_source(source)?;
        let (range, insert) = changed_range(&previous, replacement);
        self.splice_current_source(source, &previous, range, insert)
    }

    pub fn splice_source(
        &mut self,
        source: TextSource<'_>,
        range: Range<usize>,
        insert: &str,
    ) -> Result<bool> {
        let value = self.read_source(source)?;
        self.splice_current_source(source, &value, range, insert)
    }

    /// Returns false if the displayed revision is stale. An accepted no-op also matches.
    pub fn splice_source_if_current(
        &mut self,
        source: TextSource<'_>,
        expected: &str,
        range: Range<usize>,
        insert: &str,
    ) -> Result<bool> {
        let target = TextAddress::from(source);
        let heads = self.heads();
        let mut text = match self.displayed_source.take() {
            Some(revision) if revision.target == target && revision.heads == heads => revision.text,
            _ => self.read_source(source)?,
        };
        if text != expected {
            return Ok(false);
        }
        self.splice_current_source(source, &text, range.clone(), insert)?;
        text.replace_range(range, insert);
        self.displayed_source = Some(SourceRevision {
            target,
            heads: self.heads(),
            text,
        });
        Ok(true)
    }

    fn splice_current_source(
        &mut self,
        source: TextSource<'_>,
        value: &str,
        range: Range<usize>,
        insert: &str,
    ) -> Result<bool> {
        TextBuffer::new(value).validate(&range)?;
        if value[range.clone()] == *insert {
            return Ok(false);
        }
        let address = TextAddress::from(source);
        let text = match source {
            TextSource::File(id) => self.file_text_object(id)?,
            TextSource::CodeBlock { note, block } => match self.find_editable_text(note, block)? {
                Some(text) => text,
                None => {
                    // A legacy code block may predate text storage. Seed it from its preserved content.
                    self.new_paragraph(&self.entry(note)?, block, value)?;
                    self.find_editable_text(note, block)?
                        .ok_or_else(|| Error::invalid("code block storage unavailable"))?
                }
            },
        };
        let start = value[..range.start].chars().count();
        let delete = crate::undo::Deletion::Source(&value[range]);
        self.splice_managed_text(address, text, start, delete, insert, "edit source text")?;
        Ok(true)
    }

    fn file_text_object(&self, id: &str) -> Result<ObjId> {
        let object = self.object(id)?;
        if !self.handler(&object.path)?.is_source_text() {
            return Err(Error::invalid("object is not a registered source file"));
        }
        content_object(&self.doc, &self.entry(id)?)
    }

    pub(super) fn find_managed_text(&self, address: &TextAddress) -> Result<Option<ObjId>> {
        match &address.block {
            Some(block) => self.find_editable_text(&address.object, block),
            None => self.file_text_object(&address.object).map(Some),
        }
    }
}

#[cfg(test)]
mod diff_tests {
    use super::*;
    #[test]
    fn cached_source_checks_the_file_and_heads_before_splicing() -> Result<()> {
        let mut replica = Replica::new();
        let id = replica.create("notes.txt", "🙂".as_bytes())?;
        let other_id = replica.create("second.txt", "🙂".as_bytes())?;
        let source = TextSource::File(&id);
        let other = TextSource::File(&other_id);
        assert!(replica.splice_source_if_current(source, "🙂", 4..4, "а")?);
        assert!(!replica.splice_source_if_current(other, "🙂а", 4..6, "в")?);
        assert_eq!(replica.read_source(other)?, "🙂");
        assert!(replica.splice_source_if_current(source, "🙂а", 4..6, "а")?);
        let mut peer = replica.fork();
        peer.replace_source(source, "🙂б")?;
        replica.merge(&mut peer)?;
        assert!(!replica.splice_source_if_current(source, "🙂а", 4..6, "в")?);
        assert!(replica.splice_source_if_current(source, "🙂б", 4..6, "в")?);
        assert!(replica.undo_local_for(&id)?);
        assert!(!replica.splice_source_if_current(source, "🙂в", 4..6, "г")?);
        assert_eq!(replica.read_source(source)?, "🙂б");
        Ok(())
    }

    #[test]
    fn fast_splice_matches_whole_grapheme_diff() {
        let texts = [
            "",
            "a",
            "b",
            "\r",
            "\n",
            "\r\n",
            "е",
            "ё",
            "e\u{301}",
            "\u{301}",
            "🇩",
            "🇪🇪",
            "🇪🇪🇪",
            "👩\u{200d}💻",
            "\u{200d}💻",
            "नमस्ते",
            "🙂",
        ];
        for head in texts {
            for a in texts {
                for b in texts {
                    let before = format!("{head}{a}🇪🇪\r\n");
                    let after = format!("{head}{b}🇪🇪\r\n");
                    let same = |a: &str, b: &str, reverse| {
                        if reverse {
                            a.graphemes(true)
                                .rev()
                                .zip(b.graphemes(true).rev())
                                .take_while(|(a, b)| a == b)
                                .map(|(s, _)| s.len())
                                .sum::<usize>()
                        } else {
                            a.graphemes(true)
                                .zip(b.graphemes(true))
                                .take_while(|(a, b)| a == b)
                                .map(|(s, _)| s.len())
                                .sum()
                        }
                    };
                    let start = same(&before, &after, false);
                    let suffix = same(&before[start..], &after[start..], true);
                    assert_eq!(
                        changed_range(&before, &after),
                        (
                            start..before.len() - suffix,
                            &after[start..after.len() - suffix]
                        )
                    );
                }
            }
        }
    }
}
