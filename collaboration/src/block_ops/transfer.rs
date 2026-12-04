use super::*;

const FORWARD: &str = "block-forward:";

#[derive(Clone)]
pub(crate) struct BlockTransfer {
    pub owner: String,
    from: String,
    into: String,
    from_changes: Vec<BlockChange>,
    into_changes: Vec<BlockChange>,
    // A peer may have edited a moved subtree since it arrived. Keep it visible if undo would lose their edits.
    expected: Vec<Value>,
}

impl Replica {
    /// Follows the links recorded by structural moves without guessing from a matching ID in another note.
    pub fn resolve_block_owner(&self, note: &str, block: &str) -> Result<Option<String>> {
        let mut current = note.to_owned();
        let mut visited = BTreeSet::new();
        while visited.insert(current.clone()) {
            if self.open_note_block(&current, block)?.is_some() {
                return Ok(Some(current));
            }
            let entry = self.entry(&current)?;
            let Some((next, _)) = self.doc.get(&entry, format!("{FORWARD}{block}"))? else {
                return Ok(None);
            };
            let Some(next) = next.as_str().filter(|s| *s != "null") else {
                return Ok(None);
            };
            current = next.to_owned();
        }
        Ok(None)
    }

    /// Transfers one or more subtrees between notes within this vault. The target owns the single history entry.
    pub fn transfer_block_group(
        &mut self,
        from: &str,
        into: &str,
        ids: &[String],
        target: BlockDestination,
    ) -> Result<Vec<String>> {
        if from == into {
            self.move_block_group(from, ids, target)?;
            return Ok(ids.to_owned());
        }
        let mut blocks = self.selected_block_fragment(from, ids)?;
        self.require_note(into)?;
        let tree = self.block_tree(into, &self.template(into)?)?;
        let mut place = group::destination(&tree, &target, blocks.iter())?;
        let right = group::upper_bound(&tree, &place)?;
        let payload = json!({"doc":{"content":blocks}});
        let names: BTreeMap<_, _> = notes::blocks(from, &payload)?
            .into_iter()
            .map(|b| (b.id.clone(), b.id))
            .collect();
        let from_entry = self.entry(from)?;
        let into_entry = self.entry(into)?;
        for id in names.keys() {
            if tree.nodes.contains_key(id)
                && self.resolve_block_owner(into, id)?.as_deref() != Some(from)
            {
                return Err(Error::invalid(
                    "destination already contains a block with this ID",
                ));
            }
        }
        let mut reuse_text = BTreeSet::new();
        for id in names.keys() {
            if self.doc.get(&into_entry, notes::text_key(id))?.is_some() {
                if self.resolve_block_owner(into, id)?.as_deref() != Some(from) {
                    return Err(Error::invalid("the target already has text with this ID"));
                }
                reuse_text.insert(id.clone());
            }
        }
        let source_path = self.object(from)?.path;
        let dest_path = self.object(into)?.path;
        let src = self.template(from)?;
        for block in &mut blocks {
            group::rewrite_links(
                block,
                &names,
                from,
                src["documentId"].as_str(),
                &source_path,
                into,
                &dest_path,
            );
        }
        let roots: Vec<_> = blocks
            .iter()
            .map(|raw| {
                notes::explicit_id(raw)
                    .expect("identified fragment")
                    .to_owned()
            })
            .collect();
        let mut from_changes = Vec::new();
        let mut into_changes = Vec::new();
        let result = (|| -> Result<()> {
            self.bind_fragment_books(from, into, &payload, &names, &mut into_changes)?;
            self.edit_group_into(from, ids, None, &mut from_changes)?;
            self.bind_legacy_paragraphs(into, &notes::blocks(into, &self.block_template(into)?)?)?;
            // A return move may reuse registers left by an earlier transfer out of this note.
            // Their old attribute overlays must yield to the materialized subtree arriving now.
            let attributes: Vec<_> = self
                .doc
                .keys(&into_entry)
                .filter(|key| key.starts_with(ATTRIBUTE))
                .collect();
            for key in attributes {
                let (id, _): (String, String) = serde_json::from_str(&key[ATTRIBUTE.len()..])?;
                if names.contains_key(&id) {
                    self.block_write(&into_entry, key, "null".into(), &mut into_changes)?;
                }
            }
            for raw in &blocks {
                let source = json!({"doc":{"content":[raw]}});
                self.write_identified_subtree(
                    &into_entry,
                    &source,
                    place.clone(),
                    &mut into_changes,
                    None,
                    &reuse_text,
                )?;
                place.rank = Rank::between(Some(&place.rank), right.as_ref());
            }
            // On a return trip the original Automerge text object can still contain an older version.
            // Reconcile it using the same reversible text/mark operations as the editor.
            let payload = json!({"doc":{"content":blocks}});
            for block in notes::blocks(into, &payload)? {
                if !reuse_text.contains(&block.id) {
                    continue;
                }
                let Some((wanted, marks)) = notes::rich_text(block.raw) else {
                    continue;
                };
                let text = self.require_rich_text(into, &block.id)?;
                let before = self.doc.text(&text)?;
                if before != wanted {
                    self.change_text(
                        into,
                        &block.id,
                        0,
                        before.chars().count(),
                        &wanted,
                        &mut into_changes,
                    )?;
                }
                let current = self.doc.marks(&text)?;
                let len = self.doc.length(&text);
                if len > 0 && !notes::same_marks(&current, &marks, len) {
                    let present: BTreeSet<_> = current.iter().map(|m| m.name()).collect();
                    for name in present {
                        self.write_marks(&block.id, &text, name, 0..len, None, &mut into_changes)?;
                    }
                    for m in marks {
                        self.write_marks(
                            &block.id,
                            &text,
                            m.name(),
                            m.start..m.end,
                            m.value().as_str(),
                            &mut into_changes,
                        )?;
                    }
                }
            }
            for id in names.keys() {
                self.block_write(
                    &from_entry,
                    format!("{FORWARD}{id}"),
                    into.to_owned(),
                    &mut from_changes,
                )?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            self.doc.rollback();
            return Err(e);
        }
        self.commit("move blocks between notes");
        self.remember(crate::undo::Edit::Transfer(BlockTransfer {
            owner: into.into(),
            from: from.into(),
            into: into.into(),
            from_changes,
            into_changes,
            expected: blocks,
        }));
        Ok(roots)
    }

    pub(crate) fn reverse_transfer(&mut self, edit: &BlockTransfer) -> Result<BlockTransfer> {
        let ids = edit
            .expected
            .iter()
            .map(|r| {
                notes::explicit_id(r)
                    .expect("identified transfer")
                    .to_owned()
            })
            .collect::<Vec<_>>();
        let current = self.selected_block_fragment(&edit.into, &ids)?;
        let mut expected = json!({"doc":{"content":edit.expected}});
        self.project_fragment_books(&edit.into, &self.entry(&edit.into)?, &mut expected)?;
        if Some(&current) != expected["doc"]["content"].as_array() {
            return Err(Error::invalid("moved blocks have since changed"));
        }
        // Per-register undo can skip a superseded write; a move across notes must reverse in its entirety.
        for (note, changes) in [
            (&edit.from, &edit.from_changes),
            (&edit.into, &edit.into_changes),
        ] {
            let entry = self.entry(note)?;
            for BlockChange(change) in changes {
                if let Change::Register { key, written, .. } = change
                    && self.strings(&entry, key)?.as_slice() != std::slice::from_ref(written)
                {
                    return Err(Error::invalid(
                        "the transfer was superseded by another edit",
                    ));
                }
            }
        }
        let from_changes = self.reverse_blocks(&edit.into, edit.into_changes.clone())?;
        let into_changes = self.reverse_blocks(&edit.from, edit.from_changes.clone())?;
        let expected = self.selected_block_fragment(&edit.from, &ids)?;
        Ok(BlockTransfer {
            owner: edit.owner.clone(),
            from: edit.into.clone(),
            into: edit.from.clone(),
            from_changes,
            into_changes,
            expected,
        })
    }
}
