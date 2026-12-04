use super::*;

const PREFIX: &str = "<pre data-arxcompose-cells-v1=\"";

#[derive(Serialize, Deserialize)]
struct CellFragment {
    space: String,
    note: String,
    path: String,
    cells: Vec<Vec<Value>>,
}

fn value(text: &str) -> Value {
    let paragraph = if text.is_empty() {
        json!({"type":"paragraph"})
    } else {
        json!({"type":"paragraph","content":[{"type":"text","text":text}]})
    };
    json!({"type":"table_cell","content":[paragraph]})
}

// Spreadsheet clipboard TSV uses doubled quotes inside quoted fields, including multiline cells.
fn parse_tsv(text: &str) -> Result<Vec<Vec<Value>>> {
    let mut rows = Vec::new();
    let mut cells = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    let mut after_quote = false;
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                    after_quote = true;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        if after_quote && !matches!(c, '\t' | '\r' | '\n') {
            return Err(arx_i18n::tr!("Invalid TSV field").into());
        }
        match c {
            '"' if field.is_empty() && !after_quote => quoted = true,
            '\t' => {
                cells.push(value(&field));
                field.clear();
                after_quote = false;
            }
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                cells.push(value(&field));
                rows.push(std::mem::take(&mut cells));
                field.clear();
                after_quote = false;
                if chars.peek().is_none() {
                    return Ok(rows);
                }
            }
            c => field.push(c),
        }
    }
    if quoted {
        return Err(arx_i18n::tr!("Unclosed quote in TSV").into());
    }
    cells.push(value(&field));
    rows.push(cells);
    Ok(rows)
}

impl CellFragment {
    fn formats(&self) -> Result<(String, String)> {
        let plain = self
            .cells
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| {
                        let text = if cell.is_null() {
                            String::new()
                        } else {
                            crate::structures::readable(cell)
                        };
                        if text.contains(['\n', '\r', '\t', '"']) {
                            format!("\"{}\"", text.replace('"', "\"\""))
                        } else {
                            text
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let body = plain
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        Ok((
            plain,
            format!(
                "{PREFIX}{}\">{body}</pre>",
                STANDARD.encode(serde_json::to_vec(self)?)
            ),
        ))
    }

    fn from_formats(space: &str, text: &str, rich: &str) -> Result<Self> {
        if let Some(encoded) = rich
            .split_once(PREFIX)
            .and_then(|(_, tail)| tail.split_once('"'))
            .map(|(data, _)| data)
        {
            let f: Self = serde_json::from_slice(&STANDARD.decode(encoded)?)?;
            if f.space != space && f.cells.iter().flatten().any(has_reference) {
                return Err(
                    arx_i18n::tr!("This range references objects from another vault").into(),
                );
            }
            return Ok(f);
        }
        Ok(Self {
            space: space.into(),
            note: String::new(),
            path: String::new(),
            cells: parse_tsv(text)?,
        })
    }
}

fn table(r: &Replica, owner: &str, handle: &str) -> Result<(String, arx_collaboration::NoteBlock)> {
    let raw = editors::block_id(owner, handle)?;
    let table = r
        .open_note_block(owner, &raw)?
        .ok_or(arx_i18n::tr!("Table deleted"))?;
    if table.kind == "live_block" {
        return note_navigation::source(r, owner, &table);
    }
    Ok((owner.into(), table))
}

pub(super) fn execute(
    ui: &MainWindow,
    session: &Rc<RefCell<Session>>,
    file: SharedString,
    action: &str,
    source: Source,
) -> bool {
    let ctrl = ui.global::<TableControls>();
    if ctrl.get_file() != file || ctrl.get_anchor().table != ctrl.get_tip().table {
        return false;
    }
    if action == "select-all" {
        return document_tables::select_all_cells(ui, &file);
    }
    let cut = action == "cut";
    let paste = action == "paste";
    if !cut && !paste && action != "copy" {
        return false;
    }
    let a = ctrl.get_anchor();
    let b = ctrl.get_tip();
    let (space, owner) = address(&file);
    let initial = session.borrow().with_replica(space, |r| {
        let (note, table) = table(r, owner, &a.table)?;
        let first = editors::block_id(&note, &a.id)?;
        let last = editors::block_id(&note, &b.id)?;
        let payload = if paste {
            None
        } else {
            Some(
                CellFragment {
                    space: space.into(),
                    note: note.clone(),
                    path: r.object(&note)?.path,
                    cells: r.table_cell_fragment(&note, &table.id, &first, &last)?,
                }
                .formats()?,
            )
        };
        Ok((note, table, first, last, payload))
    });
    let (note, snapshot, first, last, payload) = match initial {
        Ok(v) => v,
        Err(e) => {
            ui.global::<EditorControls>()
                .set_file_error(e.to_string().into());
            return false;
        }
    };
    let weak = ui.as_weak();
    let app = session.clone();
    exchange(source, payload, false, move |result| {
        let Some(ui) = weak.upgrade() else { return };
        let result = (|| -> Result<()> {
            let (text, rich) = result?;
            if (!cut && !paste) || (paste && text.is_empty() && !rich.contains(PREFIX)) {
                return Ok(());
            }
            let ctrl = ui.global::<TableControls>();
            if !active_file(&ui, &file)
                || ctrl.get_file() != file
                || ctrl.get_anchor().id != a.id
                || ctrl.get_tip().id != b.id
                || ctrl.get_tip().table != a.table
            {
                return Err(arx_i18n::tr!("Range changed during clipboard operation").into());
            }
            let (space, owner) = address(&file);
            let f = if cut {
                CellFragment {
                    space: space.into(),
                    note: String::new(),
                    path: String::new(),
                    cells: vec![vec![value("")]],
                }
            } else {
                CellFragment::from_formats(space, &text, &rich)?
            };
            let mut s = app.borrow_mut();
            s.change_replica(space, |r| {
                let (now_note, now) = table(r, owner, &a.table)?;
                if now_note != note || now.id != snapshot.id || now.raw != snapshot.raw {
                    return Err(arx_i18n::tr!("Table changed during clipboard operation").into());
                }
                Ok(r.paste_table_cells(
                    &note,
                    (&now.id, &first, &last),
                    &f.cells,
                    (&f.note, &f.path),
                )?)
            })?;
            s.documents.live_history = (note != owner).then(|| (file.to_string(), note.clone()));
            s.refresh_documents(&ui)?;
            s.sync_status(&ui)
        })();
        if let Err(e) = result {
            ui.global::<EditorControls>()
                .set_file_error(e.to_string().into());
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plain_tsv_round_trip_keeps_embedded_tabs_and_lines_and_rich_cells_keep_marks() -> Result<()>
    {
        let f = CellFragment {
            space: "s".into(),
            note: "n".into(),
            path: "n.arx".into(),
            cells: vec![
                vec![value("a"), value("1\t2")],
                vec![value("с\nновой строки"), value("«да» \"честно\"")],
            ],
        };
        let (plain, rich) = f.formats()?;
        assert_eq!(
            plain,
            "a\t\"1\t2\"\n\"с\nновой строки\"\t\"«да» \"\"честно\"\"\""
        );
        assert_eq!(CellFragment::from_formats("s", &plain, "")?.cells, f.cells);
        assert_eq!(
            CellFragment::from_formats("s", &plain, &rich)?.cells,
            f.cells
        );
        assert!(parse_tsv("\"незакрыто").is_err());
        Ok(())
    }
}
