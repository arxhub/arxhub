use crate::{
    ActiveMarks, EditorControls, InlineRun, MainWindow, MarkBox, MarkFragment, ParagraphPart, model,
};
use slint::private_unstable_api::re_exports::{
    LogicalRect, TextCursorAffinity, TextInput, WindowInner,
};
use slint::{ComponentHandle, Model, ModelRc};

// Slint 1.18 exposes character positions through its renderer. Use the same shaped lines
// as its TextInput so pointer selection, the caret and IME keep their native coordinates.
pub(super) fn wire(ui: &MainWindow) {
    let weak = ui.as_weak();
    ui.global::<EditorControls>()
        .on_focused_caret_bottom(move || {
            weak.upgrade()
                .and_then(|ui| focused_caret_bottom(&ui))
                .unwrap_or_default()
        });
    let weak = ui.as_weak();
    ui.global::<EditorControls>().on_active_marks(move |parts| {
        weak.upgrade()
            .map(|ui| active_marks(&ui, &parts, None))
            .unwrap_or_default()
    });
    let weak = ui.as_weak();
    ui.global::<EditorControls>()
        .on_source_marks(move |parts, viewport| {
            weak.upgrade()
                .map(|ui| active_marks(&ui, &parts, Some(viewport)))
                .unwrap_or_default()
        });
}

fn focused_caret_bottom(ui: &MainWindow) -> Option<f32> {
    let win = WindowInner::from_pub(ui.window());
    let item = win.focus_item.borrow().upgrade()?;
    let field = item.downcast::<TextInput>()?;
    let field = field.as_pin_ref();
    let rect = win
        .window_adapter()
        .renderer()
        .text_input_cursor_rect_for_byte_offset(
            field,
            &item,
            field.cursor_position(&field.text()),
            field.cursor_position_affinity(),
        );
    Some(item.map_to_window(Default::default()).y + rect.max_y())
}

fn bounds(rect: LogicalRect) -> MarkBox {
    MarkBox {
        x: rect.origin.x,
        y: rect.origin.y,
        width: rect.size.width,
        height: rect.size.height,
    }
}

fn active_marks(
    ui: &MainWindow,
    parts: &ModelRc<ParagraphPart>,
    viewport: Option<MarkBox>,
) -> ActiveMarks {
    if !parts
        .iter()
        .any(|part| part.runs.iter().any(|run| has_mark(&run)))
    {
        return ActiveMarks::default();
    }
    let win = WindowInner::from_pub(ui.window());
    let Some(item) = win.focus_item.borrow().upgrade() else {
        return ActiveMarks::default();
    };
    let Some(field) = item.downcast::<TextInput>() else {
        return ActiveMarks::default();
    };
    let field = field.as_pin_ref();
    let value = field.text();
    let adapter = win.window_adapter();
    let origin = item.map_to_window(Default::default());
    let visible = viewport
        .as_ref()
        .map(|v| {
            let offset = |x, y| {
                adapter
                    .renderer()
                    .text_input_byte_offset_for_position(
                        field,
                        &item,
                        [x - origin.x, y - origin.y].into(),
                    )
                    .0
            };
            offset(v.x, v.y)..offset(v.x + v.width, v.y + v.height)
        })
        .unwrap_or(0..value.len());
    let rect = |offset, affinity| {
        let mut r = adapter
            .renderer()
            .text_input_cursor_rect_for_byte_offset(field, &item, offset, affinity);
        if let Some(v) = &viewport {
            r.origin.x += origin.x - v.x;
            r.origin.y += origin.y - v.y;
        }
        r
    };
    let visual = field.visual_representation();
    // Leave the native composition underline and candidate untouched, and move the
    // following document spans to their coordinates in the composed text.
    let composition = visual.preedit_range;
    let selection = if composition.is_empty() {
        visual.selection_range
    } else {
        composition.start..composition.start
    };
    // A caret inside an operator does not divide the glyph shaping range.
    let selection = if selection.is_empty() && composition.is_empty() {
        0..0
    } else {
        selection
    };
    let mut fragments = Vec::new();
    let mut base = 0;
    for part in parts.iter() {
        if value.get(base..base + part.text.len()) != Some(part.text.as_str()) {
            return ActiveMarks::default();
        }
        let (first, offset) = part
            .runs
            .as_any()
            .downcast_ref::<crate::text_editors::SyntaxRuns>()
            .map_or((0, 0), |runs| {
                runs.first_visible(visible.start.saturating_sub(base))
            });
        let mut start = base + offset;
        for row in first..part.runs.row_count() {
            if start >= visible.end {
                break;
            }
            let Some(run) = part.runs.row_data(row) else {
                break;
            };
            let end = start + run.text.len();
            if value.get(start..end) != Some(run.text.as_str()) {
                return ActiveMarks::default();
            }
            if has_mark(&run)
                && start < visible.end
                && visible.start < end
                && (viewport.is_none() || run.syntax != crate::SyntaxRole::Plain)
            {
                let start = start.max(visible.start);
                let end = end.min(visible.end);
                let before_selection = start..end.min(selection.start);
                let selected = start.max(selection.start)..end.min(selection.end);
                let after_selection = start.max(selection.end)..end;
                for (range, selected, shift) in [
                    (before_selection, false, 0),
                    (selected, true, 0),
                    (after_selection, false, composition.len()),
                ] {
                    let Some(word_range) = value.get(range.clone()) else {
                        continue;
                    };
                    let mut from = range.start + shift;
                    for len in crate::text_editors::run_breaks(word_range, run.code) {
                        let to = range.start + shift + len;
                        add_fragment(
                            &visual.text,
                            from,
                            to,
                            &run,
                            selected,
                            &rect,
                            &mut fragments,
                        );
                        from = to;
                    }
                }
            }
            start = end;
        }
        base += part.text.len() + 1;
    }
    let caret = visual
        .cursor_position
        .map(|pos| bounds(rect(pos, visual.cursor_affinity)))
        .unwrap_or_default();
    ActiveMarks {
        fragments: model(fragments),
        caret,
        caret_color: visual.cursor_color,
    }
}

fn has_mark(run: &InlineRun) -> bool {
    run.bold
        || run.italic
        || run.highlight
        || run.strike
        || run.underline
        || run.code
        || run.link
        || run.muted
}

fn add_fragment(
    value: &str,
    from: usize,
    mut to: usize,
    run: &InlineRun,
    selected: bool,
    rect: &impl Fn(usize, TextCursorAffinity) -> LogicalRect,
    fragments: &mut Vec<MarkFragment>,
) {
    // A hard break belongs to neither of the visible line boxes.
    if from >= to {
        return;
    }
    if value[from..to].ends_with('\n') {
        to -= 1;
    }
    if from >= to {
        return;
    }
    let first = rect(from, TextCursorAffinity::NextCharacter);
    let last = rect(to, TextCursorAffinity::PreviousCharacter);
    if first.origin.y != last.origin.y {
        // An unbroken word can wrap on a narrow panel. Split only at actual UTF-8 boundaries.
        let pivot = from + (to - from) / 2;
        let mut mid = value.floor_char_boundary(pivot);
        if mid == from {
            mid = value.ceil_char_boundary(pivot);
        }
        if from < mid && mid < to {
            add_fragment(value, from, mid, run, selected, rect, fragments);
            add_fragment(value, mid, to, run, selected, rect, fragments);
        }
        return;
    }
    let width = (last.origin.x - first.origin.x).abs();
    if width > 0. {
        fragments.push(MarkFragment {
            selected,
            bounds: MarkBox {
                x: first.origin.x.min(last.origin.x),
                width,
                ..bounds(first)
            },
            run: InlineRun {
                text: value[from..to].into(),
                ..run.clone()
            },
        });
    }
}
