use arx_budget::{
    Budget, Currency, EXPENSE_TOTALS, Ledger, Money, Transaction, budget_plugin,
    budget_query_plugin,
};
use arx_core::runtime::Runtime;
use arx_query::{Query, Value, query_plugin};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rub = Currency::new("RUB")?;
    let mut ledger = Ledger::new();
    ledger.add_account("cash", rub.clone())?;
    ledger.add_account("bank", rub.clone())?;
    let mut offline = ledger.fork();
    let runtime = Runtime::launch(
        vec![query_plugin(), budget_query_plugin(), budget_plugin(ledger)],
        &["budget", "budget-query", "query"],
    )?;
    let services = runtime.services();
    let query = services.get::<Query>()?;
    let budget = services.get::<Budget>()?;

    let transfer = Transaction::Transfer {
        from: "cash".into(),
        to: "bank".into(),
        amount: Money::new(1_000, rub.clone())?,
    };
    budget.borrow_mut().post("transfer-01", &transfer)?;
    offline.post("transfer-01", &transfer)?;
    let expense = |minor| -> arx_budget::Result<Transaction> {
        Ok(Transaction::Expense {
            account: "cash".into(),
            category: "Кафе".into(),
            amount: Money::new(minor, rub.clone())?,
        })
    };
    budget.borrow_mut().post("coffee", &expense(290)?)?;
    offline.post("lunch", &expense(475)?)?;

    let rows = "from expenses | select {id, category, currency, amount_minor} | sort id";
    let before = query.execute_registered(services, EXPENSE_TOTALS)?;
    println!("Группировка до обмена: {:?}", before.rows);
    budget.borrow_mut().absorb(&offline.save())?;
    let report = query.execute_registered(services, rows)?;
    println!("Строки: {:?}", report.rows);
    let after = query.execute_registered(services, EXPENSE_TOTALS)?;
    println!("SQL, скомпилированный из PRQL:\n{}", after.sql);
    println!("Группировка после обмена: {:?}", after.rows);
    for balance in budget.borrow().balances()? {
        println!(
            "{}: {} {} (минимальные единицы)",
            balance.account,
            balance.minor,
            balance.currency.code()
        );
    }
    assert_eq!(before.rows[0][2], Value::I128(290));
    assert_eq!(after.rows[0][2], Value::I128(765));
    assert_eq!(budget.borrow().transactions()?.len(), 3);
    if let Some(path) = std::env::args_os().nth(1) {
        use std::{fs::OpenOptions, io::Write};
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(&budget.borrow_mut().save_file())?;
    }
    Ok(())
}
