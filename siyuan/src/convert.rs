use crate::{
    Error, ImportAsset, ImportIssue, ImportNote, ImportReport, Result, archive::valid_path,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Draft {
    source: String,
    id: String,
    title: String,
    path: String,
    doc_id: String,
    sha256: String,
    tree: Value,
}

impl Draft {
    pub fn parse(source: String, data: &[u8], sha256: String) -> Result<Self> {
        let tree: Value = serde_json::from_slice(data)?;
        if kind(&tree) != "NodeDocument" {
            return Err(Error::invalid(arx_i18n::tr!(
                "not a plaintext SiYuan document"
            )));
        }
        let id = node_id(&tree)
            .filter(|id| valid_id(id))
            .ok_or_else(|| {
                Error::invalid(arx_i18n::tr!(
                    "SiYuan document is missing a valid source ID"
                ))
            })?
            .to_owned();
        let title = tree["Properties"]["title"]
            .as_str()
            .filter(|title| !title.is_empty())
            .unwrap_or(&id)
            .to_owned();
        let path = String::new();
        let mut bytes = [0; 16];
        bytes.copy_from_slice(&Sha256::digest(format!("arxhub/siyuan/{id}").as_bytes())[..16]);
        // RFC 9562 custom name-derived UUID.
        bytes[6] = (bytes[6] & 15) | 128;
        bytes[8] = (bytes[8] & 63) | 128;
        let doc_id = uuid::Uuid::from_bytes(bytes).to_string();
        Ok(Self {
            source,
            id,
            title,
            path,
            doc_id,
            sha256,
            tree,
        })
    }
}

/// Resolve parent document directories by their source path before generating block links.
pub(crate) fn assign_paths(drafts: &mut [Draft], notebooks: BTreeMap<String, String>) {
    let mut components = BTreeMap::new();
    for (source, name) in notebooks {
        let id = source.rsplit('/').next().unwrap_or(&source).to_owned();
        components.insert(source, (safe_label(&name, 100), id));
    }
    for d in drafts.iter() {
        let stem = d.source.trim_end_matches(".sy");
        components.insert(stem.to_owned(), (safe_label(&d.title, 120), d.id.clone()));
    }
    let mut counts = BTreeMap::new();
    for (src, (label, _)) in &components {
        let parent = src.rsplit_once('/').map_or("", |x| x.0);
        *counts.entry((parent, label.to_lowercase())).or_insert(0) += 1;
    }
    for draft in drafts {
        let mut path = Vec::new();
        let mut prefix = String::new();
        for (index, part) in draft.source.trim_end_matches(".sy").split('/').enumerate() {
            let parent = prefix.clone();
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(part);
            if let Some((label, id)) = components.get(&prefix) {
                if counts[&(parent.as_str(), label.to_lowercase())] > 1 {
                    path.push(format!("{label} — {id}"));
                } else {
                    path.push(label.clone());
                }
            } else if !(index == 0
                && (part == "data"
                    || part
                        .strip_prefix("data-")
                        .is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))))
            {
                path.push(safe_label(part, 100));
            }
        }
        draft.path = format!("{}.arx", path.join("/"));
    }
}

struct Target<'a> {
    draft: &'a Draft,
    block: Option<&'a str>,
}

pub(crate) fn build(
    drafts: Vec<Draft>,
    assets: &[ImportAsset],
    report: &mut ImportReport,
) -> Result<Vec<ImportNote>> {
    let mut notes: Vec<_> = drafts.iter().collect();
    notes.sort_by_key(|draft| &draft.id);
    let mut targets = BTreeMap::new();
    for draft in &notes {
        insert_target(&mut targets, &draft.id, Target { draft, block: None })?;
        for block in children(&draft.tree) {
            index_blocks(block, draft, &mut targets)?;
        }
    }
    let asset_paths: BTreeMap<_, _> = assets
        .iter()
        .map(|asset| (asset.source_path.as_str(), asset))
        .collect();
    notes
        .into_iter()
        .map(|draft| {
            let mut converter = Convert {
                draft,
                targets: &targets,
                assets: &asset_paths,
                issues: &mut report.issues,
                refs: BTreeSet::new(),
            };
            let mut content: Vec<_> = children(&draft.tree)
                .iter()
                .filter_map(|block| converter.block(block))
                .collect();
            if content.is_empty() {
                content.push(json!({"type": "paragraph"}));
            }
            let bytes = serde_json::to_vec_pretty(&json!({
                "version": 1,
                "documentId": draft.doc_id,
                "plugins": {},
                "siyuan": {"sourceId": draft.id, "sha256": draft.sha256, "title": draft.title},
                "doc": {"type": "doc", "content": content},
            }))?;
            Ok(ImportNote {
                source_id: draft.id.clone(),
                path: draft.path.clone(),
                source_sha256: draft.sha256.clone(),
                bytes,
                document_refs: converter.refs.into_iter().collect(),
            })
        })
        .collect()
}

fn insert_target<'a>(
    targets: &mut BTreeMap<&'a str, Target<'a>>,
    id: &'a str,
    value: Target<'a>,
) -> Result<()> {
    if targets.insert(id, value).is_some() {
        return Err(Error::invalid(
            arx_i18n::tr!("multiple exported blocks use the same source ID: {id}"; id),
        ));
    }
    Ok(())
}

fn index_blocks<'a>(
    node: &'a Value,
    draft: &'a Draft,
    targets: &mut BTreeMap<&'a str, Target<'a>>,
) -> Result<()> {
    if marker(node) {
        return Ok(());
    }
    if let Some(id) = node_id(node).filter(|id| valid_id(id)) {
        insert_target(
            targets,
            id,
            Target {
                draft,
                block: Some(id),
            },
        )?;
    }
    if matches!(
        kind(node),
        "NodeList" | "NodeListItem" | "NodeBlockquote" | "NodeCallout"
    ) || superblock_layout(node).is_some()
    {
        for child in children(node) {
            index_blocks(child, draft, targets)?;
        }
    }
    Ok(())
}

struct Convert<'a> {
    draft: &'a Draft,
    targets: &'a BTreeMap<&'a str, Target<'a>>,
    assets: &'a BTreeMap<&'a str, &'a ImportAsset>,
    issues: &'a mut Vec<ImportIssue>,
    refs: BTreeSet<String>,
}

// SiYuan puts the attachment address in the serialized opening tag. Only local
// archive members are considered; unrelated elements and attributes stay opaque.
fn media_paths(data: &str, tag: &str) -> [Option<String>; 2] {
    use quick_xml::{Reader, XmlVersion, events::Event};
    let mut urls = [None, None];
    let mut reader = Reader::from_str(data.trim());
    if let Ok(Event::Start(element) | Event::Empty(element)) = reader.read_event()
        && element.name().as_ref() == tag.as_bytes()
    {
        for attr in element.html_attributes().flatten() {
            let slot = match attr.key.as_ref() {
                b"src" => 0,
                b"data-src" => 1,
                _ => continue,
            };
            if let Ok(value) =
                attr.decoded_and_normalized_value(XmlVersion::Implicit1_0, reader.decoder())
            {
                urls[slot].get_or_insert_with(|| value.into_owned());
            }
        }
    }
    urls
}

impl Convert<'_> {
    fn issue(&mut self, kind: &'static str, detail: impl Into<String>) {
        self.issues.push(ImportIssue {
            source: self.draft.source.clone(),
            kind,
            detail: detail.into(),
        });
    }

    fn block(&mut self, source: &Value) -> Option<Value> {
        if marker(source) {
            return None;
        }
        let mut attrs = serde_json::Map::new();
        if let Some(id) = node_id(source).filter(|id| valid_id(id)) {
            attrs.insert("arxId".into(), json!(id));
        }
        let picture = match (kind(source), children(source)) {
            ("NodeImage", _) => Some(source),
            ("NodeParagraph", [child]) if kind(child) == "NodeImage" => Some(child),
            _ => None,
        };
        let media = match kind(source) {
            "NodeAudio" => Some(("audio", "audio_block")),
            "NodeVideo" => Some(("video", "video_block")),
            _ => None,
        };
        let (urls, block_kind) = if let Some((tag, kind)) = media {
            (
                media_paths(source["Data"].as_str().unwrap_or(""), tag),
                kind,
            )
        } else {
            (
                [
                    picture
                        .and_then(|p| child_data(p, "NodeLinkDest"))
                        .map(str::to_owned),
                    None,
                ],
                "image_block",
            )
        };
        for url in urls.iter().flatten() {
            let Ok(path) = percent_encoding::percent_decode_str(url).decode_utf8() else {
                continue;
            };
            if !valid_path(&path) || !path.starts_with("assets/") {
                continue;
            }
            let Some(asset) = self.asset(&path) else {
                continue;
            };
            attrs.insert(
                "path".into(),
                json!(format!("attachments/{}", asset.sha256)),
            );
            attrs.insert("mime".into(), json!(crate::attachment_mime(&path)));
            attrs.insert("size".into(), json!(asset.size));
            attrs.insert(
                "name".into(),
                json!(path.rsplit('/').next().unwrap_or(&path)),
            );
            if let Some(picture) = picture {
                attrs.insert(
                    "alt".into(),
                    json!(child_data(picture, "NodeLinkText").unwrap_or("")),
                );
                attrs.insert(
                    "caption".into(),
                    json!(child_data(picture, "NodeLinkTitle").unwrap_or("")),
                );
            }
            return Some(json!({"type":block_kind,"attrs":attrs}));
        }
        let (ty, content) = match kind(source) {
            "NodeParagraph" | "NodeHeading" => {
                let content = self.inlines(children(source));
                if kind(source) == "NodeHeading" {
                    attrs.insert(
                        "level".into(),
                        json!(source["HeadingLevel"].as_u64().unwrap_or(1).clamp(1, 6)),
                    );
                    ("heading", content)
                } else {
                    ("paragraph", content)
                }
            }
            "NodeSuperBlock" if superblock_layout(source).is_some() => {
                let columns = superblock_layout(source) == Some("col");
                let mut content = Vec::new();
                let mut widths = Vec::new();
                for node in children(source) {
                    let Some(child) = self.block(node) else {
                        continue;
                    };
                    if columns {
                        widths.push(superblock_width(&node["Properties"]["style"]));
                    }
                    if columns && child["type"] != "column" {
                        content.push(json!({"type":"column","content":[child]}));
                    } else {
                        content.push(child);
                    }
                }
                if widths.iter().any(Option::is_some) {
                    let assigned = widths.iter().flatten().sum::<f64>();
                    let missing = widths.iter().filter(|w| w.is_none()).count().max(1);
                    let automatic = if assigned < 100. {
                        (100. - assigned) / missing as f64
                    } else {
                        100. / widths.len() as f64
                    };
                    attrs.insert(
                        "widths".into(),
                        json!(
                            widths
                                .into_iter()
                                .map(|w| w.unwrap_or(automatic))
                                .collect::<Vec<_>>()
                        ),
                    );
                }
                if content.is_empty() {
                    let paragraph = json!({"type":"paragraph"});
                    content.push(if columns {
                        json!({"type":"column","content":[paragraph]})
                    } else {
                        paragraph
                    });
                }
                (if columns { "columns" } else { "column" }, content)
            }
            "NodeList" => {
                let list_type = source["ListData"]["Typ"].as_u64().unwrap_or(0);
                let name = match list_type {
                    1 => {
                        attrs.insert(
                            "order".into(),
                            json!(
                                source["ListData"]["Start"]
                                    .as_u64()
                                    .filter(|start| *start > 0)
                                    .unwrap_or(1)
                            ),
                        );
                        "ordered_list"
                    }
                    3 => "task_list",
                    _ => "bullet_list",
                };
                let content: Vec<_> = children(source)
                    .iter()
                    .filter_map(|node| self.block(node))
                    .collect();
                (name, content)
            }
            "NodeListItem" | "NodeBlockquote" | "NodeCallout" => {
                let mut content: Vec<_> = children(source)
                    .iter()
                    .filter_map(|node| self.block(node))
                    .collect();
                if content.is_empty()
                    || (kind(source) == "NodeListItem" && content[0]["type"] != "paragraph")
                {
                    content.insert(0, json!({"type": "paragraph"}));
                }
                let name = match kind(source) {
                    "NodeBlockquote" => "blockquote",
                    "NodeCallout" => {
                        attrs.insert(
                            "type".into(),
                            json!(
                                source["CalloutType"]
                                    .as_str()
                                    .unwrap_or("info")
                                    .to_lowercase()
                            ),
                        );
                        "callout"
                    }
                    _ => {
                        if let Some(marker) = children(source)
                            .iter()
                            .find(|child| kind(child) == "NodeTaskListItemMarker")
                        {
                            attrs.insert(
                                "checked".into(),
                                json!(marker["TaskListItemChecked"].as_bool().unwrap_or(false)),
                            );
                            "task_item"
                        } else {
                            "list_item"
                        }
                    }
                };
                (name, content)
            }
            "NodeMathBlock" => {
                let latex = child_data(source, "NodeMathBlockContent")
                    .or_else(|| source["Data"].as_str())
                    .unwrap_or("");
                ("math_block", text(latex, vec![]).into_iter().collect())
            }
            "NodeCodeBlock" => {
                use base64::{Engine as _, engine::general_purpose::STANDARD};
                let marker = children(source)
                    .iter()
                    .find(|c| kind(c) == "NodeCodeBlockFenceInfoMarker");
                if let Some(language) = marker
                    .and_then(|m| m["CodeBlockInfo"].as_str())
                    .or_else(|| source["CodeBlockInfo"].as_str())
                    .and_then(|encoded| STANDARD.decode(encoded).ok())
                    .and_then(|bytes| String::from_utf8(bytes).ok())
                    .and_then(|info| info.split_whitespace().next().map(str::to_owned))
                {
                    attrs.insert("language".into(), json!(language));
                }
                let code = child_data(source, "NodeCodeBlockCode")
                    .or_else(|| source["Data"].as_str())
                    .unwrap_or("");
                ("code_block", text(code, vec![]).into_iter().collect())
            }
            "NodeThematicBreak" => ("horizontal_rule", vec![]),
            "NodeTable" => {
                let mut content = Vec::new();
                for part in children(source) {
                    let header = kind(part) == "NodeTableHead";
                    if !header && kind(part) != "NodeTableRow" {
                        continue;
                    }
                    let wrapped =
                        header && children(part).iter().any(|row| kind(row) == "NodeTableRow");
                    let rows = if wrapped {
                        children(part)
                    } else {
                        std::slice::from_ref(part)
                    };
                    for row in rows {
                        if wrapped && kind(row) != "NodeTableRow" {
                            continue;
                        }
                        let mut cells = Vec::new();
                        for (column, cell) in children(row)
                            .iter()
                            .filter(|cell| kind(cell) == "NodeTableCell")
                            .enumerate()
                        {
                            let mut value = json!({
                                "type": if header { "table_header" } else { "table_cell" },
                                "content": [{"type":"paragraph","content": self.inlines(children(cell))}]
                            });
                            if let Some(align) =
                                source["TableAligns"][column]
                                    .as_u64()
                                    .and_then(|code| match code {
                                        1 => Some("left"),
                                        2 => Some("center"),
                                        3 => Some("right"),
                                        _ => None,
                                    })
                            {
                                value["attrs"] = json!({"align":align});
                            }
                            cells.push(value);
                        }
                        content.push(json!({"type":"table_row","content":cells}));
                    }
                }
                ("table", content)
            }
            "NodeImage" | "NodeLink" => ("paragraph", self.inlines(std::slice::from_ref(source))),
            _ => {
                let original = kind(source);
                self.issue("unsupported_block", original);
                attrs.insert(
                    "raw".into(),
                    json!({"type": format!("siyuan:{original}"), "source": source}),
                );
                ("unknown_block", Vec::new())
            }
        };
        let mut result = json!({"type": ty});
        if !attrs.is_empty() {
            result["attrs"] = Value::Object(attrs);
        }
        if !content.is_empty() {
            result["content"] = json!(content);
        }
        Some(result)
    }

    fn inlines(&mut self, source: &[Value]) -> Vec<Value> {
        let mut output = Vec::new();
        for node in source {
            let data = node["Data"].as_str().unwrap_or("");
            match kind(node) {
                "NodeText" | "NodeBackslashContent" | "NodeLinkText" => {
                    output.extend(text(data, vec![]))
                }
                "NodeBr" | "NodeSoftBreak" => output.push(json!({"type":"hard_break"})),
                "NodeBackslash" => output.extend(self.inlines(children(node))),
                "NodeImage" | "NodeLink" => {
                    let href = child_data(node, "NodeLinkDest").unwrap_or("");
                    let label = child_data(node, "NodeLinkText")
                        .filter(|text| !text.is_empty())
                        .unwrap_or(href);
                    let mark = self.link(href);
                    output.extend(text(label, mark.into_iter().collect()));
                }
                "NodeTextMark" => {
                    let mut marks = Vec::new();
                    let mut label = node["TextMarkTextContent"].as_str().unwrap_or("");
                    for part in node["TextMarkType"]
                        .as_str()
                        .unwrap_or("text")
                        .split_ascii_whitespace()
                    {
                        match part {
                            "text" => {}
                            "strong" | "em" | "code" => marks.push(json!({"type": part})),
                            "u" => marks.push(json!({"type": "underline"})),
                            "s" => marks.push(json!({"type": "strike"})),
                            "mark" => marks.push(json!({"type": "highlight"})),
                            "a" => marks
                                .extend(self.link(node["TextMarkAHref"].as_str().unwrap_or(""))),
                            "block-ref" => {
                                let id = node["TextMarkBlockRefID"].as_str().unwrap_or("");
                                if label.is_empty() {
                                    label = id;
                                }
                                marks.extend(self.reference(id));
                            }
                            "inline-math" => {
                                label = node["TextMarkInlineMathContent"].as_str().unwrap_or(label);
                                marks.push(json!({"type":"inline_math"}));
                            }
                            other => self.issue("unsupported_mark", other),
                        }
                    }
                    output.extend(text(label, marks));
                }
                _ if marker(node) => {}
                _ => {
                    self.issue("unsupported_inline", kind(node));
                    output.extend(text(data, vec![]));
                    output.extend(self.inlines(children(node)));
                }
            }
        }
        output
    }

    fn reference(&mut self, id: &str) -> Option<Value> {
        let Some(target) = self.targets.get(id) else {
            self.issue("unresolved_block", id);
            return None;
        };
        self.refs.insert(target.draft.id.clone());
        let target_path = encoded_path(&target.draft.path);
        let document = &target.draft.doc_id;
        let href = if let Some(block) = target.block {
            format!(
                "/{target_path}#text=&block={}&document={document}",
                encode(block)
            )
        } else {
            format!("/{target_path}#text=&document={document}")
        };
        Some(link_mark(&href))
    }

    fn link(&mut self, href: &str) -> Option<Value> {
        if let Some(reference) = href.strip_prefix("siyuan://blocks/") {
            return self.reference(reference.split(['?', '#']).next().unwrap_or(""));
        }
        if ["https://", "http://", "mailto:", "tel:"]
            .iter()
            .any(|prefix| href.starts_with(prefix))
            && !href.chars().any(char::is_control)
        {
            return Some(link_mark(href));
        }
        let decoded = percent_encoding::percent_decode_str(href)
            .decode_utf8()
            .ok();
        if let Some(decoded) = decoded
            .as_deref()
            .filter(|path| valid_path(path) && path.starts_with("assets/"))
        {
            if let Some(asset) = self.asset(decoded) {
                return Some(link_mark(&format!("/{}", encoded_path(&asset.path))));
            }
            self.issue("unresolved_asset", href);
        } else {
            self.issue("unsupported_link", href);
        }
        None
    }

    fn asset(&self, path: &str) -> Option<&ImportAsset> {
        let mut parent = self.draft.source.rsplit_once('/').map(|(parent, _)| parent);
        while let Some(folder) = parent {
            let key = format!("{folder}/{path}");
            if let Some(asset) = self.assets.get(key.as_str()) {
                return Some(asset);
            }
            parent = folder.rsplit_once('/').map(|(parent, _)| parent);
        }
        if let Some(asset) = self.assets.get(path) {
            return Some(asset);
        }
        let suffix = format!("/{path}");
        let mut matches = self
            .assets
            .iter()
            .filter(|(key, _)| key.ends_with(&suffix))
            .map(|(_, asset)| *asset);
        let result = matches.next()?;
        matches
            .all(|asset| asset.path == result.path)
            .then_some(result)
    }
}

fn kind(node: &Value) -> &str {
    node["Type"].as_str().unwrap_or("unknown")
}
fn children(node: &Value) -> &[Value] {
    node["Children"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}
fn node_id(node: &Value) -> Option<&str> {
    node["ID"]
        .as_str()
        .filter(|id| !id.is_empty())
        .or_else(|| node["Properties"]["id"].as_str())
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}
fn marker(node: &Value) -> bool {
    kind(node).ends_with("Marker")
        || matches!(kind(node), "NodeKramdownBlockIAL" | "NodeKramdownSpanIAL")
}
fn child_data<'a>(node: &'a Value, kind_name: &str) -> Option<&'a str> {
    children(node)
        .iter()
        .find(|child| kind(child) == kind_name)
        .and_then(|child| child["Data"].as_str())
}
fn superblock_layout(node: &Value) -> Option<&str> {
    if kind(node) != "NodeSuperBlock" {
        return None;
    }
    child_data(node, "NodeSuperBlockLayoutMarker").filter(|layout| matches!(*layout, "col" | "row"))
}
fn superblock_width(style: &Value) -> Option<f64> {
    let value = style
        .as_str()?
        .split(';')
        .filter_map(|rule| rule.split_once(':'))
        .filter(|(property, _)| property.trim() == "width")
        .map(|(_, value)| value.trim())
        .next_back()?;
    let percent = if let Some(value) = value
        .strip_prefix("calc(")
        .and_then(|v| v.strip_suffix(')'))
    {
        let (percent, gap) = value.split_once('%')?;
        let px = gap
            .trim()
            .strip_prefix('-')?
            .trim()
            .strip_suffix("px")?
            .trim()
            .parse::<f64>()
            .ok()?;
        if !px.is_finite() || px < 0. {
            return None;
        }
        percent
    } else {
        value.strip_suffix('%')?
    };
    percent
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|w| *w > 0. && *w <= 100.)
}
fn text(body: &str, marks: Vec<Value>) -> Option<Value> {
    if body.is_empty() {
        return None;
    }
    Some(if marks.is_empty() {
        json!({"type": "text", "text": body})
    } else {
        json!({"type": "text", "text": body, "marks": marks})
    })
}
fn link_mark(href: &str) -> Value {
    json!({"type": "link", "attrs": {"href": href}})
}

pub(crate) fn safe_label(label: &str, limit: usize) -> String {
    let name: String = label
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(
                    character,
                    '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'
                )
            {
                '_'
            } else {
                character
            }
        })
        .scan(0, |bytes, character| {
            *bytes += character.len_utf8();
            (*bytes <= limit).then_some(character)
        })
        .collect();
    let name = name.trim().trim_matches('.');
    if name.is_empty() {
        "file".into()
    } else {
        name.into()
    }
}
fn encode(value: &str) -> String {
    percent_encoding::utf8_percent_encode(value, percent_encoding::NON_ALPHANUMERIC).to_string()
}
fn encoded_path(path: &str) -> String {
    path.split('/').map(encode).collect::<Vec<_>>().join("/")
}
