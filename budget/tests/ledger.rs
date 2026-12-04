use arx_budget::{
    Currency, Date, Error, ExpenseProvider, Ledger, Money, Month, Place, Purchase, PurchasePlace,
    Transaction,
};

#[test]
fn repeated_offline_transfer_posts_both_sides_exactly_once() {
    let rub = Currency::new("RUB").unwrap();
    let mut left = Ledger::new();
    left.add_account("cash", rub.clone()).unwrap();
    left.add_account("bank", rub.clone()).unwrap();
    let mut right = left.fork();
    let transfer = Transaction::Transfer {
        from: "cash".into(),
        to: "bank".into(),
        amount: Money::new(i64::MAX, rub.clone()).unwrap(),
    };

    assert!(left.post("duplicate-key", &transfer).unwrap());
    assert!(!left.post("duplicate-key", &transfer).unwrap());
    assert!(right.post("duplicate-key", &transfer).unwrap());
    left.merge(&mut right).unwrap();
    right.merge(&mut left).unwrap();
    assert_eq!(left.transactions().unwrap().len(), 1);
    let balances = left.balances().unwrap();
    assert_eq!(balances, right.balances().unwrap());
    assert_eq!(balances[0].minor, i128::from(i64::MAX));
    assert_eq!(balances[1].minor, -i128::from(i64::MAX));
    assert!(balances.iter().all(|balance| balance.currency == rub));
    assert!(left.expenses().unwrap().is_empty());

    assert!(left.post("next-transfer", &transfer).unwrap());
    let saved = left.save();
    let restored = Ledger::load(&saved).unwrap();
    assert_eq!(restored.transactions().unwrap().len(), 2);
    assert_eq!(
        restored.balances().unwrap()[0].minor,
        i128::from(i64::MAX) * 2
    );
}

#[test]
fn invalid_currency_and_competing_id_neither_half_post_nor_silently_double_count() {
    let rub = Currency::new("RUB").unwrap();
    let eur = Currency::new("EUR").unwrap();
    let mut left = Ledger::new();
    left.add_account("cash", rub.clone()).unwrap();
    left.add_account("bank", rub.clone()).unwrap();
    left.add_account("europe", eur).unwrap();
    let transfer = |to: &str, minor| Transaction::Transfer {
        from: "cash".into(),
        to: to.into(),
        amount: Money::new(minor, rub.clone()).unwrap(),
    };
    assert!(left.post("bad", &transfer("europe", 100)).is_err());
    assert!(left.transactions().unwrap().is_empty());
    assert!(
        left.balances()
            .unwrap()
            .iter()
            .all(|balance| balance.minor == 0)
    );

    let mut right = left.fork();
    left.post("collision", &transfer("bank", 10)).unwrap();
    right.post("collision", &transfer("bank", 15)).unwrap();
    left.merge(&mut right).unwrap();
    assert!(matches!(left.balances(), Err(Error::Conflict(_))));
    assert_eq!(left.transaction_candidates("collision").unwrap().len(), 2);
    assert_eq!(
        Ledger::load(&left.save())
            .unwrap()
            .transaction_candidates("collision")
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn amount_input_uses_exact_minor_units_at_each_currency_precision() {
    let parse = |value, code| Money::parse(value, Currency::new(code).unwrap());
    assert_eq!(parse(" +000123,4 ", "RUB").unwrap().minor(), 12340);
    assert_eq!(parse("12", "JPY").unwrap().minor(), 12);
    assert_eq!(parse("0.001", "KWD").unwrap().minor(), 1);
    assert_eq!(parse("0.0001", "CLF").unwrap().minor(), 1);
    assert_eq!(parse("450", "RUB").unwrap().to_string(), "450.00 RUB");
    assert_eq!(parse("12", "JPY").unwrap().to_string(), "12 JPY");
    assert_eq!(parse("0.001", "KWD").unwrap().to_string(), "0.001 KWD");
    assert_eq!(
        parse("92233720368547758.07", "EUR").unwrap().minor(),
        i64::MAX
    );
    for (input, code) in [
        ("12,0", "JPY"),
        ("92233720368547758.08", "EUR"),
        ("+0", "RUB"),
        ("-1,01", "RUB"),
        ("12.3,4", "RUB"),
        ("1e3", "RUB"),
        ("1.", "RUB"),
    ] {
        assert!(parse(input, code).is_err(), "{input} {code}");
    }
}

fn purchase(date: &str, place: PurchasePlace) -> Purchase {
    Purchase {
        account: "cash".into(),
        amount: Money::parse("8,25", Currency::new("RUB").unwrap()).unwrap(),
        date: Date::parse(date).unwrap(),
        place,
        category: None,
    }
}

fn cafe() -> Place {
    Place {
        id: "cafe".into(),
        name: "Кафе у вокзала".into(),
        category: Some("Еда".into()),
    }
}

#[test]
fn legacy_spending_stays_undated_and_month_boundaries_are_exact() {
    use automerge::{AutoCommit, ROOT, transaction::Transactable};

    let mut old = AutoCommit::new();
    old.put(ROOT, "account:cash", r#""RUB""#).unwrap();
    old.put(ROOT, "transaction:legacy", r#"{"Expense":{"account":"cash","category":"Еда","amount":{"minor":100,"currency":"RUB"}}}"#).unwrap();
    let old = [b"ARXB\x01".as_slice(), old.save().as_slice()].concat();
    let mut ledger = Ledger::load_file(&old).unwrap();
    assert_eq!(ledger.accounts().unwrap()["cash"].code(), "RUB");
    let legacy = ledger.purchase("legacy").unwrap().unwrap();
    assert_eq!((legacy.date, legacy.place_id), (None, None));
    assert_eq!(ledger.balances().unwrap()[0].minor, -100);
    assert!(
        ledger
            .confirm_purchase("leap", &purchase("2024-02-29", PurchasePlace::None))
            .unwrap()
    );
    assert!(
        ledger
            .confirm_purchase("march", &purchase("2024-03-01", PurchasePlace::None))
            .unwrap()
    );
    assert_eq!(ledger.purchase("leap").unwrap().unwrap().category, None);
    let february = ledger
        .purchases_in_month(Month::parse("2024-02").unwrap())
        .unwrap();
    assert_eq!(
        february
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        ["leap"]
    );
    assert_eq!(ledger.purchases().unwrap().len(), 3);
    assert!(Date::parse("2023-02-29").is_err());
    assert!(Date::parse("1900-02-29").is_err());
    assert!(Date::parse("2000-02-29").is_ok());
    assert!(Month::parse("2024-13").is_err());
}

#[test]
fn new_place_and_purchase_commit_once_and_keep_the_original_category() {
    let mut left = Ledger::new();
    left.add_account("cash", Currency::new("RUB").unwrap())
        .unwrap();
    let mut right = left.fork();
    let draft = purchase("2024-02-29", PurchasePlace::New(cafe()));

    let mut invalid = draft.clone();
    invalid.account = "missing".into();
    let before = left.save_file();
    assert!(left.confirm_purchase("draft", &invalid).is_err());
    assert_eq!(left.save_file(), before);
    assert!(left.place("cafe").unwrap().is_none());
    assert!(left.purchase("draft").unwrap().is_none());

    assert!(left.confirm_purchase("draft", &draft).unwrap());
    assert!(!left.confirm_purchase("draft", &draft).unwrap());
    assert!(right.confirm_purchase("draft", &draft).unwrap());
    left.merge(&mut right).unwrap();
    left.merge(&mut right).unwrap();
    assert_eq!(left.balances().unwrap()[0].minor, -825);
    assert_eq!(left.places().unwrap(), [cafe()]);
    assert_eq!(
        left.purchase("draft").unwrap().unwrap().place_id.as_deref(),
        Some("cafe")
    );

    let mut renamed = cafe();
    renamed.name = "Кафе «Перрон»".into();
    renamed.category = Some("Кофе".into());
    assert!(left.update_place(&renamed).unwrap());
    let mut left = Ledger::load_file(&left.save_file()).unwrap();
    assert_eq!(left.place("cafe").unwrap(), Some(renamed));
    assert!(!left.confirm_purchase("draft", &draft).unwrap());
    let later = purchase("2024-03-01", PurchasePlace::Existing("cafe".into()));
    assert!(left.confirm_purchase("later", &later).unwrap());
    assert_eq!(
        left.purchase("draft").unwrap().unwrap().category.as_deref(),
        Some("Еда")
    );
    assert_eq!(
        left.purchase("later").unwrap().unwrap().category.as_deref(),
        Some("Кофе")
    );
}

#[test]
fn conflicting_purchases_leave_both_candidates_for_review() {
    let mut left = Ledger::new();
    left.add_account("cash", Currency::new("RUB").unwrap())
        .unwrap();
    let mut right = left.fork();
    let mut remote_place = cafe();
    remote_place.name = "Другое кафе".into();
    left.confirm_purchase("id", &purchase("2024-02-29", PurchasePlace::New(cafe())))
        .unwrap();
    right
        .confirm_purchase(
            "id",
            &purchase("2024-02-29", PurchasePlace::New(remote_place)),
        )
        .unwrap();
    left.merge(&mut right).unwrap();
    let restored = Ledger::load_file(&left.save_file()).unwrap();
    assert!(matches!(restored.purchase("id"), Err(Error::Conflict(_))));
    assert!(matches!(restored.places(), Err(Error::Conflict(_))));
    assert_eq!(restored.transaction_candidates("id").unwrap().len(), 2);
}

#[cfg(feature = "query")]
#[test]
fn prql_projects_absent_fields_without_changing_categorized_totals() {
    use arx_budget::{EXPENSE_TOTALS, budget_plugin, budget_query_plugin};
    use arx_core::runtime::Runtime;
    use arx_query::{Query, Value, query_plugin};

    let mut ledger = Ledger::new();
    ledger
        .add_account("cash", Currency::new("RUB").unwrap())
        .unwrap();
    ledger
        .confirm_purchase("a", &purchase("2024-02-29", PurchasePlace::New(cafe())))
        .unwrap();
    ledger
        .confirm_purchase("b", &purchase("2024-02-29", PurchasePlace::None))
        .unwrap();
    let runtime = Runtime::launch(
        vec![query_plugin(), budget_query_plugin(), budget_plugin(ledger)],
        &["query", "budget", "budget-query"],
    )
    .unwrap();
    let services = runtime.services();
    let query = services.get::<Query>().unwrap();
    let report = query.execute_registered(services, EXPENSE_TOTALS).unwrap();
    assert!(report.rows.contains(&vec![
        Value::Null,
        Value::Str("RUB".into()),
        Value::I128(825)
    ]));
    assert!(report.rows.contains(&vec![
        Value::Str("Еда".into()),
        Value::Str("RUB".into()),
        Value::I128(825)
    ]));
    let detail = query
        .execute_registered(
            services,
            r#"from expenses | filter month == "2024-02" | select {id, place_id} | sort id"#,
        )
        .unwrap();
    assert_eq!(
        detail.rows,
        [
            vec![Value::Str("a".into()), Value::Str("cafe".into())],
            vec![Value::Str("b".into()), Value::Null]
        ]
    );
    let places = query
        .execute_registered(services, "from places | select {id, name}")
        .unwrap();
    assert_eq!(
        places.rows,
        [vec![
            Value::Str("cafe".into()),
            Value::Str("Кафе у вокзала".into())
        ]]
    );
}
