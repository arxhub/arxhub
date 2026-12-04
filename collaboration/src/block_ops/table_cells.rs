use super::*;
use crate::{CellArea, CellEdit, NoteTableLayout};

#[derive(Default)]
struct Grid {
    rows: Vec<String>,
    cells: Vec<Vec<String>>,
    new_cells: BTreeMap<String, String>,
}

pub(super) fn table_width(tree: &Tree, table: &str) -> Result<usize> {
    Ok(Grid::new(tree, table)?.cells[0].len())
}

impl Grid {
    fn new(tree: &Tree, table: &str) -> Result<Self> {
        if tree.kind(table)? != "table" {
            return Err(Error::invalid(arx_i18n::tr!("Table not found")));
        }
        let rows = tree
            .children(table)?
            .ok_or_else(|| Error::invalid(arx_i18n::tr!("Table rows unavailable")))?
            .into_iter()
            .map(str::to_owned)
            .collect();
        let mut grid = Self {
            rows,
            ..Self::default()
        };
        let mut anchors = Vec::new();
        let mut raw = Vec::new();
        for row in &grid.rows {
            let ids = tree
                .children(row)?
                .ok_or_else(|| Error::invalid(arx_i18n::tr!("Cells unavailable")))?;
            let bodies = ids
                .iter()
                .map(|id| Ok(tree.live(id)?.body.raw.clone()))
                .collect::<Result<Vec<_>>>()?;
            raw.push(json!({"type":tree.kind(row)?,"content":bodies}));
            anchors.push(ids);
        }
        let layout = NoteTableLayout::from_rows(&raw)?;
        grid.cells = vec![vec![String::new(); layout.width]; grid.rows.len()];
        for (ids, areas) in anchors.iter().zip(layout.anchors) {
            for (&id, area) in ids.iter().zip(areas) {
                for row in &mut grid.cells[area.row..area.row + area.rows] {
                    row[area.column..area.column + area.columns].fill(id.into());
                }
            }
        }
        Ok(grid)
    }

    fn areas(&self) -> Result<BTreeMap<String, CellArea>> {
        let mut areas = BTreeMap::<String, CellArea>::new();
        let mut counts = BTreeMap::<&str, usize>::new();
        for (r, row) in self.cells.iter().enumerate() {
            for (c, id) in row.iter().enumerate() {
                let a = areas.entry(id.clone()).or_insert(CellArea {
                    row: r,
                    column: c,
                    rows: 1,
                    columns: 1,
                });
                if c < a.column {
                    return Err(Error::invalid(arx_i18n::tr!(
                        "Split the cell crossing this boundary first"
                    )));
                }
                a.rows = r - a.row + 1;
                a.columns = a.columns.max(c - a.column + 1);
                *counts.entry(id.as_str()).or_default() += 1;
            }
        }
        if areas
            .iter()
            .any(|(id, a)| a.rows * a.columns != counts[id.as_str()])
        {
            return Err(Error::invalid(arx_i18n::tr!(
                "Split the cell crossing this boundary first"
            )));
        }
        Ok(areas)
    }
    fn fresh_cell(&mut self, kind: &str) -> String {
        let id = Uuid::new_v4().to_string();
        self.new_cells.insert(id.clone(), kind.into());
        id
    }
    fn transform(
        &mut self,
        tree: &Tree,
        a: CellArea,
        b: CellArea,
        edit: CellEdit,
    ) -> Result<Vec<String>> {
        use CellEdit::*;
        let h = self.rows.len();
        let w = self.cells[0].len();
        let r = a.row;
        let c = a.column;
        match edit {
            RowBefore | RowAfter => {
                let at = if edit == RowBefore { r } else { r + a.rows };
                let mut row = Vec::new();
                for col in 0..w {
                    if at > 0 && at < h && self.cells[at - 1][col] == self.cells[at][col] {
                        row.push(self.cells[at][col].clone())
                    } else {
                        row.push(self.fresh_cell("table_cell"));
                    }
                }
                self.cells.insert(at, row);
                self.rows.insert(at, Uuid::new_v4().to_string());
            }
            ColumnBefore | ColumnAfter => {
                let at = if edit == ColumnBefore {
                    c
                } else {
                    c + a.columns
                };
                for r in 0..h {
                    let id = if at > 0 && at < w && self.cells[r][at - 1] == self.cells[r][at] {
                        self.cells[r][at].clone()
                    } else {
                        let kind = tree.kind(&self.cells[r][c])?;
                        self.fresh_cell(kind)
                    };
                    self.cells[r].insert(at, id);
                }
            }
            DeleteRow if h > 1 => {
                self.rows.remove(r);
                self.cells.remove(r);
            }
            DeleteColumn if w > 1 => {
                for row in &mut self.cells {
                    row.remove(c);
                }
            }
            RowUp | RowDown => {
                let to = if edit == RowUp {
                    r.checked_sub(1)
                } else {
                    (r + 1 < h).then_some(r + 1)
                }
                .ok_or_else(|| Error::invalid(arx_i18n::tr!("Row is at the table edge")))?;
                self.rows.swap(r, to);
                self.cells.swap(r, to);
            }
            ColumnLeft | ColumnRight => {
                let to = if edit == ColumnLeft {
                    c.checked_sub(1)
                } else {
                    (c + 1 < w).then_some(c + 1)
                }
                .ok_or_else(|| Error::invalid(arx_i18n::tr!("Column is at the table edge")))?;
                for row in &mut self.cells {
                    row.swap(c, to);
                }
            }
            Split if a.rows * a.columns > 1 => {
                let kind = tree.kind(&self.cells[r][c])?;
                for y in r..r + a.rows {
                    for x in c..c + a.columns {
                        if (y, x) != (r, c) {
                            self.cells[y][x] = self.fresh_cell(kind);
                        }
                    }
                }
            }
            Merge => {
                let top = r.min(b.row);
                let left = c.min(b.column);
                let bottom = (r + a.rows).max(b.row + b.rows);
                let right = (c + a.columns).max(b.column + b.columns);
                let first = self.cells[top][left].clone();
                let mut removed = Vec::new();
                let areas = self.areas()?;
                for row in &mut self.cells[top..bottom] {
                    for id in &mut row[left..right] {
                        let area = areas[&*id];
                        if area.row < top
                            || area.column < left
                            || area.row + area.rows > bottom
                            || area.column + area.columns > right
                        {
                            return Err(Error::invalid(arx_i18n::tr!(
                                "Select the entire merged cell"
                            )));
                        }
                        if id != &first && !removed.contains(id) {
                            removed.push(id.clone());
                        }
                        id.clone_from(&first);
                    }
                }
                if removed.is_empty() {
                    return Err(Error::invalid(arx_i18n::tr!("Select several cells")));
                }
                return Ok(removed);
            }
            _ => {
                return Err(Error::invalid(arx_i18n::tr!(
                    "Operation unavailable for this cell"
                )));
            }
        }
        Ok(vec![])
    }
}

impl Replica {
    /// Apply a cell-relative edit by stable IDs. Layout validation precedes the single undoable commit.
    pub fn edit_table_cells(
        &mut self,
        note: &str,
        table: &str,
        anchor: &str,
        tip: &str,
        edit: CellEdit,
    ) -> Result<()> {
        self.edit_blocks(note, |r, changes| {
            let tree = r.block_tree(note, &r.template(note)?)?;
            let entry = r.entry(note)?;
            let mut grid = Grid::new(&tree, table)?;
            let before = grid.areas()?;
            let cell = |id: &str| {
                before
                    .get(id)
                    .copied()
                    .ok_or_else(|| Error::invalid(arx_i18n::tr!("Cell has changed")))
            };
            let a = cell(anchor)?;
            let b = cell(tip)?;
            let original_rows = grid.rows.clone();
            let removed = grid.transform(&tree, a, b, edit)?;
            let after = grid.areas()?;
            if !removed.is_empty() {
                let first = &grid.cells[a.row.min(b.row)][a.column.min(b.column)];
                let mut pos = tree.fresh_end(first)?;
                for id in removed {
                    for child in tree
                        .children(&id)?
                        .ok_or_else(|| Error::invalid(arx_i18n::tr!("Unsupported cell contents")))?
                    {
                        r.place(&entry, child, Some(&pos), changes)?;
                        pos.rank = Rank::between(Some(&pos.rank), None);
                    }
                }
            }
            // Move surviving cells before detaching an old row, including cells spanning a deleted row.
            r.order_table_children(&tree, &entry, table, &grid.rows, &BTreeMap::new(), changes)?;
            for (row_index, row_id) in grid.rows.iter().enumerate() {
                let ids = grid.cells[row_index]
                    .iter()
                    .enumerate()
                    .filter(|(col, id)| {
                        let area = after.get(id.as_str()).unwrap();
                        area.row == row_index && area.column == *col
                    })
                    .map(|(_, id)| id.clone())
                    .collect::<Vec<_>>();
                r.order_table_children(&tree, &entry, row_id, &ids, &grid.new_cells, changes)?;
            }
            for (id, new) in &after {
                if let Some(old) = before.get(id)
                    && (new.rows, new.columns) != (old.rows, old.columns)
                {
                    let mut body = tree.live(id)?.body.clone();
                    for (key, n) in [("rowspan", new.rows), ("colspan", new.columns)] {
                        if n > 1 {
                            body.raw["attrs"][key] = json!(n);
                        } else if let Some(attrs) = body.raw["attrs"].as_object_mut() {
                            attrs.remove(key);
                        }
                    }
                    r.block_write(
                        &entry,
                        format!("{BODY}{id}"),
                        serde_json::to_string(&body)?,
                        changes,
                    )?;
                }
            }
            for id in before.keys().filter(|id| !after.contains_key(*id)) {
                r.place(&entry, id, None, changes)?;
            }
            for id in original_rows.iter().filter(|id| !grid.rows.contains(id)) {
                r.place(&entry, id, None, changes)?;
            }
            Ok(((), None))
        })
    }

    fn order_table_children(
        &mut self,
        tree: &Tree,
        entry: &ObjId,
        parent: &str,
        ids: &[String],
        new_cells: &BTreeMap<String, String>,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        let rank = |id: &str| {
            tree.nodes
                .get(id)?
                .placement
                .as_ref()
                .filter(|p| p.parent.as_deref() == Some(parent))
                .map(|p| &p.rank)
        };
        let mut previous: Option<Rank> = None;
        for (index, id) in ids.iter().enumerate() {
            if let Some(current) = rank(id)
                && previous.as_ref().is_none_or(|last| last < current)
            {
                previous = Some(current.clone());
                continue;
            }
            let right = ids[index + 1..]
                .iter()
                .filter_map(|id| rank(id))
                .find(|p| previous.as_ref().is_none_or(|l| l < *p));
            let next = Rank::between(previous.as_ref(), right);
            let pos = Placement {
                parent: Some(parent.into()),
                rank: next.clone(),
            };
            if tree.nodes.contains_key(id) {
                self.place(entry, id, Some(&pos), changes)?;
            } else {
                let raw = if let Some(kind) = new_cells.get(id) {
                    json!({"type":kind,"content":[{"type":"paragraph"}]})
                } else {
                    json!({"type":"table_row","content":[]})
                };
                self.write_subtree(entry, raw, pos.clone(), changes, Some(id))?;
                self.place(entry, id, Some(&pos), changes)?;
            }
            previous = Some(next);
        }
        Ok(())
    }
}

impl Grid {
    fn range(&self, anchor: &str, tip: &str) -> Result<CellArea> {
        let areas = self.areas()?;
        let get = |id: &str| {
            areas
                .get(id)
                .ok_or_else(|| Error::invalid(arx_i18n::tr!("Cell has changed")))
        };
        let a = get(anchor)?;
        let b = get(tip)?;
        let row = a.row.min(b.row);
        let column = a.column.min(b.column);
        let rows = (a.row + a.rows).max(b.row + b.rows) - row;
        let columns = (a.column + a.columns).max(b.column + b.columns) - column;
        Ok(CellArea {
            row,
            column,
            rows,
            columns,
        })
    }
}

impl Replica {
    /// Returns full cell bodies with stable descendant IDs; covered span slots are null.
    pub fn table_cell_fragment(
        &self,
        note: &str,
        table: &str,
        anchor: &str,
        tip: &str,
    ) -> Result<Vec<Vec<Value>>> {
        let source = self.note_with_block_ids(note)?;
        let tree = Tree::from_source(note, &source)?;
        let grid = Grid::new(&tree, table)?;
        let a = grid.range(anchor, tip)?;
        let areas = grid.areas()?;
        let identified = notes::blocks(note, &source)?
            .into_iter()
            .map(|b| (b.id, b.raw))
            .collect::<BTreeMap<_, _>>();
        let mut output = Vec::new();
        for row in a.row..a.row + a.rows {
            let mut cells = Vec::new();
            for col in a.column..a.column + a.columns {
                let id = &grid.cells[row][col];
                let pos = areas[id];
                if pos.row < a.row
                    || pos.column < a.column
                    || pos.row + pos.rows > a.row + a.rows
                    || pos.column + pos.columns > a.column + a.columns
                {
                    return Err(Error::invalid(arx_i18n::tr!(
                        "Select the entire merged cell"
                    )));
                }
                cells.push(if (pos.row, pos.column) == (row, col) {
                    identified[id].clone()
                } else {
                    Value::Null
                });
            }
            output.push(cells);
        }
        Ok(output)
    }

    /// Paste a rectangular cell matrix or fill a selection with one value in one history entry.
    /// The destination owns its cell identities, headers and spans.
    pub fn paste_table_cells(
        &mut self,
        note: &str,
        selection: (&str, &str, &str),
        cells: &[Vec<Value>],
        source: (&str, &str),
    ) -> Result<()> {
        let (table, anchor, tip) = selection;
        let (source_note, source_path) = source;
        self.edit_blocks(note, |r, changes| {
            let tree = r.block_tree(note, &r.template(note)?)?;
            let grid = Grid::new(&tree, table)?;
            let mut area = grid.range(anchor, tip)?;
            let height = cells.len();
            let width = cells.first().map_or(0, Vec::len);
            if width == 0 || cells.iter().any(|row| row.len() != width) {
                return Err(Error::invalid(arx_i18n::tr!(
                    "Clipboard does not contain a rectangular range"
                )));
            }
            let fill = (height, width) == (1, 1);
            if !fill && anchor == tip {
                area.rows = height;
                area.columns = width;
            }
            if (!fill && (height, width) != (area.rows, area.columns))
                || area.row + area.rows > grid.rows.len()
                || area.column + area.columns > grid.cells[0].len()
            {
                return Err(Error::invalid(arx_i18n::tr!(
                    "Fragment size does not match the table range"
                )));
            }
            let areas = grid.areas()?;
            let mut dests = Vec::new();
            let mut children = Vec::new();
            for dy in 0..area.rows {
                for dx in 0..area.columns {
                    let col = area.column + dx;
                    let row = area.row + dy;
                    let dest = &grid.cells[row][col];
                    let pos = areas[dest];
                    if pos.row < area.row
                        || pos.column < area.column
                        || pos.row + pos.rows > area.row + area.rows
                        || pos.column + pos.columns > area.column + area.columns
                    {
                        return Err(Error::invalid(arx_i18n::tr!(
                            "Select the entire merged cell"
                        )));
                    }
                    let value = if fill { &cells[0][0] } else { &cells[dy][dx] };
                    if (row, col) != (pos.row, pos.column) {
                        if !fill && !value.is_null() {
                            return Err(Error::invalid(arx_i18n::tr!(
                                "Split merged cells to paste multiple values"
                            )));
                        }
                        continue;
                    }
                    if !value.is_null()
                        && !matches!(value["type"].as_str(), Some("table_cell" | "table_header"))
                    {
                        return Err(Error::invalid(arx_i18n::tr!("Corrupt cell fragment")));
                    }
                    if value.get("content").is_some_and(|c| !c.is_array()) {
                        return Err(Error::invalid(arx_i18n::tr!("Corrupt cell contents")));
                    }
                    let mut nodes = value["content"].as_array().cloned().unwrap_or_default();
                    if nodes.is_empty() {
                        nodes.push(paragraph());
                    }
                    if nodes.iter().any(|n| {
                        !n["type"].as_str().is_some_and(|kind| {
                            !matches!(
                                kind,
                                "" | "doc"
                                    | "properties"
                                    | "page_properties"
                                    | "table_cell"
                                    | "table_header"
                                    | "table_row"
                                    | "text"
                            )
                        })
                    }) {
                        return Err(Error::invalid(arx_i18n::tr!("Unsupported cell contents")));
                    }
                    let range = children.len()..children.len() + nodes.len();
                    children.extend(nodes);
                    dests.push((dest, range));
                }
            }
            let entry = r.entry(note)?;
            let original = r.block_template(note)?;
            r.bind_legacy_paragraphs(note, &notes::blocks(note, &original)?)?;
            // Each repeated rich value is a separate copy with its own internal links and IDs.
            let combined = if fill {
                None
            } else {
                Some(r.prepare_fragment(
                    note,
                    source_note,
                    source_path,
                    std::mem::take(&mut children),
                    changes,
                )?)
            };
            for (dest, range) in dests {
                let prev = tree
                    .children(dest)?
                    .ok_or_else(|| Error::invalid(arx_i18n::tr!("Cell unavailable")))?;
                let local;
                let nodes = if let Some(batch) = &combined {
                    &batch["doc"]["content"]
                        .as_array()
                        .expect("prepared fragment")[range]
                } else {
                    local = r.prepare_fragment(
                        note,
                        source_note,
                        source_path,
                        children[range].to_vec(),
                        changes,
                    )?;
                    local["doc"]["content"]
                        .as_array()
                        .expect("prepared fragment")
                        .as_slice()
                };
                if source_note.is_empty()
                    && let [prev] = prev.as_slice()
                    && tree.kind(prev)? == "paragraph"
                    && let [new] = nodes
                    && let Some((text, marks)) = notes::rich_text(new)
                    && marks.is_empty()
                    && notes::rich_text(&tree.live(prev)?.body.raw).is_some()
                {
                    let obj = r.require_rich_text(note, prev)?;
                    let length = r.doc.length(&obj);
                    r.change_text(note, prev, 0, length, &text, changes)?;
                    continue;
                }
                for child in prev {
                    r.place(&entry, child, None, changes)?;
                }
                for (i, node) in nodes.iter().enumerate() {
                    let item = json!({"doc":{"content":[node]}});
                    let place = Placement {
                        parent: Some(dest.clone()),
                        rank: Rank::original(i),
                    };
                    r.write_identified_subtree(
                        &entry,
                        &item,
                        place,
                        changes,
                        None,
                        &BTreeSet::new(),
                    )?;
                }
            }
            Ok(((), None))
        })
    }
}
