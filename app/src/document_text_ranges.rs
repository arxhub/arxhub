use super::*;
use crate::{BlockRangeFocus, FormatStyle, ParagraphCaret, ParagraphPart};
use arx_collaboration::{BlockSelection, BlockTextRange, TextBuffer, changed_range};
use std::ops::Range;

pub(in crate::documents) fn paragraph_groups(rows: Vec<BlockRow>) -> Vec<BlockRow> {
    let mut result = Vec::new();
    let mut rows = rows.into_iter().peekable();
    while let Some(mut row) = rows.next() {
        if row.paragraph_position > 0 {
            let part = |row: &BlockRow| ParagraphPart {
                id: row.id.clone(),
                text: row
                    .rows
                    .row_data(0)
                    .and_then(|row| row.fields.row_data(0))
                    .map(|field| field.value)
                    .unwrap_or_default(),
                runs: row.runs.clone(),
            };
            let mut last_position = row.paragraph_position;
            let mut parts = vec![part(&row)];
            while rows
                .peek()
                .is_some_and(|next| next.paragraph_position == last_position + 1)
            {
                let next = rows.next().expect("peeked adjacent paragraph");
                last_position = next.paragraph_position;
                parts.push(part(&next));
            }
            row.paragraph_text = joined(&parts).into();
            row.paragraph_formatted = parts.iter().any(|part| part.runs.row_count() > 0);
            row.paragraphs = model(parts);
        }
        result.push(row);
    }
    result
}

/// Stable prefix/suffix rows keep their native input when block structure changes.
pub(in crate::documents) fn sync_note_rows(
    current: &ModelRc<BlockRow>,
    desired: &ModelRc<BlockRow>,
) -> bool {
    if shared::sync_block_rows(current, desired) {
        return true;
    }
    let Some(rows) = current.as_any().downcast_ref::<VecModel<BlockRow>>() else {
        return false;
    };
    let old_len = rows.row_count();
    let new_len = desired.row_count();
    let same = |old, new| {
        rows.row_data(old)
            .zip(desired.row_data(new))
            .is_some_and(|(old, new)| old.id == new.id && old.kind == new.kind)
    };
    let prefix = (0..old_len.min(new_len))
        .take_while(|&i| same(i, i))
        .count();
    let suffix = (0..old_len.min(new_len) - prefix)
        .take_while(|i| same(old_len - 1 - i, new_len - 1 - i))
        .count();
    for i in (prefix..old_len - suffix).rev() {
        rows.remove(i);
    }
    for i in prefix..new_len - suffix {
        rows.insert(i, desired.row_data(i).expect("new row"));
    }
    for i in (0..prefix).chain(new_len - suffix..new_len) {
        let next = desired.row_data(i).expect("preserved row");
        if rows.row_data(i).as_ref() != Some(&next) {
            rows.set_row_data(i, next);
        }
    }
    true
}

pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    let controls = ui.global::<EditorControls>();
    controls
        .on_selection_style(|parts, anchor, cursor| selection_style(parts.iter(), anchor, cursor));
    controls.on_paragraph_caret(|parts, cursor| position(parts.iter(), cursor).unwrap_or_default());
    controls.on_paragraph_base(|parts, id| {
        positions(parts.iter())
            .find(|(_, part)| part.id == id)
            .and_then(|(base, _)| i32::try_from(base).ok())
            .unwrap_or(-1)
    });
    let state = session.clone();
    let window = ui.as_weak();
    controls.on_note_history(move |file, redo| {
        update(&state, &window, |s, ui| {
            s.documents.live_history = None;
            history(s, ui, &file, redo)?;
            Ok(true)
        })
    });
    let state = session.clone();
    let window = ui.as_weak();
    controls.on_edit_paragraphs(move |file, parts, value, cursor, backwards| {
        update(&state, &window, |s, ui| {
            let parts = parts.iter().collect::<Vec<_>>();
            let before = joined(&parts);
            if before == value.as_str() {
                return Ok(position(parts.into_iter(), cursor).unwrap_or_default());
            }
            let (range, insert) = replacement(&before, &value, cursor);
            apply(
                s,
                ui,
                &file,
                &parts,
                range,
                GroupEdit::Replace(insert),
                backwards,
            )
        })
    });
    let window = ui.as_weak();
    controls.on_paragraph_range_key(move |file, parts, anchor, cursor, action| {
        update(&session, &window, |s, ui| {
            let Ok(a) = usize::try_from(anchor) else {
                return Ok(false);
            };
            let Ok(c) = usize::try_from(cursor) else {
                return Ok(false);
            };
            let action = match action.as_str() {
                "indent" => GroupEdit::Replace("\t"),
                "delete" => GroupEdit::Replace(""),
                "enter" => GroupEdit::Split,
                "strong" | "em" | "underline" | "strike" | "code" | "highlight" | "inline_math" => {
                    GroupEdit::Mark(action.as_str())
                }
                link if link.starts_with("link:") => GroupEdit::Mark(link),
                _ => return Ok(false),
            };
            let parts = parts.iter().collect::<Vec<_>>();
            let result = apply(s, ui, &file, &parts, a.min(c)..a.max(c), action, a > c)?;
            Ok(!result.block.is_empty())
        })
    });
}

#[derive(Clone, Copy)]
enum GroupEdit<'a> {
    Replace(&'a str),
    Split,
    Mark(&'a str),
}

pub(in crate::documents) type SelectionDirection = (String, String, usize, String, usize);

fn apply(
    s: &mut Session,
    ui: &MainWindow,
    file: &str,
    parts: &[ParagraphPart],
    range: Range<usize>,
    action: GroupEdit<'_>,
    backwards: bool,
) -> Result<ParagraphCaret> {
    if !focus(s, ui, file) {
        return Ok(ParagraphCaret::default());
    }
    let (space, note) = address(file);
    let location = |offset| {
        position(parts.iter().cloned(), i32::try_from(offset).unwrap_or(-1))
            .ok_or(arx_i18n::tr!("Invalid paragraph range"))
    };
    let first = location(range.start)?;
    let last = location(range.end)?;
    let a = block_id(note, &first.block)?;
    let b = block_id(note, &last.block)?;
    let start = first.value[..first.offset as usize].chars().count();
    let end = last.value[..last.offset as usize].chars().count();
    let (block, text, offset) = s.change_replica(space, |replica| {
        let live = replica.note_blocks(note)?;
        let first = parts
            .first()
            .ok_or(arx_i18n::tr!("Empty paragraph group"))?;
        let first_id = block_id(note, &first.id)?;
        let start_index = live
            .iter()
            .position(|row| row.id == first_id)
            .ok_or(arx_i18n::tr!("Paragraph unavailable"))?;
        for (offset, part) in parts.iter().enumerate() {
            let id = block_id(note, &part.id)?;
            if !live.get(start_index + offset).is_some_and(|block| {
                block.kind == "paragraph" && block.id == id && part.text == block.text
            }) {
                return Err(arx_i18n::tr!("Note text changed. Retry the edit").into());
            }
        }
        let result = match action {
            GroupEdit::Replace(insert) => {
                replica.replace_block_range(note, &a, start, &b, end, insert)?
            }
            GroupEdit::Split => replica.split_block_range(note, &a, start, &b, end)?,
            GroupEdit::Mark(action) => {
                let (mark, enabled) = if let Some(href) = action.strip_prefix("link:") {
                    let href = href.trim();
                    (
                        serde_json::json!({"type":"link","attrs":{"href":href}}),
                        !href.is_empty(),
                    )
                } else {
                    let selected = live.iter().skip_while(|row| row.id != a);
                    let mut marked = true;
                    for row in selected {
                        let from = if row.id == a { start } else { 0 };
                        let to = if row.id == b {
                            end
                        } else {
                            row.text.chars().count()
                        };
                        if from < to {
                            marked &= fully_marked(&row.raw, action, from, to);
                        }
                        if row.id == b {
                            break;
                        }
                    }
                    (serde_json::json!({"type":action}), !marked)
                };
                replica.format_block_range(
                    note,
                    BlockTextRange {
                        first: a.clone(),
                        start,
                        last: b.clone(),
                        end,
                    },
                    mark,
                    enabled,
                )?
            }
        };
        let Some(BlockSelection::Text { block, end, .. }) = result.selection else {
            return Err(arx_i18n::tr!("Caret unavailable").into());
        };
        let target = replica
            .open_note_block(note, &block)?
            .ok_or(arx_i18n::tr!("Paragraph unavailable"))?;
        let offset = byte(&target.text, end)?;
        Ok((block, target.text, offset))
    })?;
    let block: SharedString = serde_json::to_string(&(note, block))?.into();
    if a != b {
        let key = (file.to_owned(), a.clone(), start, b.clone(), end);
        let history = &mut s.documents.selection_directions;
        history.retain(|(previous, _)| previous != &key);
        history.push_back((key, backwards));
        if history.len() > 100 {
            history.pop_front();
        }
    }
    s.refresh_documents(ui)?;
    s.sync_status(ui)?;
    if matches!(action, GroupEdit::Mark(_)) {
        let (anchor, cursor) = if backwards {
            (last, first)
        } else {
            (first, last)
        };
        restore_range(
            ui,
            BlockRangeFocus {
                file: file.into(),
                anchor_block: anchor.block,
                anchor: anchor.offset,
                cursor_block: cursor.block,
                cursor: cursor.offset,
            },
        );
    } else if a != b || matches!(action, GroupEdit::Split) {
        restore_focus(
            ui,
            crate::BlockFocus {
                file: file.into(),
                block: block.clone(),
                anchor: offset,
                cursor: offset,
            },
        );
    }
    Ok(ParagraphCaret {
        block,
        value: text.into(),
        offset,
        base: 0,
    })
}

pub(in crate::documents) fn history(
    s: &mut Session,
    ui: &MainWindow,
    file: &str,
    redo: bool,
) -> Result<()> {
    let source = s
        .documents
        .live_history
        .clone()
        .filter(|(host, _)| host == file);
    if !focus(s, ui, file) {
        return Ok(());
    }
    let (space, note) = address(file);
    if let Some((_, original)) = &source {
        s.change_replica(space, |r| {
            if redo {
                r.redo_local_for_with_range(original)?;
            } else {
                r.undo_local_for_with_range(original)?;
            }
            Ok(())
        })?;
        s.documents.live_history = source;
        s.refresh_documents(ui)?;
        return s.sync_status(ui);
    }
    let directions = std::mem::take(&mut s.documents.selection_directions);
    let focus_range = s.change_replica(space, |replica| {
        let (_, range) = if redo {
            replica.redo_local_for_with_range(note)?
        } else {
            replica.undo_local_for_with_range(note)?
        };
        let Some(range) = range else {
            return Ok(None);
        };
        let point = |id: &str, position| -> Result<_> {
            let block = replica
                .open_note_block(note, id)?
                .ok_or(arx_i18n::tr!("Paragraph unavailable"))?;
            Ok((
                serde_json::to_string(&(note, id))?.into(),
                byte(&block.text, position)?,
            ))
        };
        let key = (
            file.to_owned(),
            range.first.clone(),
            range.start,
            range.last.clone(),
            range.end,
        );
        let backwards = !redo
            && directions
                .iter()
                .rev()
                .find(|(saved, _)| saved == &key)
                .is_some_and(|(_, backwards)| *backwards);
        let (first, last) = (
            point(&range.first, range.start)?,
            point(&range.last, range.end)?,
        );
        let ((anchor_block, anchor), (cursor_block, cursor)) = if backwards {
            (last, first)
        } else {
            (first, last)
        };
        Ok(Some(BlockRangeFocus {
            file: file.into(),
            anchor_block,
            anchor,
            cursor_block,
            cursor,
        }))
    });
    s.documents.selection_directions = directions;
    let focus_range = focus_range?;
    s.refresh_documents(ui)?;
    s.sync_status(ui)?;
    if let Some(range) = focus_range {
        restore_range(ui, range);
    }
    Ok(())
}

pub(super) fn restore_range(ui: &MainWindow, range: BlockRangeFocus) {
    in_active_panel(ui, range.file.clone(), move |ui| {
        let controls = ui.global::<EditorControls>();
        controls.set_block_focus(Default::default());
        controls.set_range_focus(range);
        controls.set_focus_serial(controls.get_focus_serial().wrapping_add(1));
    });
}

fn joined(parts: &[ParagraphPart]) -> String {
    parts
        .iter()
        .map(|part| part.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn positions(
    parts: impl Iterator<Item = ParagraphPart>,
) -> impl Iterator<Item = (usize, ParagraphPart)> {
    parts.scan(0, |base, part| {
        let previous = *base;
        *base += part.text.len() + 1;
        Some((previous, part))
    })
}

// Slint selection offsets use UTF-8 bytes. The newline between two paragraphs has no style.
fn selection_style(
    parts: impl Iterator<Item = ParagraphPart>,
    anchor: i32,
    cursor: i32,
) -> FormatStyle {
    let start = anchor.min(cursor).max(0) as usize;
    let end = anchor.max(cursor).max(0) as usize;
    if start == end {
        return FormatStyle::default();
    }
    let mut style: Option<FormatStyle> = None;
    for (base, part) in positions(parts) {
        if base >= end {
            break;
        }
        if start >= base + part.text.len() || part.text.is_empty() {
            continue;
        }
        if part.runs.row_count() == 0 {
            return FormatStyle::default();
        }
        let mut offset = base;
        for run in part.runs.iter() {
            let from = offset;
            offset += run.text.len();
            if offset <= start || from >= end || from == offset {
                continue;
            }
            let common = style.get_or_insert(FormatStyle {
                bold: true,
                italic: true,
                underline: true,
                strike: true,
                code: true,
                link: true,
                highlight: true,
            });
            common.bold &= run.bold;
            common.italic &= run.italic;
            common.underline &= run.underline;
            common.strike &= run.strike;
            common.code &= run.code;
            common.link &= run.link;
            common.highlight &= run.highlight;
        }
    }
    style.unwrap_or_default()
}

fn position(parts: impl Iterator<Item = ParagraphPart>, offset: i32) -> Option<ParagraphCaret> {
    let offset = usize::try_from(offset).ok()?;
    let (base, part) = positions(parts)
        .find(|(base, part)| (*base..=*base + part.text.len()).contains(&offset))?;
    let local = offset - base;
    part.text.is_char_boundary(local).then_some(ParagraphCaret {
        block: part.id,
        value: part.text,
        offset: local as i32,
        base: base as i32,
    })
}

fn replacement<'a>(before: &str, after: &'a str, cursor: i32) -> (Range<usize>, &'a str) {
    let smallest = changed_range(before, after);
    // The caret disambiguates repeated text. During an IME update it can still point
    // at the end of the field; replacing that unchanged suffix would erase its marks.
    if let Ok(cursor) = usize::try_from(cursor)
        && let Some(suffix) = after.get(cursor..)
        && let Some(prefix) = before.strip_suffix(suffix)
        && TextBuffer::new(before).is_boundary(prefix.len())
    {
        let start = changed_range(prefix, &after[..cursor]).0.start;
        if prefix.len() - start == smallest.0.len() {
            return (start..prefix.len(), &after[start..cursor]);
        }
    }
    smallest
}

pub(super) fn byte(value: &str, index: usize) -> Result<i32> {
    value
        .char_indices()
        .map(|(index, _)| index)
        .chain([value.len()])
        .nth(index)
        .and_then(|index| i32::try_from(index).ok())
        .ok_or_else(|| arx_i18n::tr!("Invalid selection").into())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use slint::{
        LogicalPosition, LogicalSize,
        platform::{Key, PointerEventButton, WindowEvent, update_timers_and_animations},
    };

    #[test]
    fn composing_does_not_replace_the_unchanged_formatted_suffix() {
        let before = "У реки поворот направо и мост.";
        let after = "У реки повxорот направо и мост.";
        let at = "У реки пов".len();
        assert_eq!(
            replacement(before, after, after.len() as i32),
            (at..at, "x")
        );
        assert_eq!(replacement("ааа", "аааа", 2), (0..0, "а"));
    }

    #[test]
    fn selection_tools_show_only_marks_shared_by_the_whole_range() {
        let part = |runs: &[(&str, bool)]| ParagraphPart {
            text: runs
                .iter()
                .map(|(text, _)| *text)
                .collect::<String>()
                .into(),
            runs: model(
                runs.iter()
                    .map(|(text, bold)| crate::InlineRun {
                        text: (*text).into(),
                        bold: *bold,
                        italic: true,
                        ..Default::default()
                    })
                    .collect(),
            ),
            ..Default::default()
        };
        let parts = [part(&[("До", false), ("ма", true)]), part(&[("Да", true)])];
        let tail = selection_style(parts.clone().into_iter(), 13, 4);
        assert!(tail.bold && tail.italic);
        let all = selection_style(parts.clone().into_iter(), 0, i32::MAX);
        assert!(all.italic && !all.bold);
        assert_eq!(
            selection_style(parts.clone().into_iter(), 8, 9),
            FormatStyle::default()
        );
        assert_eq!(
            selection_style(parts.into_iter(), 5, 5),
            FormatStyle::default()
        );
    }

    #[test]
    fn edits_and_restores_cross_paragraph_selection_in_both_shells() -> Result<()> {
        crate::tests::headless()?;
        for mobile in [false, true] {
            let temp = tempfile::tempdir()?;
            let session = Rc::new(RefCell::new(Session::open(crate::storage::Store {
                dir: temp.path().into(),
            })?));
            let ui = MainWindow::new()?;
            ui.set_mobile(mobile);
            crate::wire_navigation(&ui, session.clone())?;
            crate::documents::wire(&ui, session.clone())?;
            ui.show()?;
            ui.window().set_size(if mobile {
                LogicalSize::new(390., 844.)
            } else {
                LogicalSize::new(1060., 740.)
            });
            ui.window()
                .dispatch_event(WindowEvent::WindowActiveChanged(true));
            let note = session.borrow().workspace.note_id.clone();
            let blocks = || {
                session
                    .borrow()
                    .workspace
                    .replica
                    .note_blocks(&note)
                    .unwrap()
            };
            let panel = ui
                .get_vault_panels()
                .row_data(0)
                .expect("initial note panel");
            ui.invoke_edit_vault_block(
                panel.current.id.clone(),
                panel.blocks.row_data(0).unwrap().id,
                "text".into(),
                "Первый".into(),
            );
            let click = |position| {
                let button = PointerEventButton::Left;
                ui.window()
                    .dispatch_event(WindowEvent::PointerPressed { position, button });
                ui.window()
                    .dispatch_event(WindowEvent::PointerReleased { position, button });
            };
            if mobile {
                click(LogicalPosition::new(130., 136.));
            }
            click(if mobile {
                LogicalPosition::new(75., 105.)
            } else {
                LogicalPosition::new(420., 192.)
            });
            let key = |text: SharedString| {
                ui.window()
                    .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                ui.window()
                    .dispatch_event(WindowEvent::KeyReleased { text });
                update_timers_and_animations();
            };
            let press = |key| {
                ui.window()
                    .dispatch_event(WindowEvent::KeyPressed { text: key })
            };
            let release = |key| {
                ui.window()
                    .dispatch_event(WindowEvent::KeyReleased { text: key })
            };
            key(Key::End.into());
            key(Key::Return.into());
            key("Второй".into());
            assert_eq!(blocks()[0].text, "Первый", "mobile={mobile}");
            assert_eq!(blocks()[1].text, "Второй", "mobile={mobile}");
            key(Key::Home.into());
            key(Key::RightArrow.into());
            key(Key::RightArrow.into());
            press(Key::Shift.into());
            for _ in 0..6 {
                key(Key::LeftArrow.into());
            }
            release(Key::Shift.into());
            key("X".into());
            assert_eq!(blocks()[0].text, "ПерXорой", "mobile={mobile}");
            assert_eq!(blocks()[1].kind, "spreadsheet_embed");
            press(Key::Control.into());
            key("z".into());
            release(Key::Control.into());
            assert_eq!(blocks()[0].text, "Первый");
            assert_eq!(blocks()[1].text, "Второй");
            key("Q".into());
            assert_eq!(
                blocks()[0].text,
                "ПерQорой",
                "Undo restored the range in mobile={mobile}"
            );

            let key_id = ui
                .get_vault_panels()
                .row_data(0)
                .expect("note panel")
                .current
                .id;
            let heading = serde_json::to_string(&(&note, &blocks()[0].id))?;
            ui.global::<EditorControls>().invoke_run_block_action(
                key_id,
                heading.into(),
                "to-heading".into(),
            );
            assert_eq!(blocks()[0].kind, "heading");
            click(if mobile {
                LogicalPosition::new(75., 105.)
            } else {
                LogicalPosition::new(402., 127.)
            });
            key(Key::End.into());
            key(Key::Return.into());
            key("body".into());
            assert_eq!(blocks()[1].kind, "paragraph");
            assert_eq!(blocks()[1].text, "body");
            key(Key::Home.into());
            key(Key::LeftArrow.into());
            key("H".into());
            assert_eq!(
                blocks()[0].text,
                "ПерQоройH",
                "Left returned to the heading in mobile={mobile}"
            );
            key(Key::RightArrow.into());
            key("P".into());
            assert_eq!(
                blocks()[1].text,
                "Pbody",
                "Right returned to the paragraph in mobile={mobile}"
            );
        }
        Ok(())
    }
}
