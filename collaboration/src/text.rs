use crate::{Error, FormatRead, FormatWrite, ObjectFormat, Replica, Result};
use automerge::{ObjId, ObjType, ReadDoc, transaction::Transactable};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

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
        offset == self.0.len()
            || self
                .0
                .grapheme_indices(true)
                .any(|(index, _)| index == offset)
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

/// Smallest single splice between two source snapshots, at whole grapheme boundaries.
pub fn changed_range<'a>(before: &str, after: &'a str) -> (Range<usize>, &'a str) {
    let start = common_bytes(before.graphemes(true), after.graphemes(true));
    let end = common_bytes(
        before[start..].graphemes(true).rev(),
        after[start..].graphemes(true).rev(),
    );
    (start..before.len() - end, &after[start..after.len() - end])
}

fn common_bytes<'a>(
    left: impl Iterator<Item = &'a str>,
    right: impl Iterator<Item = &'a str>,
) -> usize {
    left.zip(right)
        .take_while(|(a, b)| a == b)
        .map(|(text, _)| text.len())
        .sum()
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
        let delete = value[range].chars().count();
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
