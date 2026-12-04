use super::*;

fn protected(kind: &str) -> bool {
    matches!(
        kind,
        "properties" | "page_properties" | "column" | "table_row" | "table_cell" | "table_header"
    )
}

fn selection<'a>(source: &'a Value, note: &str, ids: &[String]) -> Result<Vec<notes::Block<'a>>> {
    let ids: BTreeSet<_> = ids.iter().map(String::as_str).collect();
    let mut found = 0;
    let mut selected: Vec<notes::Block> = Vec::new();
    for block in notes::blocks(note, source)? {
        if ids.contains(block.id.as_str()) {
            found += 1;
            if selected
                .last()
                .is_some_and(|parent| block.path.starts_with(&parent.path))
            {
                continue;
            }
            if protected(block.raw["type"].as_str().unwrap_or("")) {
                return Err(Error::invalid(
                    "this structural block belongs to its container",
                ));
            }
            selected.push(block);
        }
    }
    if found != ids.len() || selected.is_empty() {
        return Err(Error::invalid("selection contains missing blocks"));
    }
    Ok(selected)
}

fn accepts(parent: &str, kind: &str) -> bool {
    if protected(kind)
        || matches!(
            kind,
            "" | "text" | "doc" | "inline_math" | "image" | "hard_break"
        )
    {
        return false;
    }
    match (parent, kind) {
        ("bullet_list" | "ordered_list", "list_item") | ("task_list", "task_item") => true,
        ("bullet_list" | "ordered_list" | "task_list", _) | (_, "list_item" | "task_item") => false,
        _ => true,
    }
}

pub(super) fn destination<'a>(
    tree: &Tree,
    target: &BlockDestination,
    mut kinds: impl Iterator<Item = &'a Value>,
) -> Result<Placement> {
    let place = tree.destination(target)?;
    let parent = tree.body(place.parent.as_deref())?.raw["type"]
        .as_str()
        .unwrap_or("doc");
    let first = kinds
        .next()
        .ok_or_else(|| Error::invalid("empty block fragment"))?;
    if std::iter::once(first).chain(kinds).any(|raw| {
        !raw["type"]
            .as_str()
            .is_some_and(|kind| accepts(parent, kind))
    }) {
        return Err(Error::invalid(
            "destination cannot accept these block types",
        ));
    }
    let siblings = tree.siblings(place.parent.as_deref())?;
    if let Some((rank, Some(id))) = siblings.first()
        && place.rank < *rank
    {
        if tree.live(id)?.body.raw["type"] == "properties" {
            return Err(Error::invalid("properties must remain the first block"));
        }
        if matches!(parent, "list_item" | "task_item") && first["type"] != "paragraph" {
            return Err(Error::invalid("a list item starts with a paragraph"));
        }
    }
    Ok(place)
}

pub(super) fn upper_bound(tree: &Tree, place: &Placement) -> Result<Option<Rank>> {
    Ok(tree
        .siblings(place.parent.as_deref())?
        .into_iter()
        .map(|(rank, _)| rank)
        .find(|rank| rank > &place.rank))
}

impl Replica {
    /// Returns disjoint selected subtrees, in document order, with stable IDs on legacy nodes.
    pub fn selected_block_fragment(&self, note: &str, ids: &[String]) -> Result<Vec<Value>> {
        let source = self.note_with_block_ids(note)?;
        Ok(selection(&source, note, ids)?
            .into_iter()
            .map(|b| b.raw.clone())
            .collect())
    }

    pub fn delete_block_group(&mut self, note: &str, ids: &[String]) -> Result<()> {
        self.edit_group(note, ids, None)
    }

    pub fn move_block_group(
        &mut self,
        note: &str,
        ids: &[String],
        target: BlockDestination,
    ) -> Result<()> {
        self.edit_group(note, ids, Some(target))
    }

    fn edit_group(
        &mut self,
        note: &str,
        ids: &[String],
        target: Option<BlockDestination>,
    ) -> Result<()> {
        self.edit_blocks(note, |r, changes| {
            r.edit_group_into(note, ids, target, changes)?;
            Ok(((), None))
        })
    }

    pub(super) fn edit_group_into(
        &mut self,
        note: &str,
        ids: &[String],
        target: Option<BlockDestination>,
        changes: &mut Vec<BlockChange>,
    ) -> Result<()> {
        let source = self.note_with_block_ids(note)?;
        let blocks = selection(&source, note, ids)?;
        let tree = self.block_tree(note, &self.template(note)?)?;
        let entry = self.entry(note)?;
        let mut origins = BTreeSet::new();

        let roots: BTreeSet<_> = blocks.iter().map(|b| b.id.as_str()).collect();
        let mut destination = if let Some(target) = &target {
            if matches!(target, BlockDestination::Before(id) | BlockDestination::After(id) if roots.contains(id.as_str()))
            {
                return Err(Error::invalid("destination is part of the selection"));
            }
            let place = destination(&tree, target, blocks.iter().map(|b| b.raw))?;
            let mut ancestor = place.parent.as_deref();
            while let Some(id) = ancestor {
                if roots.contains(id) {
                    return Err(Error::invalid("cannot move into selected subtree"));
                }
                ancestor = tree
                    .live(id)?
                    .placement
                    .as_ref()
                    .and_then(|p| p.parent.as_deref());
            }
            Some(place)
        } else {
            None
        };
        let right = destination
            .as_ref()
            .map(|pos| upper_bound(&tree, pos))
            .transpose()?
            .flatten();
        self.bind_legacy_paragraphs(note, &notes::blocks(note, &self.block_template(note)?)?)?;
        for block in &blocks {
            let origin = tree
                .live(&block.id)?
                .placement
                .as_ref()
                .expect("live placement");
            origins.insert(origin.parent.clone());
            self.place(&entry, &block.id, destination.as_ref(), changes)?;
            if let Some(place) = &mut destination {
                place.rank = Rank::between(Some(&place.rank), right.as_ref());
            }
        }
        let tree = self.block_tree(note, &self.template(note)?)?;
        for origin in origins {
            let parent = origin.as_deref();
            let kind = tree.body(parent)?.raw["type"].as_str().unwrap_or("doc");
            let siblings = tree.siblings(parent)?;
            let first = siblings
                .iter()
                .filter_map(|(_, id)| *id)
                .find(|id| tree.nodes[*id].body.raw["type"] != "properties");
            let replacement = match (kind, first) {
                ("bullet_list" | "ordered_list", None) => {
                    Some(json!({"type":"list_item","content":[{"type":"paragraph"}]}))
                }
                ("task_list", None) => Some(
                    json!({"type":"task_item","attrs":{"checked":false},"content":[{"type":"paragraph"}]}),
                ),
                ("list_item" | "task_item", child)
                    if child.is_none_or(|id| tree.nodes[id].body.raw["type"] != "paragraph") =>
                {
                    Some(json!({"type":"paragraph"}))
                }
                (_, None) => Some(json!({"type":"paragraph"})),
                _ => None,
            };
            if let Some(raw) = replacement {
                let target = first.map_or(BlockDestination::End { parent: origin }, |id| {
                    BlockDestination::Before(id.to_owned())
                });
                self.add_subtree(&entry, raw, tree.destination(&target)?, changes)?;
            }
        }
        Ok(())
    }

    pub fn duplicate_block_group(&mut self, note: &str, ids: &[String]) -> Result<Vec<String>> {
        let blocks = self.selected_block_fragment(note, ids)?;
        let last = notes::explicit_id(blocks.last().expect("non-empty selection"))
            .expect("identified block")
            .to_owned();
        self.insert_block_fragment(note, BlockDestination::After(last), blocks)
    }

    pub fn insert_block_fragment(
        &mut self,
        note: &str,
        target: BlockDestination,
        blocks: Vec<Value>,
    ) -> Result<Vec<String>> {
        self.insert_block_fragment_from(note, target, blocks, note, &self.object(note)?.path)
    }

    pub fn insert_block_fragment_from(
        &mut self,
        note: &str,
        target: BlockDestination,
        blocks: Vec<Value>,
        source_note: &str,
        source_path: &str,
    ) -> Result<Vec<String>> {
        self.edit_blocks(note, |r, changes| {
            let tree = r.block_tree(note, &r.template(note)?)?;
            let place = destination(&tree, &target, blocks.iter())?;
            let fragment = r.prepare_fragment(note, source_note, source_path, blocks, changes)?;
            let entry = r.entry(note)?;
            r.bind_legacy_paragraphs(note, &notes::blocks(note, &r.block_template(note)?)?)?;
            let mut place = place;
            let right = upper_bound(&tree, &place)?;
            let mut result = Vec::new();
            for raw in fragment["doc"]["content"].as_array().expect("fragment") {
                let item = json!({"doc":{"content":[raw]}});
                let id = r.write_identified_subtree(
                    &entry,
                    &item,
                    place.clone(),
                    changes,
                    None,
                    &BTreeSet::new(),
                )?;
                place.rank = Rank::between(Some(&place.rank), right.as_ref());
                result.push(id);
            }
            Ok((result, None))
        })
    }
    /// Assign fresh nested identities and transfer dependencies before a structural paste.
    pub(super) fn prepare_fragment(
        &mut self,
        note: &str,
        source_note: &str,
        source_path: &str,
        blocks: Vec<Value>,
        changes: &mut Vec<BlockChange>,
    ) -> Result<Value> {
        let mut fragment = json!({"doc":{"content":blocks}});
        let identities: Vec<_> = notes::blocks(note, &fragment)?
            .into_iter()
            .map(|b| (b.path, b.id, Uuid::new_v4().to_string()))
            .collect();
        let original = fragment.clone();
        let mut names = BTreeMap::new();
        for (p, old, new) in &identities {
            names.insert(old.clone(), new.clone());
            notes::set_id(notes::at_mut(&mut fragment, p), new)?;
        }
        self.bind_fragment_books(source_note, note, &original, &names, changes)?;
        let dest_path = self.object(note)?.path;
        let source_template = if !source_note.is_empty() && self.open_note(source_note)?.is_some() {
            Some(self.template(source_note)?)
        } else {
            None
        };
        rewrite_links(
            &mut fragment["doc"],
            &names,
            source_note,
            source_template
                .as_ref()
                .and_then(|doc| doc["documentId"].as_str()),
            source_path,
            note,
            &dest_path,
        );
        Ok(fragment)
    }
}

pub(super) fn rewrite_links(
    node: &mut Value,
    names: &BTreeMap<String, String>,
    src: &str,
    src_document: Option<&str>,
    src_path: &str,
    dst: &str,
    dst_path: &str,
) {
    use percent_encoding::{NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
    if node["type"] == "live_block"
        && node["attrs"]["object"] == src
        && let Some(id) = node["attrs"]["block"].as_str().and_then(|id| names.get(id))
    {
        node["attrs"]["object"] = json!(dst);
        node["attrs"]["block"] = json!(id);
    }
    if let Some(marks) = node.get_mut("marks").and_then(Value::as_array_mut) {
        for mark in marks {
            if mark["type"] != "link" {
                continue;
            }
            let Some((path, fragment)) = mark["attrs"]["href"]
                .as_str()
                .and_then(|href| href.split_once('#'))
            else {
                continue;
            };
            if path.starts_with("//")
                || path
                    .split('/')
                    .next()
                    .is_some_and(|first| first.contains(':'))
            {
                continue;
            }
            let mut parts: Vec<_> = fragment.split('&').map(str::to_owned).collect();
            let value = |key: &str| {
                parts
                    .iter()
                    .find_map(|p| p.strip_prefix(key))
                    .map(|v| percent_decode_str(v).decode_utf8_lossy().into_owned())
            };
            let object = value("object=");
            let document = value("document=");
            let internal = if let Some(object) = &object {
                object == src
            } else if let Some(document) = &document {
                Some(document.as_str()) == src_document
            } else {
                path.is_empty()
                    || percent_decode_str(path.trim_start_matches('/')).decode_utf8_lossy()
                        == src_path.trim_start_matches('/')
            };
            if !internal {
                continue;
            }
            let Some(old) = value("block=") else {
                continue;
            };
            let Some(new) = names.get(&old) else {
                if src != dst
                    && !src.is_empty()
                    && path.is_empty()
                    && object.is_none()
                    && document.is_none()
                {
                    parts.push(format!("object={src}"));
                    mark["attrs"]["href"] = json!(format!("#{}", parts.join("&")));
                }
                continue;
            };
            // Imported links name the SiYuan document ID. A local target is addressed by its vault object UUID.
            parts.retain(|p| !p.starts_with("object=") && !p.starts_with("document="));
            for part in &mut parts {
                if part.starts_with("block=") {
                    const ESCAPES: &percent_encoding::AsciiSet = &percent_encoding::CONTROLS
                        .add(b'&')
                        .add(b'%')
                        .add(b'#')
                        .add(b'?')
                        .add(b' ');
                    *part = format!("block={}", utf8_percent_encode(new, ESCAPES));
                }
            }
            parts.insert(0, format!("object={dst}"));
            let path = if src == dst || path.is_empty() {
                path.to_owned()
            } else {
                format!(
                    "/{}",
                    dst_path
                        .trim_start_matches('/')
                        .split('/')
                        .map(|s| utf8_percent_encode(s, NON_ALPHANUMERIC).to_string())
                        .collect::<Vec<_>>()
                        .join("/")
                )
            };
            mark["attrs"]["href"] = json!(format!("{path}#{}", parts.join("&")));
        }
    }
    if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            rewrite_links(child, names, src, src_document, src_path, dst, dst_path);
        }
    }
}
