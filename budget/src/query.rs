use super::{Budget, Ledger};
use arx_core::runtime::ServicePlugin;
use arx_query::{Column, ColumnType, Table, TableProvider, Value};

pub const EXPENSE_TOTALS: &str = r#"
from expenses
group {category, currency} (
    aggregate {total_minor = sum amount_minor}
)
sort {category, currency}
"#;

fn expenses(ledger: &Ledger) -> super::Result<Table> {
    use ColumnType::{Int128, Text};
    let columns = [
        ("id", Text),
        ("account", Text),
        ("category", Text),
        ("currency", Text),
        ("amount_minor", Int128),
        ("date", Text),
        ("month", Text),
        ("place_id", Text),
    ]
    .into_iter()
    .map(|(name, kind)| Column { name, kind })
    .collect();
    let rows = ledger
        .purchases()?
        .into_iter()
        .map(|row| {
            vec![
                Value::Str(row.id),
                Value::Str(row.account),
                text(row.category),
                Value::Str(row.amount.currency().code().into()),
                Value::I128(i128::from(row.amount.minor())),
                text(row.date.map(|date| date.to_string())),
                text(row.date.map(|date| date.month().to_string())),
                text(row.place_id),
            ]
        })
        .collect();
    Ok(Table {
        name: "expenses",
        columns,
        rows,
    })
}

fn places(ledger: &Ledger) -> super::Result<Table> {
    let columns = ["id", "name", "category"].map(|name| Column {
        name,
        kind: ColumnType::Text,
    });
    let rows = ledger
        .places()?
        .into_iter()
        .map(|place| {
            vec![
                Value::Str(place.id),
                Value::Str(place.name),
                text(place.category),
            ]
        })
        .collect();
    Ok(Table {
        name: "places",
        columns: columns.into(),
        rows,
    })
}

fn text(value: Option<String>) -> Value {
    value.map_or(Value::Null, Value::Str)
}

pub fn budget_query_plugin() -> ServicePlugin {
    ServicePlugin::new("budget-query", |context| {
        let budget = context.get::<Budget>()?.clone();
        let for_expenses = budget.clone();
        context.contribute(
            "expenses",
            TableProvider::new(move || {
                let ledger = for_expenses.0.try_borrow()?;
                Ok(expenses(&ledger)?)
            }),
        )?;
        context.contribute(
            "places",
            TableProvider::new(move || {
                let ledger = budget.0.try_borrow()?;
                Ok(places(&ledger)?)
            }),
        )
    })
    .requires::<Budget>()
    .contributes::<TableProvider>()
}
