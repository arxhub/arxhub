use arx_budget::{
    Budget, Currency, EXPENSE_TOTALS, Ledger, Money, Transaction, budget_plugin,
    budget_query_plugin,
};
use arx_core::runtime::{Runtime, ServicePlugin};
use arx_query::{Column, ColumnType, Query, Table, TableProvider, Value, query_plugin};

fn record(
    ledger: &mut Ledger,
    id: &str,
    account: &str,
    category: &str,
    currency: &str,
    minor: i64,
) {
    ledger
        .post(
            id,
            &Transaction::Expense {
                account: account.into(),
                category: category.into(),
                amount: Money::new(minor, Currency::new(currency).unwrap()).unwrap(),
            },
        )
        .unwrap();
}

#[test]
fn registered_prql_queries_typed_rows_and_exact_grouped_totals_after_offline_merge() {
    let mut seed = Ledger::new();
    seed.add_account("cash", Currency::new("RUB").unwrap())
        .unwrap();
    seed.add_account("europe", Currency::new("EUR").unwrap())
        .unwrap();
    let mut right = seed.fork();
    let runtime = Runtime::launch(
        vec![query_plugin(), budget_query_plugin(), budget_plugin(seed)],
        &["budget", "budget-query", "query"],
    )
    .unwrap();
    let services = runtime.services();
    let query = services.get::<Query>().unwrap();
    let left = services.get::<Budget>().unwrap();

    record(
        &mut left.borrow_mut(),
        "one",
        "cash",
        "Кафе 'Север'",
        "RUB",
        i64::MAX,
    );
    record(
        &mut left.borrow_mut(),
        "two",
        "europe",
        "Кафе 'Север'",
        "EUR",
        722,
    );
    let detailed = query
        .execute_registered(
            services,
            r#"
        from expenses
        filter currency == "RUB"
        select {id, account, category, amount_minor}
    "#,
        )
        .unwrap();
    assert_eq!(
        detailed.columns,
        ["id", "account", "category", "amount_minor"]
    );
    assert_eq!(
        detailed.rows,
        vec![vec![
            Value::Str("one".into()),
            Value::Str("cash".into()),
            Value::Str("Кафе 'Север'".into()),
            Value::I128(i128::from(i64::MAX))
        ]]
    );
    assert!(detailed.sql.contains("WHERE"));

    let before = query.execute_registered(services, EXPENSE_TOTALS).unwrap();
    assert_eq!(before.columns, ["category", "currency", "total_minor"]);
    assert_eq!(before.rows[1][2], Value::I128(i128::from(i64::MAX)));
    record(&mut right, "three", "cash", "Кафе 'Север'", "RUB", 23);
    record(&mut right, "four", "cash", "Транспорт", "RUB", 100);
    left.borrow_mut().merge(&mut right).unwrap();
    let after = query.execute_registered(services, EXPENSE_TOTALS).unwrap();
    assert!(after.sql.contains("GROUP BY"));
    assert_eq!(
        after.rows,
        vec![
            vec![
                Value::Str("Кафе 'Север'".into()),
                Value::Str("EUR".into()),
                Value::I128(722)
            ],
            vec![
                Value::Str("Кафе 'Север'".into()),
                Value::Str("RUB".into()),
                Value::I128(i128::from(i64::MAX) + 23)
            ],
            vec![
                Value::Str("Транспорт".into()),
                Value::Str("RUB".into()),
                Value::I128(100)
            ],
        ]
    );
}

#[test]
fn unrelated_plugin_registers_its_own_typed_table() {
    let places = ServicePlugin::new("places", |context| {
        context.contribute(
            "places",
            TableProvider::new(|| {
                Ok(Table {
                    name: "places",
                    columns: vec![
                        Column {
                            name: "name",
                            kind: ColumnType::Text,
                        },
                        Column {
                            name: "active",
                            kind: ColumnType::Bool,
                        },
                    ],
                    rows: vec![
                        vec![Value::Str("Москва".into()), Value::Bool(true)],
                        vec![Value::Str("Париж".into()), Value::Bool(false)],
                    ],
                })
            }),
        )
    })
    .contributes::<TableProvider>();
    let runtime = Runtime::launch(vec![query_plugin(), places], &["query", "places"]).unwrap();
    let services = runtime.services();
    let report = services
        .get::<Query>()
        .unwrap()
        .execute_registered(services, "from places | filter active | select name")
        .unwrap();
    assert_eq!(report.columns, ["name"]);
    assert_eq!(report.rows, vec![vec![Value::Str("Москва".into())]]);
}
