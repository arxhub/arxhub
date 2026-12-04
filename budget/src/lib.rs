use arx_core::runtime::ServicePlugin;
use automerge::{AutoCommit, ROOT, ReadDoc, transaction::Transactable};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::{
    cell::{Ref, RefCell, RefMut},
    fmt,
    rc::Rc,
};
mod purchase;
pub use purchase::{Date, Month, Place, Purchase, PurchasePlace, PurchaseRecord, PurchaseRow};

#[cfg(feature = "shared")]
mod format;
#[cfg(feature = "shared")]
pub use format::budget_format_plugin;
#[cfg(feature = "query")]
mod query;
#[cfg(feature = "query")]
pub use query::{EXPENSE_TOTALS, budget_query_plugin};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("multiple distinct records use the id {0}")]
    Conflict(String),
    #[error(transparent)]
    Automerge(#[from] automerge::AutomergeError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

const LEDGER_FILE_VERSION: &[u8] = b"ARXB\x01";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Currency(String);

impl Currency {
    pub fn new(code: &str) -> Result<Self> {
        if code.len() != 3 || !code.bytes().all(|byte| byte.is_ascii_uppercase()) {
            return Err(Error::Invalid(
                "currency must be a three-letter uppercase code",
            ));
        }
        Ok(Self(code.into()))
    }

    pub fn code(&self) -> &str {
        &self.0
    }

    // Same currency precision as the existing Budget parser's Intl.NumberFormat.
    pub fn digits(&self) -> u32 {
        match self.code() {
            "ADP" | "AFN" | "ALL" | "BIF" | "BYR" | "CLP" | "DJF" | "ESP" | "GNF" | "IQD"
            | "IRR" | "ISK" | "ITL" | "JPY" | "KMF" | "KPW" | "KRW" | "LAK" | "LBP" | "LUF"
            | "MGA" | "MGF" | "MMK" | "MRO" | "PYG" | "RSD" | "RWF" | "SLL" | "SOS" | "STD"
            | "SYP" | "TMM" | "TRL" | "UGX" | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF"
            | "YER" | "ZMK" | "ZWD" => 0,
            "BHD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
            "CLF" | "UYW" => 4,
            _ => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Money {
    minor: i64,
    currency: Currency,
}

impl Money {
    pub fn new(minor: i64, currency: Currency) -> Result<Self> {
        Currency::new(currency.code())?;
        if minor <= 0 {
            return Err(Error::Invalid("a transaction amount must be positive"));
        }
        Ok(Self { minor, currency })
    }

    pub fn parse(input: &str, currency: Currency) -> Result<Self> {
        let input = input.trim();
        let input = input.strip_prefix('+').unwrap_or(input);
        let (whole, fraction) = match input.split_once(['.', ',']) {
            Some((whole, fraction)) if !fraction.is_empty() => (whole, fraction),
            Some(_) => return Err(Error::Invalid("invalid decimal amount")),
            None => (input, ""),
        };
        if whole.is_empty()
            || !whole
                .bytes()
                .chain(fraction.bytes())
                .all(|byte| byte.is_ascii_digit())
        {
            return Err(Error::Invalid("invalid decimal amount"));
        }
        let digits = currency.digits();
        if fraction.len() > digits as usize {
            return Err(Error::Invalid("amount exceeds currency precision"));
        }
        let overflow = || Error::Invalid("amount exceeds minor-unit range");
        let whole = whole.parse::<i64>().map_err(|_| overflow())?;
        let fraction_value = if fraction.is_empty() {
            0
        } else {
            fraction.parse::<i64>().map_err(|_| overflow())?
        };
        let minor = whole
            .checked_mul(10i64.pow(digits))
            .and_then(|value| {
                value.checked_add(fraction_value * 10i64.pow(digits - fraction.len() as u32))
            })
            .ok_or_else(overflow)?;
        Self::new(minor, currency)
    }

    pub fn minor(&self) -> i64 {
        self.minor
    }

    pub fn currency(&self) -> &Currency {
        &self.currency
    }

    fn validate(&self) -> Result<()> {
        Self::new(self.minor, self.currency.clone())?;
        Ok(())
    }
}

impl fmt::Display for Money {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.currency.digits();
        let scale = 10u64.pow(digits);
        let magnitude = self.minor.unsigned_abs();
        if self.minor.is_negative() {
            out.write_str("-")?;
        }
        write!(out, "{}", magnitude / scale)?;
        if digits > 0 {
            write!(
                out,
                ".{:0width$}",
                magnitude % scale,
                width = digits as usize
            )?;
        }
        write!(out, " {}", self.currency.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transaction {
    Expense {
        account: String,
        category: String,
        amount: Money,
    },
    Purchase(PurchaseRecord),
    Transfer {
        from: String,
        to: String,
        amount: Money,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpenseRow {
    pub id: String,
    pub account: String,
    pub category: String,
    pub amount: Money,
}

pub trait ExpenseProvider {
    fn expenses(&self) -> Result<Vec<ExpenseRow>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Balance {
    pub account: String,
    pub currency: Currency,
    pub minor: i128,
}

#[derive(Default)]
pub struct Ledger {
    doc: AutoCommit,
}

#[derive(Clone)]
pub struct Budget(Rc<RefCell<Ledger>>);

impl Budget {
    pub fn borrow(&self) -> Ref<'_, Ledger> {
        self.0.borrow()
    }

    pub fn borrow_mut(&self) -> RefMut<'_, Ledger> {
        self.0.borrow_mut()
    }
}

pub fn budget_plugin(ledger: Ledger) -> ServicePlugin {
    ServicePlugin::new("budget", move |context| {
        context.publish(Budget(Rc::new(RefCell::new(ledger))))
    })
    .provides::<Budget>()
}

impl Ledger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load(data: &[u8]) -> Result<Self> {
        Ok(Self {
            doc: AutoCommit::load(data)?,
        })
    }

    pub fn save(&mut self) -> Vec<u8> {
        self.doc.save()
    }

    pub fn load_file(bytes: &[u8]) -> Result<Self> {
        let payload = bytes
            .strip_prefix(LEDGER_FILE_VERSION)
            .ok_or(Error::Invalid("invalid or unsupported .arxb file"))?;
        let ledger = Self::load(payload)?;
        if !ledger.doc.get_missing_deps(&[]).is_empty() {
            return Err(Error::Invalid(".arxb file is missing transaction history"));
        }
        Ok(ledger)
    }

    pub fn save_file(&mut self) -> Vec<u8> {
        [LEDGER_FILE_VERSION, self.save().as_slice()].concat()
    }

    pub fn fork(&mut self) -> Self {
        Self {
            doc: self.doc.fork(),
        }
    }

    pub fn merge(&mut self, peer: &mut Self) -> Result<()> {
        self.doc.merge(&mut peer.doc)?;
        Ok(())
    }

    pub fn absorb(&mut self, changes: &[u8]) -> Result<()> {
        self.doc.load_incremental(changes)?;
        Ok(())
    }

    pub fn add_account(&mut self, id: &str, currency: Currency) -> Result<bool> {
        validate_id(id)?;
        Currency::new(currency.code())?;
        self.put_once(&format!("account:{id}"), &currency)
    }

    pub fn post(&mut self, id: &str, transaction: &Transaction) -> Result<bool> {
        validate_id(id)?;
        self.validate(transaction)?;
        let key = format!("transaction:{id}");
        if let Transaction::Purchase(record) = transaction
            && self.record::<Transaction>(&key)?.is_none()
        {
            record.check_place(self)?;
        }
        // One immutable operation contains both sides of a transfer.
        self.put_once(&key, transaction)
    }

    pub fn transactions(&self) -> Result<BTreeMap<String, Transaction>> {
        self.doc
            .keys(ROOT)
            .filter_map(|key| key.strip_prefix("transaction:").map(|id| id.to_owned()))
            .map(|id| {
                let tx = self
                    .record(&format!("transaction:{id}"))?
                    .ok_or(Error::Invalid("empty transaction record"))?;
                self.validate(&tx)?;
                Ok((id, tx))
            })
            .collect()
    }

    pub fn balances(&self) -> Result<Vec<Balance>> {
        let mut balances = self
            .accounts()?
            .into_iter()
            .map(|(account, currency)| {
                (
                    account.clone(),
                    Balance {
                        account,
                        currency,
                        minor: 0,
                    },
                )
            })
            .collect();
        for transaction in self.transactions()?.into_values() {
            match transaction {
                Transaction::Expense {
                    account, amount, ..
                } => {
                    update_balance(&mut balances, &account, -i128::from(amount.minor()))?;
                }
                Transaction::Purchase(record) => {
                    let (account, amount) = record.account_amount();
                    update_balance(&mut balances, account, -i128::from(amount.minor()))?;
                }
                Transaction::Transfer { from, to, amount } => {
                    update_balance(&mut balances, &from, -i128::from(amount.minor()))?;
                    update_balance(&mut balances, &to, i128::from(amount.minor()))?;
                }
            }
        }
        Ok(balances.into_values().collect())
    }

    pub fn accounts(&self) -> Result<BTreeMap<String, Currency>> {
        self.doc
            .keys(ROOT)
            .filter_map(|key| key.strip_prefix("account:").map(str::to_owned))
            .map(|id| Ok((id.clone(), self.account(&id)?)))
            .collect()
    }

    /// Retains every competing payload for review; a conflicted operation cannot silently enter totals.
    pub fn transaction_candidates(&self, id: &str) -> Result<Vec<Transaction>> {
        self.candidates(&format!("transaction:{id}"))
    }

    fn validate(&self, transaction: &Transaction) -> Result<()> {
        match transaction {
            Transaction::Expense {
                account,
                category,
                amount,
            } => {
                if category.trim().is_empty() {
                    return Err(Error::Invalid("expense category is required"));
                }
                self.validate_amount(account, amount)?;
            }
            Transaction::Purchase(record) => record.validate(self)?,
            Transaction::Transfer { from, to, amount } => {
                if from == to {
                    return Err(Error::Invalid("transfer accounts must differ"));
                }
                self.validate_amount(from, amount)?;
                self.validate_amount(to, amount)?;
            }
        }
        Ok(())
    }

    fn validate_amount(&self, account: &str, amount: &Money) -> Result<()> {
        amount.validate()?;
        if self.account(account)? != *amount.currency() {
            return Err(Error::Invalid("account and transaction currencies differ"));
        }
        Ok(())
    }

    fn account(&self, account: &str) -> Result<Currency> {
        let currency: Currency = self
            .record(&format!("account:{account}"))?
            .ok_or(Error::Invalid("account was not found"))?;
        Currency::new(currency.code())
    }

    fn put_once<T: DeserializeOwned + Serialize + PartialEq>(
        &mut self,
        key: &str,
        value: &T,
    ) -> Result<bool> {
        if let Some(existing) = self.record(key)? {
            if value == &existing {
                return Ok(false);
            }
            return Err(Error::Conflict(key.into()));
        }
        self.doc.put(ROOT, key, serde_json::to_string(value)?)?;
        self.doc.commit();
        Ok(true)
    }

    fn record<T: DeserializeOwned + PartialEq>(&self, key: &str) -> Result<Option<T>> {
        let mut candidates = self.candidates(key)?.into_iter();
        let first = candidates.next();
        if candidates.any(|candidate| first.as_ref() != Some(&candidate)) {
            return Err(Error::Conflict(key.into()));
        }
        Ok(first)
    }

    fn candidates<T: DeserializeOwned>(&self, key: &str) -> Result<Vec<T>> {
        self.doc
            .get_all(ROOT, key)?
            .into_iter()
            .map(|(value, _)| {
                let raw = value
                    .as_str()
                    .ok_or(Error::Invalid("ledger operation is not a JSON scalar"))?;
                Ok(serde_json::from_str(raw)?)
            })
            .collect()
    }
}

impl ExpenseProvider for Ledger {
    fn expenses(&self) -> Result<Vec<ExpenseRow>> {
        Ok(self
            .purchases()?
            .into_iter()
            .map(|row| ExpenseRow {
                id: row.id,
                account: row.account,
                // This older projection has a string column. Typed reads keep the absence.
                category: row.category.unwrap_or_default(),
                amount: row.amount,
            })
            .collect())
    }
}

fn update_balance(
    balances: &mut BTreeMap<String, Balance>,
    account: &str,
    minor: i128,
) -> Result<()> {
    let balance = balances
        .get_mut(account)
        .ok_or(Error::Invalid("account was not found"))?;
    balance.minor = balance
        .minor
        .checked_add(minor)
        .ok_or(Error::Invalid("balance overflow"))?;
    Ok(())
}

fn validate_id(id: &str) -> Result<()> {
    if id.trim().is_empty() || id.len() > 256 {
        return Err(Error::Invalid("id must contain between 1 and 256 bytes"));
    }
    Ok(())
}
