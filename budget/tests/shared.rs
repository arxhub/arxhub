#![cfg(all(feature = "shared", not(target_arch = "wasm32")))]

use arx_budget::{
    Currency, Date, Ledger, Money, Place, Purchase, PurchasePlace, budget_format_plugin,
};
use arx_collaboration::{Checkout, FormatRegistry, Replica, format_registry_plugin};
use arx_core::runtime::Runtime;
use std::fs;

#[test]
fn replacing_a_working_ledger_with_unrelated_history_keeps_both_versions() {
    let runtime = Runtime::launch(
        vec![format_registry_plugin(), budget_format_plugin()],
        &["object-formats", "budget-format"],
    )
    .unwrap();
    let formats = runtime.services().get::<FormatRegistry>().unwrap().clone();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("budget.arxb");

    let mut initial = Ledger::new();
    initial
        .add_account("cash", Currency::new("RUB").unwrap())
        .unwrap();
    let original = initial.save_file();
    fs::write(&path, &original).unwrap();
    let mut checkout = Checkout::open_with_formats(directory.path(), formats).unwrap();
    assert!(checkout.reconcile().unwrap().is_empty());
    let id = checkout
        .replica()
        .resolve_path("budget.arxb")
        .unwrap()
        .unwrap()
        .id;

    let mut unrelated = Ledger::new();
    unrelated
        .add_account("different", Currency::new("EUR").unwrap())
        .unwrap();
    let replacement = unrelated.save_file();
    fs::write(&path, &replacement).unwrap();

    let conflicts = checkout.reconcile().unwrap();
    assert_eq!(conflicts.len(), 1);
    assert!(conflicts[0].reason.contains("does not descend"));
    assert!(checkout.materialize().is_err());
    assert_eq!(fs::read(&path).unwrap(), replacement);
    let canonical = checkout.replica().file(&id).unwrap();
    assert_eq!(
        Ledger::load_file(&canonical).unwrap().balances().unwrap()[0].account,
        "cash"
    );
}

#[test]
fn shared_arxb_merges_the_same_offline_purchase_and_its_place_once() {
    let runtime = Runtime::launch(
        vec![format_registry_plugin(), budget_format_plugin()],
        &["object-formats", "budget-format"],
    )
    .unwrap();
    let formats = runtime.services().get::<FormatRegistry>().unwrap().clone();
    let rub = Currency::new("RUB").unwrap();
    let mut ledger = Ledger::new();
    ledger.add_account("cash", rub.clone()).unwrap();
    let mut first = Replica::with_formats(formats);
    let id = first.create("budget.arxb", &ledger.save_file()).unwrap();
    let mut second = first.fork();
    let place = Place {
        id: "cafe".into(),
        name: "Кафе у вокзала".into(),
        category: Some("Еда".into()),
    };
    let draft = Purchase {
        account: "cash".into(),
        amount: Money::new(825, rub).unwrap(),
        date: Date::parse("2024-02-29").unwrap(),
        place: PurchasePlace::New(place.clone()),
        category: None,
    };
    for replica in [&mut first, &mut second] {
        let mut ledger = Ledger::load_file(&replica.file(&id).unwrap()).unwrap();
        assert!(ledger.confirm_purchase("stable-draft", &draft).unwrap());
        replica.apply_external(&id, &ledger.save_file()).unwrap();
    }
    first.merge(&mut second).unwrap();
    second.merge(&mut first).unwrap();
    for replica in [&first, &second] {
        let mut ledger = Ledger::load_file(&replica.file(&id).unwrap()).unwrap();
        assert!(!ledger.confirm_purchase("stable-draft", &draft).unwrap());
        assert_eq!(ledger.purchases().unwrap().len(), 1);
        assert_eq!(ledger.places().unwrap(), std::slice::from_ref(&place));
        assert_eq!(ledger.balances().unwrap()[0].minor, -825);
    }
}
