use super::*;
use arx_collaboration::CellEdit;
use slint::{SharedString, Timer};
use std::cell::Cell;

pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    let ctrl = ui.global::<TableControls>();
    let sizes = Rc::new(RefCell::new(BTreeMap::new()));
    let pending = Rc::new(Cell::new(false));
    let measure = sizes.clone();
    let weak = ui.as_weak();
    ctrl.on_measure(move |table, id, width, height, ideal| {
        if width <= 0. || height <= 0. {
            return;
        }
        if measure
            .borrow_mut()
            .insert((table, id), (width, height, ideal))
            == Some((width, height, ideal))
        {
            return;
        }
        if pending.replace(true) {
            return;
        }
        let weak = weak.clone();
        let pending = pending.clone();
        Timer::single_shot(std::time::Duration::ZERO, move || {
            pending.set(false);
            if let Some(ui) = weak.upgrade() {
                let ctrl = ui.global::<TableControls>();
                ctrl.set_serial(ctrl.get_serial().wrapping_add(1));
            }
        });
    });
    let widths = sizes.clone();
    ctrl.on_column_ends(
        move |id, rows, columns, floor, available, step, stretch, _| {
            let mut widths_by_column = vec![floor; columns.max(0) as usize];
            let measured = widths.borrow();
            for row in rows.iter() {
                for cell in row.cells.iter() {
                    let start = cell.column as usize;
                    if let Some(span) =
                        widths_by_column.get_mut(start..start + cell.colspan as usize)
                        && !span.is_empty()
                        && let Some((_, _, ideal)) = measured.get(&(id.clone(), cell.id))
                    {
                        let extra =
                            ((ideal - span.iter().sum::<f32>()).max(0.) / span.len() as f32 / step)
                                .ceil()
                                * step;
                        for width in span {
                            *width += extra;
                        }
                    }
                }
            }
            let natural = widths_by_column.iter().sum::<f32>();
            let minimum = floor * columns as f32;
            let target = if stretch {
                available
            } else {
                available.min(natural)
            }
            .max(minimum);
            let mut end = 0.;
            model(
                widths_by_column
                    .into_iter()
                    .map(|width| {
                        end += if target < natural {
                            floor + (width - floor) * (target - minimum) / (natural - minimum)
                        } else {
                            width + (target - natural) / columns as f32
                        };
                        end
                    })
                    .collect(),
            )
        },
    );
    ctrl.on_layout(move |id, rows, floor, gap, _serial| {
        let mut heights = vec![floor; rows.row_count()];
        let sizes = sizes.borrow();
        for (r, row) in rows.iter().enumerate() {
            for cell in row.cells.iter() {
                let span = cell.rowspan.max(1) as usize;
                if let Some(slice) = heights.get_mut(r..r + span)
                    && let Some((_, needed, _)) = sizes.get(&(id.clone(), cell.id))
                {
                    let extra = (needed - slice.iter().sum::<f32>() - gap * (span - 1) as f32)
                        .max(0.)
                        / span as f32;
                    for h in slice {
                        *h += extra;
                    }
                }
            }
        }
        let mut y = gap;
        model(
            heights
                .into_iter()
                .map(|height| {
                    let top = y;
                    y += height + gap;
                    TableBand { top, height }
                })
                .collect(),
        )
    });
    let boxes = Rc::new(RefCell::new(BTreeMap::new()));
    let rects = boxes.clone();
    ctrl.on_bounds(move |file, target, x, y, w, h, menu| {
        rects
            .borrow_mut()
            .insert((file, target.id.clone()), (target, x, y, w, h, menu));
    });
    let win = ui.as_weak();
    ctrl.on_hit(move |file, x, y| {
        let Some(ui) = win.upgrade() else {
            return CellTarget::default();
        };
        let rects = boxes.borrow();
        let candidate = rects.iter().filter(|((f, _), (_, cx, cy, w, h, _))| {
            f == &file && x >= *cx && y >= *cy && x < cx + w && y < cy + h
        });
        for (_, (target, cx, cy, width, _, menu)) in candidate {
            if ui
                .get_vault_panels()
                .iter()
                .filter(|p| p.current.id == file)
                .any(|p| {
                    p.blocks.iter().any(|b| {
                        b.id == target.table
                            && b.table_rows
                                .iter()
                                .any(|row| row.cells.iter().any(|cell| cell.id == target.id))
                    })
                })
            {
                let ctrl = ui.global::<TableControls>();
                let mut hit = target.clone();
                hit.over_menu = ctrl.get_file() == file
                    && ctrl.get_tip().id == target.id
                    && x >= cx + width - menu
                    && y < cy + menu;
                return hit;
            }
        }
        CellTarget::default()
    });
    let win = ui.as_weak();
    ctrl.on_edit(move |file, a, b, action| {
        editors::update(&session, &win, |s, ui| {
            if !focus(s, ui, &file) || a.table != b.table || a.id.is_empty() {
                return Ok(false);
            }
            let Some(op) = cell_action(&action) else {
                return Ok(false);
            };
            let (space, note) = address(&file);
            let block = |encoded: &SharedString| editors::block_id(note, encoded);
            s.change_replica(space, |r| {
                Ok(
                    r.edit_table_cells(
                        note,
                        &block(&a.table)?,
                        &block(&a.id)?,
                        &block(&b.id)?,
                        op,
                    )?,
                )
            })?;
            ui.global::<TableControls>()
                .set_file(SharedString::default());
            s.refresh_documents(ui)?;
            s.sync_status(ui)?;
            Ok(true)
        })
    });
}

pub(super) fn cell_action(action: &str) -> Option<CellEdit> {
    Some(match action {
        "row-before" => CellEdit::RowBefore,
        "row-after" => CellEdit::RowAfter,
        "column-before" => CellEdit::ColumnBefore,
        "column-after" => CellEdit::ColumnAfter,
        "row-up" => CellEdit::RowUp,
        "row-down" => CellEdit::RowDown,
        "column-left" => CellEdit::ColumnLeft,
        "column-right" => CellEdit::ColumnRight,
        "delete-row" => CellEdit::DeleteRow,
        "delete-column" => CellEdit::DeleteColumn,
        "merge" => CellEdit::Merge,
        "split" => CellEdit::Split,
        _ => return None,
    })
}

pub(super) fn select_all_cells(ui: &MainWindow, file: &str) -> bool {
    let ctrl = ui.global::<TableControls>();
    if ctrl.get_file() != file {
        return false;
    }
    let current = ctrl.get_tip().table;
    let Some(table) = ui
        .get_vault_panels()
        .iter()
        .filter(|p| p.current.id == file)
        .flat_map(|p| p.blocks.iter().collect::<Vec<_>>())
        .find(|b| b.id == current)
    else {
        return false;
    };
    let mut anchor = None;
    let mut tip = None;
    let height = table.table_rows.row_count() as i32;
    for (r, row) in table.table_rows.iter().enumerate() {
        for cell in row.cells.iter() {
            let hit = CellTarget {
                table: current.clone(),
                id: cell.id,
                row: r as i32,
                column: cell.column,
                rows: cell.rowspan,
                columns: cell.colspan,
                over_menu: false,
            };
            if hit.row == 0 && hit.column == 0 {
                anchor = Some(hit.clone());
            }
            if hit.row + hit.rows == height && hit.column + hit.columns == table.table_columns {
                tip = Some(hit);
            }
        }
    }
    if let (Some(a), Some(b)) = (anchor, tip) {
        ctrl.set_anchor(a);
        ctrl.set_tip(b);
        ctrl.set_extending(false);
        return true;
    }
    false
}
