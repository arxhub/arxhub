use crate::Ledger;
use arx_collaboration::{Error, FormatRead, FormatWrite, ObjectFormat, Result, format_plugin};
use arx_core::runtime::ServicePlugin;
use automerge::{Change, ObjId, ObjType, ReadDoc, ScalarValue, Value, transaction::Transactable};

const CHANGES: &str = "ledger_changes";

struct BudgetFile;

pub fn budget_format_plugin() -> ServicePlugin {
    format_plugin("budget-format", BudgetFile)
}

impl ObjectFormat for BudgetFile {
    fn extension(&self) -> &'static str {
        "arxb"
    }

    fn import(&self, mut object: FormatWrite<'_>, bytes: &[u8]) -> Result<()> {
        let changes = load_changes(bytes)?;
        let (doc, entry) = object.state();
        let map = doc.put_object(entry, CHANGES, ObjType::Map)?;
        append_changes(doc, &map, changes)
    }

    fn project(&self, object: FormatRead<'_>) -> Result<Vec<u8>> {
        let (doc, entry) = object.state();
        let map = changes_map(doc, entry)?;
        let mut ledger = Ledger::new();
        let changes = doc
            .keys(&map)
            .map(|key| {
                let (value, _) = doc
                    .get(&map, &key)?
                    .ok_or_else(|| Error::Invalid("ledger change missing".into()))?;
                let bytes = value
                    .as_bytes()
                    .ok_or_else(|| Error::Invalid("invalid ledger change bytes".into()))?;
                let change = Change::from_bytes(bytes.to_vec())
                    .map_err(|error| Error::Invalid(error.to_string()))?;
                if change.hash().to_string() != key {
                    return Err(Error::Invalid("ledger change hash mismatch".into()));
                }
                Ok(change)
            })
            .collect::<Result<Vec<_>>>()?;
        ledger.doc.apply_changes(changes)?;
        if !ledger.doc.get_missing_deps(&[]).is_empty() {
            return Err(Error::Invalid(
                "ledger is missing transaction history".into(),
            ));
        }
        Ok(ledger.save_file())
    }

    fn apply_external(&self, mut object: FormatWrite<'_>, bytes: &[u8]) -> Result<()> {
        let changes = load_changes(bytes)?;
        let (doc, entry) = object.state();
        let map = changes_map(doc, entry)?;
        let incoming: std::collections::BTreeSet<_> = changes
            .iter()
            .map(|change| change.hash().to_string())
            .collect();
        if doc.keys(&map).any(|key| !incoming.contains(&key)) {
            return Err(Error::Invalid(
                "external .arxb file does not descend from the checked-out ledger".into(),
            ));
        }
        append_changes(doc, &map, changes)
    }

    fn equivalent(&self, left: &[u8], right: &[u8]) -> bool {
        left == right
            || match (Ledger::load_file(left), Ledger::load_file(right)) {
                (Ok(mut left), Ok(mut right)) => left.doc.get_heads() == right.doc.get_heads(),
                _ => false,
            }
    }
}

fn changes_map(doc: &impl ReadDoc, entry: &ObjId) -> Result<ObjId> {
    match doc.get(entry, CHANGES)? {
        Some((Value::Object(ObjType::Map), map)) => Ok(map),
        _ => Err(Error::Invalid("ledger change map missing".into())),
    }
}

fn load_changes(bytes: &[u8]) -> Result<Vec<Change>> {
    let mut ledger = Ledger::load_file(bytes).map_err(|error| Error::Invalid(error.to_string()))?;
    Ok(ledger.doc.get_changes(&[]))
}

fn append_changes(doc: &mut impl Transactable, map: &ObjId, changes: Vec<Change>) -> Result<()> {
    for change in changes {
        let hash = change.hash().to_string();
        if doc.get(map, &hash)?.is_none() {
            doc.put(map, hash, ScalarValue::Bytes(change.raw_bytes().to_vec()))?;
        }
    }
    Ok(())
}
