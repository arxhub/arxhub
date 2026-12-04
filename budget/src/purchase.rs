use crate::{Error, Ledger, Money, Result, Transaction, validate_id};
use automerge::{ROOT, ReadDoc, transaction::Transactable};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Month {
    year: u16,
    month: u8,
}

impl Month {
    pub fn parse(value: &str) -> Result<Self> {
        let invalid = || Error::Invalid("month must be YYYY-MM");
        let (year, month) = value.split_once('-').ok_or_else(invalid)?;
        let year = digits::<u16>(year, 4)
            .filter(|year| *year != 0)
            .ok_or_else(invalid)?;
        let month = digits::<u8>(month, 2)
            .filter(|month| (1..=12).contains(month))
            .ok_or_else(invalid)?;
        Ok(Self { year, month })
    }
}

impl fmt::Display for Month {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{:04}-{:02}", self.year, self.month)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Date {
    month: Month,
    day: u8,
}

impl Date {
    pub fn parse(value: &str) -> Result<Self> {
        let invalid = || Error::Invalid("date must be a valid YYYY-MM-DD");
        let (month, day) = value.rsplit_once('-').ok_or_else(invalid)?;
        let month = Month::parse(month).map_err(|_| invalid())?;
        let year = month.year;
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let last = match month.month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        let day = digits::<u8>(day, 2)
            .filter(|day| (1..=last).contains(day))
            .ok_or_else(invalid)?;
        Ok(Self { month, day })
    }

    pub fn month(self) -> Month {
        self.month
    }
}

impl fmt::Display for Date {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}-{:02}", self.month, self.day)
    }
}

impl TryFrom<String> for Date {
    type Error = Error;

    fn try_from(value: String) -> Result<Self> {
        Self::parse(&value)
    }
}

impl From<Date> for String {
    fn from(date: Date) -> Self {
        date.to_string()
    }
}

fn digits<T: std::str::FromStr>(input: &str, width: usize) -> Option<T> {
    if input.len() == width && input.bytes().all(|byte| byte.is_ascii_digit()) {
        return input.parse().ok();
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub category: Option<String>,
}

impl Place {
    fn validate(&self) -> Result<()> {
        validate_id(&self.id)?;
        if self.name.trim().is_empty() {
            return Err(Error::Invalid("place name is required"));
        }
        validate_category(self.category.as_deref())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PurchasePlace {
    None,
    Existing(String),
    New(Place),
}

impl PurchasePlace {
    fn id(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Existing(id) => Some(id),
            Self::New(place) => Some(&place.id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Purchase {
    pub account: String,
    pub amount: Money,
    pub date: Date,
    pub place: PurchasePlace,
    /// An explicit category overrides the place's default.
    pub category: Option<String>,
}

/// Stored in one immutable operation, including the initial place and the chosen category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseRecord {
    draft: Purchase,
    category: Option<String>,
}

impl PurchaseRecord {
    pub(super) fn validate(&self, ledger: &Ledger) -> Result<()> {
        validate_category(self.draft.category.as_deref())?;
        validate_category(self.category.as_deref())?;
        if let Some(id) = self.draft.place.id() {
            validate_id(id)?;
        }
        if let PurchasePlace::New(place) = &self.draft.place {
            place.validate()?;
        }
        let expected = match (&self.draft.place, &self.draft.category) {
            (_, Some(category)) => Some(category),
            (PurchasePlace::New(place), None) => place.category.as_ref(),
            (PurchasePlace::None, None) => None,
            (PurchasePlace::Existing(_), None) => self.category.as_ref(),
        };
        if self.category.as_ref() != expected {
            return Err(Error::Invalid("invalid snapshot of the purchase category"));
        }
        ledger.validate_amount(&self.draft.account, &self.draft.amount)
    }

    pub(super) fn account_amount(&self) -> (&str, &Money) {
        (&self.draft.account, &self.draft.amount)
    }

    pub(super) fn check_place(&self, ledger: &Ledger) -> Result<()> {
        ledger.purchase_place(&self.draft.place)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseRow {
    pub id: String,
    pub account: String,
    pub amount: Money,
    pub date: Option<Date>,
    pub place_id: Option<String>,
    pub category: Option<String>,
}

impl PurchaseRow {
    fn from_transaction(id: String, transaction: Transaction) -> Option<Self> {
        match transaction {
            Transaction::Expense {
                account,
                category,
                amount,
            } => Some(Self {
                id,
                account,
                amount,
                date: None,
                place_id: None,
                category: Some(category),
            }),
            Transaction::Purchase(record) => {
                let draft = record.draft;
                let place_id = draft.place.id().map(str::to_owned);
                Some(Self {
                    id,
                    account: draft.account,
                    amount: draft.amount,
                    date: Some(draft.date),
                    place_id,
                    category: record.category,
                })
            }
            Transaction::Transfer { .. } => None,
        }
    }
}

impl Ledger {
    pub fn confirm_purchase(&mut self, id: &str, draft: &Purchase) -> Result<bool> {
        validate_id(id)?;
        let key = format!("transaction:{id}");
        if let Some(existing) = self.record::<Transaction>(&key)? {
            return if matches!(existing, Transaction::Purchase(record) if record.draft == *draft) {
                Ok(false)
            } else {
                Err(Error::Conflict(key))
            };
        }
        let place = self.purchase_place(&draft.place)?;
        let category = draft
            .category
            .clone()
            .or_else(|| place.and_then(|place| place.category));
        let record = PurchaseRecord {
            draft: draft.clone(),
            category,
        };
        record.validate(self)?;
        // The new place and expense share the same CRDT scalar and conflict together.
        self.put_once(&key, &Transaction::Purchase(record))
    }

    pub fn add_place(&mut self, place: &Place) -> Result<bool> {
        place.validate()?;
        if let Some(existing) = self.place(&place.id)? {
            return if existing == *place {
                Ok(false)
            } else {
                Err(Error::Conflict(format!("place:{}", place.id)))
            };
        }
        self.put_once(&format!("place:{}", place.id), place)
    }

    pub fn update_place(&mut self, place: &Place) -> Result<bool> {
        place.validate()?;
        let existing = self
            .place(&place.id)?
            .ok_or(Error::Invalid("place was not found"))?;
        if existing == *place {
            return Ok(false);
        }
        self.doc.put(
            ROOT,
            format!("place-update:{}", place.id),
            serde_json::to_string(place)?,
        )?;
        self.doc.commit();
        Ok(true)
    }

    pub fn place(&self, id: &str) -> Result<Option<Place>> {
        validate_id(id)?;
        Ok(self.project_places(Some(id))?.remove(id))
    }

    pub fn places(&self) -> Result<Vec<Place>> {
        Ok(self.project_places(None)?.into_values().collect())
    }

    fn project_places(&self, selected: Option<&str>) -> Result<BTreeMap<String, Place>> {
        let mut places = self
            .doc
            .keys(ROOT)
            .filter_map(|key| {
                key.strip_prefix("place:")
                    .filter(|id| selected.is_none_or(|selected| selected == *id))
                    .map(|id| self.read_place(id, &key))
            })
            .map(|result| result.map(|place| (place.id.clone(), place)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        for key in self
            .doc
            .keys(ROOT)
            .filter(|key| key.starts_with("transaction:"))
        {
            let candidates = self.candidates::<Transaction>(&key)?;
            let Some(place) = candidates.iter().find_map(|candidate| match candidate {
                Transaction::Purchase(PurchaseRecord {
                    draft:
                        Purchase {
                            place: PurchasePlace::New(place),
                            ..
                        },
                    ..
                }) if selected.is_none_or(|id| id == place.id) => Some(place),
                _ => None,
            }) else {
                continue;
            };
            if candidates.windows(2).any(|pair| pair[0] != pair[1]) {
                return Err(Error::Conflict(key));
            }
            self.validate(&candidates[0])?;
            if places
                .insert(place.id.clone(), place.clone())
                .is_some_and(|existing| existing != *place)
            {
                return Err(Error::Conflict(format!("place:{}", place.id)));
            }
        }
        for (id, place) in &mut places {
            let key = format!("place-update:{id}");
            if let Some(update) = self.record::<Place>(&key)? {
                update.validate()?;
                if update.id != *id {
                    return Err(Error::Invalid("place id does not match its stored key"));
                }
                *place = update;
            }
        }
        Ok(places)
    }

    pub fn purchase(&self, id: &str) -> Result<Option<PurchaseRow>> {
        validate_id(id)?;
        let Some(transaction) = self.record(&format!("transaction:{id}"))? else {
            return Ok(None);
        };
        self.validate(&transaction)?;
        Ok(PurchaseRow::from_transaction(id.into(), transaction))
    }

    pub fn purchases(&self) -> Result<Vec<PurchaseRow>> {
        Ok(self
            .transactions()?
            .into_iter()
            .filter_map(|(id, transaction)| PurchaseRow::from_transaction(id, transaction))
            .collect())
    }

    pub fn purchases_in_month(&self, month: Month) -> Result<Vec<PurchaseRow>> {
        let mut rows = self.purchases()?;
        rows.retain(|row| row.date.is_some_and(|date| date.month() == month));
        rows.sort_by(|left, right| (left.date, &left.id).cmp(&(right.date, &right.id)));
        Ok(rows)
    }

    fn purchase_place(&self, requested: &PurchasePlace) -> Result<Option<Place>> {
        match requested {
            PurchasePlace::None => Ok(None),
            PurchasePlace::Existing(id) => self
                .place(id)?
                .map(Some)
                .ok_or(Error::Invalid("place was not found")),
            PurchasePlace::New(place) => {
                place.validate()?;
                if self
                    .place(&place.id)?
                    .is_some_and(|current| current != *place)
                {
                    return Err(Error::Conflict(format!("place:{}", place.id)));
                }
                Ok(Some(place.clone()))
            }
        }
    }

    fn read_place(&self, id: &str, key: &str) -> Result<Place> {
        let place: Place = self
            .record(key)?
            .ok_or(Error::Invalid("empty place record"))?;
        place.validate()?;
        if place.id != id {
            return Err(Error::Invalid("place id does not match its stored key"));
        }
        Ok(place)
    }
}

fn validate_category(category: Option<&str>) -> Result<()> {
    category.map_or(Ok(()), validate_id)
}
