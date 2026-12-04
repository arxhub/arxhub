use crate::{
    BlockRow, NoteTableCell, NoteTableLink, NoteTableRow, ParagraphPart, Result, model, shared,
};
use arx_collaboration::NoteBlock;
use serde_json::Value;
use std::collections::BTreeMap;

pub fn basic_table_cell(raw: &Value) -> bool {
    matches!(raw["type"].as_str(), Some("table_header" | "table_cell"))
        && ["rowspan", "colspan"].iter().all(|key| {
            raw["attrs"]
                .get(key)
                .is_none_or(|value| value == 1 || value.is_null())
        })
}

pub struct Structure<'a> {
    blocks: BTreeMap<&'a [usize], &'a NoteBlock>,
}

impl<'a> Structure<'a> {
    pub fn new(blocks: &'a [NoteBlock]) -> Self {
        Self {
            blocks: blocks.iter().map(|b| (b.path.as_slice(), b)).collect(),
        }
    }

    fn at(&self, path: &[usize]) -> Option<&'a NoteBlock> {
        self.blocks.get(path).copied()
    }

    /// Blocks on the page and directly inside its columns can move between those surfaces.
    pub fn drag_scope(&self, path: &[usize]) -> &str {
        path.split_last()
            .and_then(|(_, parent)| self.at(parent))
            .filter(|parent| parent.kind != "column")
            .map_or("", |parent| &parent.id)
    }

    pub fn inside_collapsed(
        &self,
        block: &NoteBlock,
        ids: &std::collections::BTreeSet<String>,
    ) -> bool {
        (1..block.path.len()).any(|n| {
            self.at(&block.path[..n])
                .is_some_and(|p| p.kind == "section" && ids.contains(&p.id))
        })
    }

    pub fn hidden(&self, block: &NoteBlock) -> bool {
        matches!(
            block.kind.as_str(),
            "bullet_list"
                | "ordered_list"
                | "task_list"
                | "list_item"
                | "task_item"
                | "blockquote"
                | "callout"
                | "columns"
                | "column"
        ) || (1..block.path.len()).any(|n| {
            self.at(&block.path[..n]).is_some_and(|p| {
                !matches!(
                    p.kind.as_str(),
                    "section"
                        | "columns"
                        | "column"
                        | "blockquote"
                        | "callout"
                        | "bullet_list"
                        | "ordered_list"
                        | "task_list"
                        | "list_item"
                        | "task_item"
                )
            })
        })
    }

    pub fn decorate(&self, note: &str, block: &NoteBlock, row: &mut BlockRow) {
        let path = &block.path;
        let mut depth = 0;
        let mut handle_path = path.as_slice();
        for n in 1..path.len() {
            // shortcut: nested column groups stack within the outer lane until nested horizontal editing is needed.
            if row.column_group.is_empty()
                && let Some(parent) = self.at(&path[..n]).filter(|p| p.kind == "columns")
            {
                row.column_group = parent.id.as_str().into();
                row.column_index = path[n] as i32;
                if let Some(column) = self.at(&path[..=n]) {
                    row.column_id = column.id.as_str().into();
                }
                row.column_weight = column_weight(&parent.raw, path[n]);
            }
            if let Some(parent) = self.at(&path[..n])
                && matches!(parent.kind.as_str(), "blockquote" | "callout")
            {
                row.quote_depth += 1;
                if row.quote_id.is_empty() {
                    row.quote_id = parent.id.as_str().into();
                }
                row.callout |= parent.kind == "callout";
                if row.container_handle.is_empty() && path[n..].iter().all(|index| *index == 0) {
                    handle_path = &path[..n];
                    row.container_handle = serde_json::to_string(&(note, &parent.id))
                        .expect("string pair")
                        .into();
                }
            }
            if self.at(&path[..n]).is_some_and(|p| p.kind == "section") {
                row.section_depth += 1;
            }
            if self
                .at(&path[..n])
                .is_some_and(|p| matches!(p.kind.as_str(), "list_item" | "task_item"))
            {
                depth += 1;
            }
        }
        row.drag_scope = self.drag_scope(handle_path).into();
        row.indent = depth;
        if depth == 0 || path.last() != Some(&0) || path.len() < 3 {
            return;
        }
        let Some(item) = self.at(&path[..path.len() - 1]) else {
            return;
        };
        let Some(list) = self.at(&path[..path.len() - 2]) else {
            return;
        };
        if row.container_handle.is_empty()
            && matches!(item.kind.as_str(), "task_item" | "list_item")
        {
            row.container_handle = serde_json::to_string(&(note, &item.id))
                .expect("string pair")
                .into();
            row.drag_scope = list.id.as_str().into();
        }
        if item.kind == "task_item" {
            row.task_block = serde_json::to_string(&(note, &item.id))
                .expect("string pair")
                .into();
            row.task = if item.raw["attrs"]["checked"].as_bool().unwrap_or(false) {
                2
            } else {
                1
            };
        } else if item.kind == "list_item" {
            row.marker = if list.kind == "ordered_list" {
                let start = list.raw["attrs"]["order"].as_u64().unwrap_or(1);
                format!("{}.", start.saturating_add(path[path.len() - 2] as u64)).into()
            } else {
                "•".into()
            };
        }
    }

    pub fn table(&self, note: &str, table: &NoteBlock) -> Result<BlockRow> {
        let mut fallback_links = Vec::new();
        let mut target_ids = Vec::new();
        self.collect_table_content(
            note,
            &mut table.path.clone(),
            &mut target_ids,
            &mut fallback_links,
        )?;
        let mut row = BlockRow {
            id: serde_json::to_string(&(note, &table.id))?.into(),
            kind: "table".into(),
            label: readable(&table.raw).into(),
            table_targets: model(target_ids),
            table_links: model(fallback_links),
            ..Default::default()
        };
        self.decorate(note, table, &mut row);
        let Some(raw_rows) = table.raw["content"].as_array() else {
            return Ok(row);
        };
        let Ok(layout) = arx_collaboration::NoteTableLayout::from_rows(raw_rows) else {
            return Ok(row);
        };
        row.table_full_width = table.raw["attrs"]["fullWidth"].as_bool().unwrap_or(false);
        row.table_columns = layout.width as i32;
        let mut rows = Vec::new();
        let mut path = table.path.clone();
        let depth = path.len();
        for (r, raw) in raw_rows.iter().enumerate() {
            let mut projected = Vec::new();
            for (c, raw) in raw["content"].as_array().into_iter().flatten().enumerate() {
                let area = layout.anchors[r][c];
                let header = raw["type"] == "table_header";
                path.truncate(depth);
                path.extend([r, c]);
                let Some(cell) = self.at(&path) else {
                    return Ok(row);
                };
                let mut links = Vec::new();
                self.collect_table_content(note, &mut path, &mut Vec::new(), &mut links)?;
                let mut paragraphs = Vec::new();
                if let Some(content) = raw["content"].as_array() {
                    for index in 0..content.len() {
                        path.push(index);
                        let paragraph = self
                            .at(&path)
                            .filter(|child| child.kind == "paragraph" && child.editable_text);
                        path.pop();
                        let Some(paragraph) = paragraph else {
                            paragraphs.clear();
                            break;
                        };
                        paragraphs.push(ParagraphPart {
                            id: serde_json::to_string(&(note, &paragraph.id))?.into(),
                            text: paragraph.text.as_str().into(),
                            runs: shared::inline_runs(&paragraph.raw),
                        });
                    }
                }
                projected.push(NoteTableCell {
                    id: serde_json::to_string(&(note, &cell.id))?.into(),
                    column: area.column as i32,
                    rowspan: area.rows as i32,
                    colspan: area.columns as i32,
                    text: if paragraphs.is_empty() {
                        readable(&cell.raw)
                    } else {
                        paragraphs
                            .iter()
                            .map(|p| p.text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                    .into(),
                    header,
                    align: raw["attrs"]["align"].as_str().unwrap_or("").into(),
                    paragraphs: model(paragraphs),
                    links: model(links),
                });
            }
            rows.push(NoteTableRow {
                cells: model(projected),
            });
        }
        if !rows.is_empty() {
            row.table_rows = model(rows);
            row.table_links = Default::default();
            row.label = Default::default();
        }
        Ok(row)
    }

    fn collect_table_content(
        &self,
        note: &str,
        path: &mut Vec<usize>,
        targets: &mut Vec<slint::SharedString>,
        links: &mut Vec<NoteTableLink>,
    ) -> Result<()> {
        let Some(block) = self.at(path) else {
            return Ok(());
        };
        targets.push(serde_json::to_string(&(note, &block.id))?.into());
        for (index, (label, _)) in document_links(&block.raw).enumerate() {
            links.push(NoteTableLink {
                id: serde_json::to_string(&(note, &block.id, index))?.into(),
                label: label.into(),
            });
        }
        if let Some(children) = block.raw["content"].as_array() {
            for index in 0..children.len() {
                path.push(index);
                self.collect_table_content(note, path, targets, links)?;
                path.pop();
            }
        }
        Ok(())
    }
}

/// Keep editable rows addressable by block ID while laying each consecutive column out together.
pub fn layout_columns(mut rows: Vec<BlockRow>) -> Vec<BlockRow> {
    for band in rows.chunk_by_mut(|left, right| left.column_group == right.column_group) {
        if band[0].column_group.is_empty() {
            continue;
        }
        let mut start = 0;
        let ranges = band
            .chunk_by(|a, b| a.column_index == b.column_index)
            .map(|column| {
                let count = column.len() as i32;
                let range = crate::ColumnRange {
                    start,
                    count,
                    id: column[0].column_id.clone(),
                    weight: column[0].column_weight,
                };
                start += count;
                range
            })
            .collect();
        band[0].column_ranges = model(ranges);
    }
    rows
}

pub fn column_weight(group: &Value, index: usize) -> f32 {
    group["attrs"]["widths"][index]
        .as_f64()
        .map(|w| w as f32)
        .filter(|w| *w > 0. && *w <= 100.)
        .unwrap_or(1.)
}

pub fn column_sizes(
    columns: &[crate::ColumnRange],
    available: f32,
    minimum: f32,
) -> Vec<crate::ColumnSize> {
    let mut result = vec![crate::ColumnSize::default(); columns.len()];
    if columns.is_empty() || available <= 0. {
        return result;
    }
    let mut order: Vec<_> = (0..columns.len()).collect();
    order.sort_by(|&a, &b| columns[a].weight.total_cmp(&columns[b].weight));
    let mut space = available;
    let mut weight: f64 = columns.iter().map(|column| f64::from(column.weight)).sum();
    let minimum = minimum.min(available / columns.len() as f32);
    for i in order {
        let w = f64::from(columns[i].weight);
        let width = ((f64::from(space) * w / weight) as f32).clamp(minimum.min(space), space);
        result[i].width = width;
        space = (space - width).max(0.);
        weight -= w;
    }
    let mut end = 0.;
    for column in &mut result {
        end += column.width;
        column.end = end;
    }
    result
}

pub fn document_links(block: &Value) -> impl Iterator<Item = (&str, &str)> {
    block["content"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|node| {
            node["marks"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(move |mark| {
                    let href = mark["attrs"]["href"].as_str()?.strip_prefix('/')?;
                    Some((node["text"].as_str().unwrap_or(href), href))
                })
        })
}

pub(crate) fn readable(node: &Value) -> String {
    if let Some(text) = node["text"].as_str() {
        return text.to_owned();
    }
    if let Some(children) = node["content"].as_array() {
        let separator = if matches!(node["type"].as_str(), Some("paragraph" | "heading")) {
            ""
        } else {
            "\n"
        };
        let text = children
            .iter()
            .map(readable)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(separator);
        if !text.is_empty() {
            return text;
        }
    }
    match node["type"].as_str() {
        Some("spreadsheet_embed") => {
            let attrs = &node["attrs"];
            [
                attrs["path"].as_str(),
                attrs["sheet"].as_str(),
                attrs["range"].as_str(),
            ]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
        }
        Some("hard_break") => "\n".to_owned(),
        Some("paragraph" | "heading" | "table_cell" | "table_header" | "table_row") => {
            String::new()
        }
        other => node["attrs"]["label"]
            .as_str()
            .or(other)
            .unwrap_or_default()
            .to_owned(),
    }
}

pub fn table_for_target<'a>(blocks: &'a [BlockRow], target: &str) -> Option<&'a BlockRow> {
    use slint::Model;
    if target.is_empty() {
        return None;
    }
    blocks
        .iter()
        .find(|block| block.table_targets.iter().any(|id| id == target))
}

pub fn sync_table(old: &slint::ModelRc<NoteTableRow>, new: &slint::ModelRc<NoteTableRow>) -> bool {
    use slint::Model;
    old.row_count() == new.row_count()
        && old.iter().zip(new.iter()).all(|(a, b)| {
            a.cells.row_count() == b.cells.row_count()
                && a.cells.iter().zip(b.cells.iter()).enumerate().all(
                    |(index, (a_cell, mut b_cell))| {
                        if (
                            a_cell.id.as_str(),
                            a_cell.column,
                            a_cell.rowspan,
                            a_cell.colspan,
                            a_cell.header,
                            &a_cell.align,
                        ) != (
                            b_cell.id.as_str(),
                            b_cell.column,
                            b_cell.rowspan,
                            b_cell.colspan,
                            b_cell.header,
                            &b_cell.align,
                        ) {
                            return false;
                        }
                        if !sync_table_paragraphs(&a_cell.paragraphs, &b_cell.paragraphs) {
                            a.cells.set_row_data(index, b_cell);
                        } else if a_cell.text != b_cell.text
                            || !a_cell.links.iter().eq(b_cell.links.iter())
                        {
                            b_cell.paragraphs = a_cell.paragraphs;
                            a.cells.set_row_data(index, b_cell);
                        }
                        true
                    },
                )
        })
}

fn sync_table_paragraphs(
    old: &slint::ModelRc<ParagraphPart>,
    new: &slint::ModelRc<ParagraphPart>,
) -> bool {
    use slint::Model;
    old.row_count() == new.row_count()
        && old
            .iter()
            .zip(new.iter())
            .enumerate()
            .all(|(index, (a, b))| {
                if a.id != b.id {
                    return false;
                }
                if a.text != b.text || !a.runs.iter().eq(b.runs.iter()) {
                    old.set_row_data(index, b);
                }
                true
            })
}

#[cfg(test)]
mod tests {
    use super::*;
    use arx_collaboration::Replica;
    use serde_json::json;
    use slint::Model;

    #[test]
    fn narrow_columns_keep_a_minimum_and_share_remaining_space_by_weight() {
        let columns = [1., 82., 17.].map(|weight| crate::ColumnRange {
            weight,
            ..Default::default()
        });
        let sizes = column_sizes(&columns, 600., 96.);
        assert_eq!(sizes[0].width, 96.);
        assert_eq!(sizes[2].width, 96.);
        assert_eq!(sizes[1].width, 408.);
        assert_eq!(sizes[2].end, 600.);
    }

    #[test]
    fn native_grid_keeps_editable_paragraphs_and_shows_unknown_content_without_mutating_it()
    -> Result<()> {
        let source = json!({"version":1,"doc":{"type":"doc","content":[
            {"type":"table","content":[{"type":"table_row","content":[
                {"type":"table_cell","content":[
                    {"type":"paragraph","content":[{"type":"text","text":"One"}]},
                    {"type":"paragraph","content":[{"type":"text","text":"Two","marks":[{"type":"strong"},{"type":"link","attrs":{"href":"/Nested.arx#block=child"}}]}]}
                ]},
                {"type":"table_cell","content":[
                    {"type":"future_block","attrs":{"private_payload":{"kind":"kept"}},"content":[{"type":"paragraph","content":[{"type":"text","text":"Opaque child","marks":[{"type":"link","attrs":{"href":"/assets/report.bin.arxlfs"}}]}]}]}
                ]}
            ]}]}
        ]}});
        let mut replica = Replica::new();
        let id = replica.create("Test.arx", &serde_json::to_vec(&source)?)?;
        let before = replica.file(&id)?;
        let blocks = replica.note_blocks(&id)?;
        let structure = Structure::new(&blocks);
        let table = structure.table(&id, &blocks[0])?;
        assert_eq!(table.kind, "table");
        let row = table.table_rows.row_data(0).expect("row");
        let editable = row.cells.row_data(0).expect("editable cell");
        let second = editable.paragraphs.row_data(1).expect("second paragraph");
        assert_eq!(second.text, "Two");
        assert!(second.runs.row_data(0).expect("bold mark").bold);
        assert!(table_for_target(std::slice::from_ref(&table), &second.id).is_some());
        let link = editable.links.row_data(0).expect("document link");
        let paragraph = structure.at(&[0, 0, 0, 1]).expect("stable paragraph");
        let target = serde_json::to_string(&(&id, &paragraph.id, 0))?;
        assert_eq!(
            (link.label.as_str(), link.id.as_str()),
            ("Two", target.as_str())
        );
        let opaque = row.cells.row_data(1).expect("opaque cell");
        assert_eq!(opaque.paragraphs.row_count(), 0);
        assert_eq!(opaque.text, "Opaque child");
        let child = structure
            .at(&[0, 0, 1, 0, 0])
            .expect("stable nested paragraph");
        let anchor = serde_json::to_string(&(&id, &child.id))?;
        assert!(table_for_target(std::slice::from_ref(&table), &anchor).is_some());
        let link = opaque.links.row_data(0).expect("attachment link");
        let target = serde_json::to_string(&(&id, &child.id, 0))?;
        assert_eq!(
            (link.label.as_str(), link.id.as_str()),
            ("Opaque child", target.as_str())
        );
        assert_eq!(replica.file(&id)?, before);
        Ok(())
    }

    #[test]
    fn non_rectangular_table_keeps_readable_cells_and_document_links() -> Result<()> {
        let cell = json!({"type":"table_cell","content":[{"type":"paragraph","content":[
            {"type":"text","text":"Open child","marks":[{"type":"link","attrs":{"href":"/Nested.arx"}}]}
        ]}]});
        let source = json!({"version":1,"doc":{"type":"doc","content":[
            {"type":"table","content":[
                {"type":"table_row","content":[cell]},
                {"type":"table_row","content":[cell,{"type":"table_cell","content":[
                    {"type":"paragraph","content":[{"type":"text","text":"Extra cell"}]}
                ]}]}
            ]}
        ]}});
        let mut replica = Replica::new();
        let id = replica.create("Test.arx", &serde_json::to_vec(&source)?)?;
        let blocks = replica.note_blocks(&id)?;
        let structure = Structure::new(&blocks);
        let table = structure.table(&id, &blocks[0])?;
        assert_eq!(table.table_rows.row_count(), 0);
        assert!(table.label.contains("Extra cell"));
        assert_eq!(table.table_links.row_count(), 2);
        let paragraph = structure.at(&[0, 0, 0, 0]).expect("linked cell");
        let target = serde_json::to_string(&(&id, &paragraph.id, 0))?;
        let link = table.table_links.row_data(0).expect("fallback link");
        assert_eq!(
            (link.label.as_str(), link.id.as_str()),
            ("Open child", target.as_str())
        );
        Ok(())
    }
}
