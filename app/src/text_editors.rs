use crate::SyntaxRole;
use crate::shared::{SharedBlock, SharedBlockHandlers};
use crate::{FieldRow, FileView, InlineRun, MarkdownCaret, MarkdownRow, Result, field, model};
use arx_collaboration::{Replica, TextSource, changed_range};
use arx_core::runtime::ServicePlugin;
use arx_editor::markdown::{DecorationKind, Preview, Reveal, SpanKind};
use arx_editor::syntax::{Role, Token, highlight};
use slint::{Model, ModelRc, VecModel};
use std::ops::Range;

pub fn plugin() -> ServicePlugin {
    ServicePlugin::new("text-editor", |context| {
        context.contribute("md", FileView::Markdown)?;
        context.contribute("markdown", FileView::Markdown)?;
        context.contribute("@source", FileView::Text)?;
        context.contribute(
            "code_block",
            SharedBlockHandlers {
                draw: code,
                edit: edit_code,
            },
        )
    })
    .contributes::<FileView>()
    .contributes::<SharedBlockHandlers>()
}

fn code(_: &Replica, block: SharedBlock<'_>) -> Result<(String, Vec<FieldRow>)> {
    if !block.item.editable_text {
        return Ok((block.item.text.clone(), vec![]));
    }
    let text = &block.item.text;
    let lang = block.item.raw["attrs"]["language"]
        .as_str()
        .unwrap_or_default();
    Ok((
        lang.into(),
        vec![FieldRow {
            fields: model(vec![field("text", arx_i18n::tr!("Code"), text)]),
        }],
    ))
}

fn edit_code(replica: &mut Replica, block: SharedBlock<'_>, key: &str, value: &str) -> Result<()> {
    if key != "text" {
        return Err(arx_i18n::tr!("Code block field unavailable").into());
    }
    replica.replace_source(
        TextSource::CodeBlock {
            note: block.note,
            block: &block.item.id,
        },
        value,
    )?;
    Ok(())
}

/// Native text controls send the full displayed value. Only its changed range enters the CRDT.
pub fn edit_file(replica: &mut Replica, id: &str, source: &str, value: &str) -> Result<()> {
    let (range, insert) = changed_range(source, value);
    edit_range(replica, id, source, range, insert)
}

fn edit_range(
    replica: &mut Replica,
    id: &str,
    source: &str,
    range: Range<usize>,
    insert: &str,
) -> Result<()> {
    if !replica.splice_source_if_current(TextSource::File(id), source, range, insert)? {
        return Err(arx_i18n::tr!("File changed. Retry the edit in the updated text").into());
    }
    Ok(())
}

fn syntax_role(role: Role) -> SyntaxRole {
    match role {
        Role::Property => SyntaxRole::PropertyName,
        Role::String => SyntaxRole::StringValue,
        Role::Number => SyntaxRole::Number,
        Role::Keyword => SyntaxRole::Keyword,
        Role::Punctuation => SyntaxRole::Punctuation,
        Role::Mark => SyntaxRole::Mark,
        Role::Error => SyntaxRole::Error,
    }
}

pub(super) fn run_breaks(text: &str, code: bool) -> impl Iterator<Item = usize> + '_ {
    let bytes = text.as_bytes();
    unicode_linebreak::linebreaks(text)
        .map(|(end, _)| end)
        .filter(move |&end| {
            // A Unicode line-break opportunity between operator glyphs would split Fira Code's context.
            !code
                || end == bytes.len()
                || !bytes[end - 1].is_ascii_punctuation()
                || !bytes[end].is_ascii_punctuation()
        })
}

pub(super) fn source_runs(language: &str, source: &str) -> ModelRc<InlineRun> {
    syntax_runs(source, 0..source.len(), &highlight(language, source))
}

/// Byte ends in the model's source, including plain gaps between syntax tokens.
pub(super) struct SyntaxRuns {
    source: slint::SharedString,
    ends: Vec<(usize, SyntaxRole)>,
}

impl SyntaxRuns {
    pub(super) fn first_visible(&self, byte: usize) -> (usize, usize) {
        let row = self.ends.partition_point(|(end, _)| *end <= byte);
        (row, self.start(row))
    }

    fn start(&self, row: usize) -> usize {
        row.checked_sub(1)
            .map_or(0, |previous| self.ends[previous].0)
    }
}

impl Model for SyntaxRuns {
    type Data = InlineRun;

    fn row_count(&self) -> usize {
        self.ends.len()
    }

    fn row_data(&self, row: usize) -> Option<InlineRun> {
        let &(end, syntax) = self.ends.get(row)?;
        Some(InlineRun {
            text: self.source[self.start(row)..end].into(),
            syntax,
            code: true,
            ..Default::default()
        })
    }

    fn model_tracker(&self) -> &dyn slint::ModelTracker {
        &()
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub(super) fn syntax_runs(
    source: &str,
    range: Range<usize>,
    tokens: &[Token],
) -> ModelRc<InlineRun> {
    let first = tokens.partition_point(|t| t.range.end <= range.start);
    let Some(token) = tokens.get(first) else {
        return Default::default();
    };
    if token.range.start >= range.end {
        return Default::default();
    }
    let mut ends = Vec::new();
    let mut at = range.start;
    let mut push = |end: usize, syntax| {
        if at < end {
            if let Some((last_end, last_role)) = ends.last_mut()
                && *last_role == syntax
            {
                *last_end = end - range.start;
            } else {
                ends.push((end - range.start, syntax));
            }
            at = end;
        }
    };
    for token in tokens[first..]
        .iter()
        .take_while(|t| t.range.start < range.end)
    {
        push(token.range.start.max(range.start), SyntaxRole::Plain);
        push(token.range.end.min(range.end), syntax_role(token.role));
    }
    push(range.end, SyntaxRole::Plain);
    ModelRc::new(SyntaxRuns {
        source: source[range].into(),
        ends,
    })
}

fn physical_lines(source: &str) -> impl Iterator<Item = (Range<usize>, &'static str)> {
    let mut at = 0;
    let mut trailing = true;
    std::iter::from_fn(move || {
        if at == source.len() && !trailing {
            return None;
        }
        let start = at;
        let rest = &source[start..];
        let end = start + rest.find(['\n', '\r']).unwrap_or(rest.len());
        let eol = if source[end..].starts_with("\r\n") {
            "\r\n"
        } else if source[end..].starts_with('\n') {
            "\n"
        } else if source[end..].starts_with('\r') {
            "\r"
        } else {
            ""
        };
        at = end + eol.len();
        trailing = !eol.is_empty();
        Some((start..end, eol))
    })
}

#[derive(Default)]
struct ActiveStyles {
    bold: usize,
    italic: usize,
    strike: usize,
    link: usize,
    code: usize,
    heading: [usize; 6],
}

impl ActiveStyles {
    fn update(&mut self, kind: &DecorationKind, entering: bool) {
        let count = match kind {
            DecorationKind::Heading(level) => &mut self.heading[usize::from(*level) - 1],
            DecorationKind::Bold => &mut self.bold,
            DecorationKind::Italic => &mut self.italic,
            DecorationKind::Strike => &mut self.strike,
            DecorationKind::Link(_) => &mut self.link,
            DecorationKind::Code | DecorationKind::CodeBlock { .. } => &mut self.code,
            _ => return,
        };
        if entering {
            *count += 1;
        } else {
            *count -= 1;
        }
    }

    fn heading(&self) -> i32 {
        self.heading
            .iter()
            .rposition(|count| *count > 0)
            .map_or(0, |level| level as i32 + 1)
    }
}

/// The preview is parsed once for the whole file, including multiline constructs.
pub fn preview_rows(source: &str) -> Result<ModelRc<MarkdownRow>> {
    let preview = Preview::new(source, Reveal::None)?;
    let tokens = preview.tokens();
    let mut starts: Vec<_> = preview.decorations().iter().collect();
    let mut ends = starts.clone();
    starts.sort_unstable_by_key(|decoration| decoration.source.start);
    ends.sort_unstable_by_key(|decoration| decoration.source.end);
    let mut code_blocks = starts
        .iter()
        .copied()
        .filter(|d| matches!(d.kind, DecorationKind::CodeBlock { .. }))
        .map(|d| d.source.clone())
        .peekable();
    let mut starts = starts.iter().copied().peekable();
    let mut ends = ends.into_iter().peekable();
    let mut active = ActiveStyles::default();
    let mut rows = Vec::new();
    for (line, _) in physical_lines(source) {
        let mut heading = 0;
        let mut runs: Vec<InlineRun> = Vec::new();
        let mut text = String::new();
        let spans = preview.spans();
        let first = spans.partition_point(|span| span.source.end <= line.start);
        for span in spans[first..]
            .iter()
            .take_while(|span| span.source.start < line.end)
        {
            if span.visible.is_empty() || span.kind == SpanKind::Break {
                continue;
            }
            let start = line.start.max(span.source.start);
            let end = line.end.min(span.source.end);
            let visible = if span.source.len() == span.visible.len() {
                &preview.text()[span.visible.start + start - span.source.start
                    ..span.visible.start + end - span.source.start]
            } else if start == span.source.start && end == span.source.end {
                &preview.text()[span.visible.clone()]
            } else {
                // A source line may cut an unsupported multiline construct.
                &source[start..end]
            };
            while let Some(decoration) = starts.next_if(|d| d.source.start < end) {
                active.update(&decoration.kind, true);
            }
            while let Some(decoration) = ends.next_if(|d| d.source.end <= start) {
                active.update(&decoration.kind, false);
            }
            heading = heading.max(active.heading());
            let syntax = tokens
                .get(tokens.partition_point(|t| t.range.end <= start))
                .filter(|t| t.range.start <= start && end <= t.range.end)
                .map_or(SyntaxRole::Plain, |t| syntax_role(t.role));
            let run = InlineRun {
                syntax,
                text: visible.into(),
                bold: active.bold > 0,
                italic: active.italic > 0,
                strike: active.strike > 0,
                underline: false,
                link: active.link > 0,
                code: span.kind == SpanKind::Code || active.code > 0,
                muted: span.kind == SpanKind::Opaque,
                ..Default::default()
            };
            text.push_str(visible);
            if let Some(last) = runs.last_mut()
                && last.bold == run.bold
                && last.italic == run.italic
                && last.strike == run.strike
                && last.link == run.link
                && last.code == run.code
                && last.muted == run.muted
                && last.syntax == run.syntax
            {
                last.text.push_str(visible);
            } else {
                runs.push(run);
            }
        }
        while code_blocks
            .next_if(|range| range.end <= line.start)
            .is_some()
        {}
        rows.push(MarkdownRow {
            code_block: code_blocks
                .peek()
                .is_some_and(|range| range.start <= line.end),
            source_runs: syntax_runs(source, line.clone(), tokens),
            source: source[line].into(),
            text: text.into(),
            heading,
            runs: model(runs),
        });
    }
    Ok(model(rows))
}

/// Reuse each row component so its native input owns the caret across edits.
pub fn sync_preview_rows(current: &ModelRc<MarkdownRow>, desired: &ModelRc<MarkdownRow>) -> bool {
    let Some(rows) = current.as_any().downcast_ref::<VecModel<MarkdownRow>>() else {
        return false;
    };
    for (index, row) in desired.iter().enumerate() {
        let Some(old) = rows.row_data(index) else {
            rows.push(row);
            continue;
        };
        if old.code_block != row.code_block
            || old.source != row.source
            || !old.source_runs.iter().eq(row.source_runs.iter())
            || old.heading != row.heading
            || !old.runs.iter().eq(row.runs.iter())
        {
            rows.set_row_data(index, row);
        }
    }
    while rows.row_count() > desired.row_count() {
        rows.remove(rows.row_count() - 1);
    }
    true
}

pub fn edit_line(
    replica: &mut Replica,
    id: &str,
    source: &str,
    index: i32,
    value: &str,
) -> Result<()> {
    let index = usize::try_from(index)?;
    let mut last_ending = "\n";
    let (range, ending) = physical_lines(source)
        .enumerate()
        .find_map(|(row, (range, ending))| {
            if row == index {
                Some((
                    range,
                    if ending.is_empty() {
                        last_ending
                    } else {
                        ending
                    },
                ))
            } else {
                last_ending = ending;
                None
            }
        })
        .ok_or(arx_i18n::tr!("Markdown line unavailable"))?;
    let value = value
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', ending);
    let (change, insert) = changed_range(&source[range.clone()], &value);
    edit_range(
        replica,
        id,
        source,
        range.start + change.start..range.start + change.end,
        insert,
    )
}

/// Translate the native input's caret to a line-relative byte position after a multiline edit.
pub fn markdown_caret(value: &str, offset: i32) -> MarkdownCaret {
    let offset = usize::try_from(offset).unwrap_or_default().min(value.len());
    for (line, (range, ending)) in physical_lines(value).enumerate() {
        if offset < range.end + ending.len() || ending.is_empty() {
            return MarkdownCaret {
                line: i32::try_from(line).unwrap_or(i32::MAX),
                offset: i32::try_from(offset.min(range.end) - range.start).unwrap_or(i32::MAX),
            };
        }
    }
    MarkdownCaret::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_fragments_keep_programming_ligatures_together() {
        for operator in ["->", "=>", "!=", "!==", "<=>", "//"] {
            assert_eq!(
                run_breaks(operator, true).collect::<Vec<_>>(),
                [operator.len()]
            );
        }
        let text = "ёж -> имя";
        assert!(run_breaks(text, true).any(|end| end == "ёж ".len()));
        assert!(run_breaks("", true).all(|end| end == 0));
    }

    #[test]
    fn long_line_styles_do_not_bleed_into_adjacent_runs() -> Result<()> {
        let text = "**a** b *c* d ~~e~~ f ".repeat(4096);
        let rows = preview_rows(&text)?;
        assert_eq!(rows.row_count(), 1);
        let row = rows.row_data(0).unwrap();
        assert_eq!(row.text, "a b c d e f ".repeat(4096));
        assert_eq!(row.runs.row_count(), 6 * 4096);
        for offset in [0, row.runs.row_count() - 6] {
            assert!(row.runs.row_data(offset).unwrap().bold);
            assert!(!row.runs.row_data(offset + 1).unwrap().bold);
            assert!(row.runs.row_data(offset + 2).unwrap().italic);
            assert!(!row.runs.row_data(offset + 3).unwrap().italic);
            assert!(row.runs.row_data(offset + 4).unwrap().strike);
            assert!(!row.runs.row_data(offset + 5).unwrap().strike);
        }
        Ok(())
    }

    #[test]
    fn markdown_rows_read_fence_context_and_preserve_mixed_line_endings() -> Result<()> {
        let source = "# Заголовок\r\n**жирный**\n```\r\n*код*\r```\n";
        let rows = preview_rows(source)?;
        assert_eq!(rows.row_count(), 6);
        assert_eq!(rows.row_data(0).unwrap().heading, 1);
        assert!(rows.row_data(1).unwrap().runs.row_data(0).unwrap().bold);
        let code = rows.row_data(3).unwrap();
        assert_eq!(code.text, "*код*");
        assert!(code.code_block);
        assert!(!rows.row_data(1).unwrap().code_block);
        assert!(!rows.row_data(5).unwrap().code_block);
        assert!(code.runs.row_data(0).unwrap().code);
        assert!(rows.row_data(5).unwrap().source.is_empty());

        let mut replica = Replica::new();
        let id = replica.create("notes.md", source.as_bytes())?;
        edit_line(&mut replica, &id, source, 0, "# Заголовок\nвторая")?;
        assert_eq!(
            replica.read_source(TextSource::File(&id))?,
            "# Заголовок\r\nвторая\r\n**жирный**\n```\r\n*код*\r```\n"
        );
        assert!(edit_line(&mut replica, &id, source, 0, "stale").is_err());
        Ok(())
    }

    #[test]
    fn concurrent_fence_removal_and_json_edit_survive_undo() -> Result<()> {
        let initial = "~~~json\r\n{\"ключ\":1}\r\n~~~\r\n\r\n**после**";
        let mut left = Replica::new();
        let id = left.create("nested.md", initial.as_bytes())?;
        let mut right = Replica::load(&left.save())?;
        edit_line(&mut left, &id, initial, 2, "")?;
        edit_line(&mut right, &id, initial, 1, "{\"ключ\":42}")?;
        left.merge(&mut right)?;
        let read = |r: &Replica| r.read_source(TextSource::File(&id));
        let merged = read(&left)?;
        assert_eq!(
            merged,
            initial.replace(":1", ":42").replace("\n~~~\r", "\n\r")
        );
        let rows = preview_rows(&merged)?;
        assert_eq!(rows.row_data(4).unwrap().text, "**после**");
        assert!(left.undo_local_for(&id)?);
        let restored = read(&left)?;
        assert_eq!(restored, initial.replace(":1", ":42"));
        let rows = preview_rows(&restored)?;
        assert_eq!(rows.row_data(4).unwrap().text, "после");
        let roles =
            |runs: ModelRc<InlineRun>| runs.iter().map(|r| (r.text, r.syntax)).collect::<Vec<_>>();
        assert_eq!(
            roles(rows.row_data(1).unwrap().runs),
            roles(source_runs("json", "{\"ключ\":42}"))
        );
        Ok(())
    }

    #[test]
    fn concurrent_edits_to_one_line_keep_each_small_splice() -> Result<()> {
        let source = "Первая\r\nabc def\nПоследняя";
        let mut left = Replica::new();
        let id = left.create("notes.md", source.as_bytes())?;
        let mut right = Replica::load(&left.save())?;
        edit_line(&mut left, &id, source, 1, "Xabc def")?;
        edit_line(&mut right, &id, source, 1, "abc defY")?;
        left.merge(&mut right)?;
        assert_eq!(
            left.read_source(TextSource::File(&id))?,
            "Первая\r\nXabc defY\nПоследняя"
        );
        assert_eq!(
            markdown_caret("abc\r\nёж\nx", 7),
            MarkdownCaret { line: 1, offset: 2 }
        );
        assert_eq!(
            markdown_caret("abc\n", 4),
            MarkdownCaret { line: 1, offset: 0 }
        );
        Ok(())
    }
}
