//! Search contributions for the file formats selected by a workspace composition.
use crate::Result;
use arx_collaboration::{Object, Replica};
use arx_core::{object::ObjectRef, runtime::ServicePlugin};
use arx_query::search::{SearchSource, SearchUnit};

type Project = fn(&Replica, &Object, &ObjectRef, &mut Vec<SearchUnit>) -> Result<()>;

fn source(owner: &'static str, format: &'static str, project: Project) -> ServicePlugin {
    ServicePlugin::new(owner, move |ctx| {
        ctx.contribute(
            owner,
            SearchSource::new(move |replica: &Replica, space| {
                let mut units = Vec::new();
                for object in replica.objects()? {
                    if object.format == format && replica.formats().handles(&object.path) {
                        let target = ObjectRef::new(space, owner, &object.id);
                        project(replica, &object, &target, &mut units)?;
                    }
                }
                Ok(units)
            }),
        )
    })
    .contributes::<SearchSource<Replica>>()
}

fn unit(target: ObjectRef, kind: &str, label: &str, context: &str) -> SearchUnit {
    SearchUnit {
        target,
        kind: kind.into(),
        label: label.into(),
        context: context.into(),
        text: String::new(),
    }
}

pub fn documents_search_plugin() -> ServicePlugin {
    source("documents", "arx", |replica, object, target, out| {
        out.push(unit(target.clone(), "note", &object.path, ""));
        for block in replica.note_blocks(&object.id)? {
            let label = if block.text.is_empty() {
                &block.kind
            } else {
                &block.text
            };
            out.push(unit(
                target.clone().with_part(block.id),
                &block.kind,
                label,
                &object.path,
            ));
        }
        Ok(())
    })
}

pub fn sheets_search_plugin() -> ServicePlugin {
    source("sheets", "arxs", |replica, object, target, out| {
        out.push(unit(target.clone(), "workbook", &object.path, ""));
        for sheet in replica.worksheets(&object.id)? {
            let mut context = object.path.clone();
            if let Some(id) = sheet.id {
                out.push(unit(
                    target.clone().with_part(format!("sheet:{id}")),
                    "sheet",
                    &sheet.name,
                    &context,
                ));
                context.push_str(" / ");
                context.push_str(&sheet.name);
            }
            for row in sheet.rows {
                let values = row
                    .cells
                    .values()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push(unit(
                    target.clone().with_part(format!("row:{}", row.id)),
                    "row",
                    &values,
                    &context,
                ));
                for (column, value) in row.cells {
                    // Column names contain only A–Z. Row IDs are opaque.
                    out.push(unit(
                        target
                            .clone()
                            .with_part(format!("cell:{column}:{}", row.id)),
                        "cell",
                        &value,
                        &context,
                    ));
                }
            }
        }
        Ok(())
    })
}

pub fn attachments_search_plugin() -> ServicePlugin {
    source("attachments", "arxlfs", |replica, object, target, out| {
        let pointer = crate::lfs_format::parse_pointer(&replica.file(&object.id)?)?;
        let label = object.path.strip_suffix(".arxlfs").unwrap_or(&object.path);
        out.push(unit(
            target.clone(),
            "attachment",
            label,
            &format!("{} B", pointer.bytes()),
        ));
        Ok(())
    })
}

#[cfg(feature = "budget")]
pub fn budget_search_plugin() -> ServicePlugin {
    use arx_budget::{Ledger, Transaction};
    use std::collections::BTreeMap;

    source("budget", "arxb", |replica, object, target, out| {
        let ledger = Ledger::load_file(&replica.file(&object.id)?)?;
        out.push(unit(target.clone(), "ledger", &object.path, ""));
        let mut add = |kind: &str, id: &str, label: &str, detail: &str| {
            let mut item = unit(
                target.clone().with_part(format!("{kind}:{id}")),
                kind,
                label,
                &object.path,
            );
            item.text = detail.into();
            out.push(item);
        };
        for (id, currency) in ledger.accounts()? {
            add("account", &id, &id, currency.code());
        }
        let mut places = BTreeMap::new();
        for place in ledger.places()? {
            add(
                "place",
                &place.id,
                &place.name,
                place.category.as_deref().unwrap_or_default(),
            );
            places.insert(place.id, place.name);
        }
        for purchase in ledger.purchases()? {
            let place = purchase
                .place_id
                .as_ref()
                .and_then(|id| places.get(id))
                .map(String::as_str)
                .unwrap_or_default();
            let date = purchase
                .date
                .map(|date| date.to_string())
                .unwrap_or_default();
            let label = format!("{} {}", purchase.amount, place);
            add(
                "purchase",
                &purchase.id,
                label.trim_end(),
                &format!(
                    "{} {} {date}",
                    purchase.account,
                    purchase.category.as_deref().unwrap_or_default()
                ),
            );
        }
        for (id, tx) in ledger.transactions()? {
            if let Transaction::Transfer { from, to, amount } = tx {
                add(
                    "transfer",
                    &id,
                    &format!("{from} → {to}"),
                    &amount.to_string(),
                );
            }
        }
        Ok(())
    })
}
