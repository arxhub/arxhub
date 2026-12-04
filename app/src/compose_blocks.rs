use crate::{
    BlockAction, ComposeBlockContext, ComposeBlockHandlers, FieldRow, Result, field, model,
};
use arx_collaboration::{BlockCommand, Replica};
use arx_core::runtime::ServicePlugin;
use serde_json::{Map, Value, json};

/// Register the insertion command and the read/write projection under the same block type.
/// Declare both contribution types on the owning ServicePlugin.
pub fn register(
    ctx: &mut arx_core::runtime::Context<'_>,
    kind: &'static str,
    insert: BlockAction,
    handlers: ComposeBlockHandlers,
) -> arx_core::PluginResult {
    ctx.contribute(kind, insert)?;
    ctx.contribute(kind, handlers)
}

pub(crate) fn register_external<B: arx_compose::Block>(
    ctx: &mut arx_core::runtime::Context<'_>,
    kind: &'static str,
) -> arx_core::PluginResult {
    if kind != B::KIND || B::template()["type"] != kind {
        return Err(format!("Compose renderer {kind} disagrees with its block template").into());
    }
    register(
        ctx,
        kind,
        BlockAction::insert(B::ORDER, B::LABEL, B::template),
        ComposeBlockHandlers {
            draw: |_, block| {
                let (label, rows) = B::read(block.item)?;
                Ok((
                    label,
                    rows.into_iter()
                        .map(|row| FieldRow {
                            fields: model(
                                row.into_iter()
                                    .map(|(key, label, value)| field(&key, &label, &value))
                                    .collect(),
                            ),
                        })
                        .collect(),
                ))
            },
            edit: |replica, block, key, value| B::edit(replica, block.note, block.item, key, value),
        },
    )
}

pub(crate) fn plugin() -> ServicePlugin {
    ServicePlugin::new("compose-blocks", |ctx| {
        let handlers = ComposeBlockHandlers { draw, edit };
        for (kind, insert) in [
            ("live_block", BlockAction::insert(25, "Связанный блок", || json!({"type":"live_block"}))),
            ("math_block", BlockAction::insert(24, "Формула LaTeX", || json!({"type":"math_block"}))),
            ("section", BlockAction::insert(19, "Сворачиваемый раздел", || json!({"type":"section","attrs":{"title":"Раздел"},"content":[{"type":"paragraph"}]}))),
            ("select", BlockAction::insert(20, "Выпадающий список", || json!({"type":"select","attrs":{"label":"Статус","value":null,"options":[{"id":"todo","label":"Запланировано"},{"id":"done","label":"Готово"}]}}))),
            ("image_block", BlockAction::insert(21, "Изображение", || json!({"type":"image_block","attrs":{"path":null,"name":"","caption":"","alt":"","width":100}}))),
            ("attachment", BlockAction::insert(22, "Вложение", || json!({"type":"attachment","attrs":{"path":null,"name":"","caption":""}}))),
        ] { register(ctx, kind, insert, handlers)?; }
        ctx.contribute("conflict", handlers)?;
        Ok(())
    })
    .contributes::<BlockAction>()
    .contributes::<ComposeBlockHandlers>()
}

fn option(option: &Value) -> Option<(&str, &str)> {
    if let Some(label) = option.as_str() {
        return Some((label, label));
    }
    Some((option["id"].as_str()?, option["label"].as_str()?))
}

fn draw(_replica: &Replica, block: ComposeBlockContext<'_>) -> Result<(String, Vec<FieldRow>)> {
    if block.item.kind == "live_block" {
        return Ok((String::new(), Vec::new()));
    }
    let attrs = &block.item.raw["attrs"];
    let text = |name: &str| attrs[name].as_str().unwrap_or("");
    let fields = match block.item.kind.as_str() {
        "conflict" => {
            let sides = block.item.raw["content"]
                .as_array()
                .ok_or("Недоступны варианты конфликта")?;
            if sides.len() != 2 {
                return Err("Повреждён блок конфликта".into());
            }
            let mut fields = Vec::new();
            for (id, label) in [
                ("local", "На этом устройстве"),
                ("remote", "На другом устройстве"),
            ] {
                let side = sides
                    .iter()
                    .find(|s| s["type"] == "conflict_side" && s["attrs"]["side"] == id)
                    .ok_or("Вариант конфликта недоступен")?;
                let summary = side["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(crate::structures::readable)
                    .collect::<Vec<_>>()
                    .join("\n");
                fields.push(field(
                    id,
                    label,
                    if summary.is_empty() {
                        "Блок удалён"
                    } else {
                        &summary
                    },
                ));
            }
            fields
        }
        "math_block" if block.item.editable_text => {
            vec![field("text", "Формула LaTeX", &block.item.text)]
        }
        "math_block" => return Err("Не удалось прочитать формулу".into()),
        "section" => vec![field("title", "Название раздела", text("title"))],
        "select" => {
            let options = attrs["options"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(option)
                .map(|(id, label)| {
                    field(id, label, if text("value") == id { "selected" } else { "" })
                })
                .collect();
            return Ok((
                String::new(),
                vec![
                    FieldRow {
                        fields: model(vec![field("label", "Название списка", text("label"))]),
                    },
                    FieldRow {
                        fields: model(options),
                    },
                ],
            ));
        }
        _ => vec![
            field("path", "Путь в хранилище", text("path")),
            field("caption", "Подпись", text("caption")),
            field("alt", "Описание", text("alt")),
            field(
                "width",
                "Ширина",
                &attrs["width"]
                    .as_u64()
                    .unwrap_or(100)
                    .clamp(10, 100)
                    .to_string(),
            ),
        ],
    };
    Ok((
        text("name").into(),
        vec![FieldRow {
            fields: model(fields),
        }],
    ))
}

fn edit(
    replica: &mut Replica,
    block: ComposeBlockContext<'_>,
    key: &str,
    value: &str,
) -> Result<()> {
    let attrs = &block.item.raw["attrs"];
    if block.item.kind == "math_block" && key == "text" {
        return Ok(replica.edit_text_block_by_id(block.note, &block.item.id, value)?);
    }
    let mut patch = Map::new();
    if block.item.kind == "select"
        && (key == "add-option" || key == "remove-option" || key.starts_with("rename:"))
    {
        let options = attrs["options"]
            .as_array()
            .ok_or("Список вариантов повреждён")?;
        let mut options = options.clone();
        let mut seen = std::collections::BTreeSet::new();
        for entry in &mut options {
            let (id, label) = option(entry).ok_or("Недопустимый вариант списка")?;
            if id.is_empty() || !seen.insert(id.to_owned()) {
                return Err("Повторяющийся или пустой код варианта".into());
            }
            if entry.is_string() {
                *entry = json!({"id": id, "label": label});
            }
        }
        match key {
            "add-option" => {
                if value.trim().is_empty() {
                    return Err("Введите название варианта".into());
                }
                let id = (1..)
                    .map(|n| format!("option-{n}"))
                    .find(|id| {
                        options
                            .iter()
                            .filter_map(option)
                            .all(|(other, _)| other != id)
                    })
                    .expect("finite option list");
                options.push(json!({"id": id, "label": value.trim()}));
            }
            "remove-option" => {
                let index = options
                    .iter()
                    .position(|o| option(o).is_some_and(|(id, _)| id == value))
                    .ok_or("Вариант уже удалён")?;
                options.remove(index);
                if attrs["value"] == value {
                    patch.insert("value".into(), Value::Null);
                }
            }
            _ => {
                let id = key.strip_prefix("rename:").unwrap();
                let entry = options
                    .iter_mut()
                    .find(|o| option(o).is_some_and(|(other, _)| other == id))
                    .ok_or("Вариант уже удалён")?;
                entry["label"] = json!(value);
            }
        }
        patch.insert("options".into(), Value::Array(options));
    } else {
        let value = match (block.item.kind.as_str(), key) {
            ("section", "title")
            | ("select", "label")
            | ("image_block" | "attachment", "caption")
            | ("image_block", "alt") => json!(value),
            ("image_block", "width") => {
                let width = value
                    .parse::<u8>()
                    .ok()
                    .filter(|w| (10..=100).contains(w))
                    .ok_or("Ширина изображения от 10 до 100 %")?;
                json!(width)
            }
            ("select", "value") if value.is_empty() => Value::Null,
            ("select", "value")
                if attrs["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(option)
                    .any(|(id, _)| id == value) =>
            {
                json!(value)
            }
            _ => return Err("Значение недоступно для этого блока".into()),
        };
        patch.insert(key.into(), value);
    }
    replica.execute_block(
        block.note,
        BlockCommand::SetAttributes {
            block: block.item.id.clone(),
            attrs: patch.into_iter().collect(),
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::BlockStyle;

    #[test]
    fn legacy_option_keeps_its_id_when_renamed_and_undo_restores_removed_selection() -> Result<()> {
        let mut r = Replica::new();
        let note = r.create("Выбор.arx",&serde_json::to_vec(&json!({"version":1,"doc":{"type":"doc","content":[
            {"type":"select","attrs":{"arxId":"s","label":"План","options":["A","Б"],"value":"Б"}}
        ]}}))?)?;
        let change = |r: &mut Replica, key, value| {
            let item = r.open_note_block(&note, "s")?.unwrap();
            edit(
                r,
                ComposeBlockContext {
                    note: &note,
                    plugins: &Value::Null,
                    item: &item,
                    style: BlockStyle::Local,
                },
                key,
                value,
            )
        };
        change(&mut r, "rename:Б", "Готово")?;
        change(&mut r, "add-option", "Проверить")?;
        let current = || -> Result<Value> {
            Ok(r.open_note_block(&note, "s")?.unwrap().raw["attrs"].clone())
        };
        let before = current()?;
        assert_eq!(before["options"][1], json!({"id":"Б","label":"Готово"}));
        assert_eq!(before["options"][0], json!({"id":"A","label":"A"}));
        assert_eq!(before["value"], "Б");
        change(&mut r, "remove-option", "Б")?;
        assert_eq!(
            r.open_note_block(&note, "s")?.unwrap().raw["attrs"]["value"],
            Value::Null
        );
        assert!(r.undo_local_for(&note)?);
        assert_eq!(r.open_note_block(&note, "s")?.unwrap().raw["attrs"], before);
        Ok(())
    }
}
