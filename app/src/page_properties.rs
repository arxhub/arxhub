use super::*;
use arx_collaboration::{BlockCommand, NoteBlock};
use serde_json::{Value, json};

pub(super) fn project(block: &NoteBlock) -> Result<BlockRow> {
    let attrs = &block.raw["attrs"];
    let mut row = BlockRow {
        id: block.id.as_str().into(),
        kind: "properties".into(),
        ..Default::default()
    };
    let subject = attrs["subject"]["path"]
        .as_str()
        .or_else(|| attrs["subject"]["fileId"].as_str())
        .unwrap_or("");
    row.label = subject.into();
    let tags = array(attrs, "tags")?
        .iter()
        .map(|tag| {
            let tag = tag.as_str().ok_or(arx_i18n::tr!("Invalid page tag"))?;
            Ok(field(tag, "", tag))
        })
        .collect::<Result<Vec<_>>>()?;
    let fields = array(attrs, "fields")?
        .iter()
        .enumerate()
        .map(|(i, f)| {
            Ok(field(
                &i.to_string(),
                f["key"]
                    .as_str()
                    .ok_or(arx_i18n::tr!("Invalid property name"))?,
                f["value"]
                    .as_str()
                    .ok_or(arx_i18n::tr!("Invalid property value"))?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    row.rows = model(vec![
        FieldRow {
            fields: model(tags),
        },
        FieldRow {
            fields: model(fields),
        },
    ]);
    row.favorite = attrs["favorite"] == true;
    Ok(row)
}

pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    let win = ui.as_weak();
    ui.global::<EditorControls>()
        .on_page_property(move |file, key, index, expected, value| {
            if win.upgrade().is_some_and(|ui| ui.get_mobile())
                && !matches!(key.as_str(), "key" | "value")
            {
                return run_phone_action(
                    &session,
                    &win,
                    Rc::new(move |s, _| {
                        let (space, note) = address(&file);
                        s.commit_action(space, |r| edit(r, note, &key, index, &expected, &value))
                    }),
                );
            }
            editors::update(&session, &win, |s, ui| {
                if !focus(s, ui, &file) {
                    return Ok(false);
                }
                let (space, note) = address(&file);
                s.change_replica(space, |r| edit(r, note, &key, index, &expected, &value))?;
                s.refresh_documents(ui)?;
                s.sync_status(ui)?;
                Ok(true)
            })
        });
}

fn edit(
    r: &mut Replica,
    note: &str,
    key: &str,
    index: i32,
    expected: &str,
    value: &str,
) -> Result<()> {
    if key == "create" {
        r.execute_block(note, BlockCommand::EnsureProperties)?;
        return Ok(());
    }
    let blocks = r.note_blocks(note)?;
    let b = blocks
        .first()
        .filter(|b| b.kind == "properties")
        .ok_or(arx_i18n::tr!("Page properties unavailable"))?;
    let attrs = &b.raw["attrs"];
    let (attr, updated) = match key {
        "favorite" => ("favorite", json!(value == "true")),
        "tag-add" | "tag-remove" => {
            let mut tags = array(attrs, "tags")?;
            if key == "tag-add" {
                let tag = value.trim();
                if tag.is_empty() || tags.iter().any(|t| t == tag) {
                    return Ok(());
                }
                tags.push(json!(tag));
            } else {
                tags.retain(|tag| tag != value);
            }
            ("tags", Value::Array(tags))
        }
        "field-add" | "field-remove" | "key" | "value" => {
            let mut fields = array(attrs, "fields")?;
            if key == "field-add" {
                fields.push(json!({"key":"","value":""}));
            } else {
                let i = usize::try_from(index)?;
                let item = fields.get_mut(i).ok_or(arx_i18n::tr!("Property deleted"))?;
                if key == "field-remove" {
                    if item["key"].as_str() != Some(expected)
                        || item["value"].as_str() != Some(value)
                    {
                        return Err(arx_i18n::tr!("Property changed. Open it again").into());
                    }
                    fields.remove(i);
                } else {
                    if item[key].as_str() != Some(expected) {
                        return Err(arx_i18n::tr!("Property changed. Open it again").into());
                    }
                    item[key] = json!(value);
                }
            }
            ("fields", Value::Array(fields))
        }
        _ => return Err(arx_i18n::tr!("Unknown page property command").into()),
    };
    r.execute_block(
        note,
        BlockCommand::SetAttributes {
            block: b.id.clone(),
            attrs: [(attr.into(), updated)].into_iter().collect(),
        },
    )?;
    Ok(())
}

fn array(attrs: &Value, key: &str) -> Result<Vec<Value>> {
    match attrs.get(key) {
        None => Ok(vec![]),
        Some(value) => value
            .as_array()
            .cloned()
            .ok_or_else(|| arx_i18n::tr!("Invalid page properties").into()),
    }
}
