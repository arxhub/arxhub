use super::*;

const BINDING: &str = "block-workbook:";
const PLUGIN: &str = "arxhub.sheets.embed";

#[derive(Serialize, Deserialize)]
struct Binding {
    workbook: String,
    version: Value,
}

impl Replica {
    /// The binding belongs to the new embed and travels in its block undo transaction.
    pub(super) fn bind_fragment_books(
        &mut self,
        from: &str,
        into: &str,
        fragment: &Value,
        copied: &BTreeMap<String, String>,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        let embeds: Vec<_> = notes::blocks(from, fragment)?
            .into_iter()
            .filter(|b| b.raw["type"] == "spreadsheet_embed")
            .collect();
        if embeds.is_empty() {
            return Ok(());
        }
        self.require_note(from)?;
        let from_entry = self.entry(from)?;
        let into_entry = self.entry(into)?;
        let from_links = self.named_object(&from_entry, "links", automerge::ObjType::Map)?;
        let src = self.block_template(from)?;
        let dst = self.block_template(into)?;
        for embed in embeds {
            let path = embed.raw["attrs"]["path"]
                .as_str()
                .ok_or_else(|| Error::invalid("workbook embed has no path"))?;
            let saved = self
                .doc
                .get(&from_entry, format!("{BINDING}{}", embed.id))?
                .and_then(|(v, _)| v.as_str().map(str::to_owned));
            let binding = if let Some(value) = saved.filter(|v| v != "null") {
                serde_json::from_str::<Binding>(&value)?
            } else {
                let mut found = None;
                for id in self.doc.keys(&from_links) {
                    let book = self.object(&id)?;
                    if book.kind == crate::Kind::Arxs
                        && (book.path == path || self.string(&from_links, &id)? == path)
                        && found.replace(id).is_some()
                    {
                        return Err(Error::invalid("ambiguous linked workbook"));
                    }
                }
                let Some(workbook) = found else {
                    // A legacy opaque embed within its original document stays opaque.
                    if from == into {
                        continue;
                    }
                    return Err(Error::invalid(
                        "cannot transfer an unresolved workbook link",
                    ));
                };
                Binding {
                    workbook,
                    version: src["plugins"][PLUGIN].clone(),
                }
            };
            if !dst["plugins"][PLUGIN].is_null() && dst["plugins"][PLUGIN] != binding.version {
                return Err(Error::invalid("target uses another workbook embed version"));
            }
            if !binding.version.is_null() && dst.get("plugins").is_some_and(|p| !p.is_object()) {
                return Err(Error::invalid("target has incompatible plugin metadata"));
            }
            let id = copied
                .get(&embed.id)
                .ok_or_else(|| Error::invalid("missing copied workbook embed"))?;
            self.block_write(
                &into_entry,
                format!("{BINDING}{id}"),
                serde_json::to_string(&binding)?,
                changes,
            )?;
        }
        Ok(())
    }

    pub(super) fn project_fragment_books(
        &self,
        note: &str,
        entry: &ObjId,
        source: &mut Value,
    ) -> Result<()> {
        if !self.doc.keys(entry).any(|key| key.starts_with(BINDING)) {
            return Ok(());
        }
        let mut binds = Vec::new();
        for b in notes::blocks(note, source)?
            .into_iter()
            .filter(|b| b.raw["type"] == "spreadsheet_embed")
        {
            if let Some((v, _)) = self.doc.get(entry, format!("{BINDING}{}", b.id))?
                && let Some(s) = v.as_str()
                && let Some(binding) = serde_json::from_str::<Option<Binding>>(s)?
            {
                binds.push((b.path, binding));
            }
        }
        for (path, binding) in binds {
            notes::at_mut(source, &path)["attrs"]["path"] =
                json!(self.object(&binding.workbook)?.path);
            if source["plugins"][PLUGIN].is_null() && !binding.version.is_null() {
                source["plugins"][PLUGIN] = binding.version;
            }
        }
        Ok(())
    }

    pub(crate) fn fragment_book_ids(&self, note: &str, entry: &ObjId) -> Result<BTreeSet<String>> {
        let mut ids = BTreeSet::new();
        if self.doc.keys(entry).any(|key| key.starts_with(BINDING)) {
            let src = self.block_template(note)?;
            for b in notes::blocks(note, &src)?
                .into_iter()
                .filter(|b| b.raw["type"] == "spreadsheet_embed")
            {
                if let Some((v, _)) = self.doc.get(entry, format!("{BINDING}{}", b.id))?
                    && let Some(s) = v.as_str()
                    && let Some(binding) = serde_json::from_str::<Option<Binding>>(s)?
                {
                    ids.insert(binding.workbook);
                }
            }
        }
        Ok(ids)
    }
}
