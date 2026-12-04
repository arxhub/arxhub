#[path = "live_blocks.rs"]
mod live_blocks;
use super::*;
use crate::{BlockFocus, DocHit, LinkTarget};
use arx_collaboration::{Kind, NoteBlock};
use live_blocks::live_kind;
pub(crate) use live_blocks::{live_projection, source};
use percent_encoding::{percent_decode_str, utf8_percent_encode};
use serde_json::Value;

struct Address<'a> {
    path: &'a str,
    object: &'a str,
    document: &'a str,
    block: &'a str,
}

fn parse(href: &str) -> Address<'_> {
    let (path, params) = href
        .trim_start_matches('/')
        .split_once('#')
        .unwrap_or((href.trim_start_matches('/'), ""));
    let param = |name| {
        params
            .split('&')
            .filter_map(|s| s.split_once('='))
            .find(|(k, _)| *k == name)
            .map_or("", |(_, v)| v)
    };
    Address {
        path,
        object: param("object"),
        document: param("document"),
        block: param("block"),
    }
}

pub(super) fn resolve_href(r: &Replica, href: &str) -> Result<(String, String)> {
    let addr = parse(href);
    let path = percent_decode_str(addr.path).decode_utf8()?;
    let block = percent_decode_str(addr.block).decode_utf8()?.into_owned();
    let resolved = |id: String| -> Result<(String, String)> {
        if block.is_empty() {
            return Ok((id, String::new()));
        }
        let owner = r
            .resolve_block_owner(&id, &block)?
            .ok_or(arx_i18n::tr!("Source block deleted"))?;
        Ok((owner, block.clone()))
    };
    if !addr.object.is_empty() {
        return resolved(r.object(addr.object)?.id);
    }
    let mut objects = r.objects()?;
    objects.sort_by_key(|obj| obj.path != path);
    for o in objects {
        let matches = if addr.document.is_empty() {
            o.path == path
        } else {
            o.kind == Kind::Arx
                && serde_json::from_slice::<Value>(&r.file(&o.id)?)?["documentId"].as_str()
                    == Some(addr.document)
        };
        if matches {
            return resolved(o.id);
        }
    }
    Err(arx_i18n::tr!("Destination document unavailable").into())
}

fn href(path: &str, object: &str, block: &str) -> String {
    let encoded = utf8_percent_encode(path, editors::LINK_PATH_ESCAPES);
    let mut link = format!("/{encoded}#object={object}");
    if !block.is_empty() {
        link.push_str("&block=");
        link.push_str(&utf8_percent_encode(block, percent_encoding::NON_ALPHANUMERIC).to_string());
    }
    link
}

fn snippet(text: &str) -> String {
    let mut chars = text
        .split_whitespace()
        .enumerate()
        .flat_map(|(i, word)| (i > 0).then_some(' ').into_iter().chain(word.chars()));
    let mut result = chars.by_ref().take(95).collect::<String>();
    if chars.next().is_some() {
        result.push('…');
    }
    result
}

fn block_label(block: &NoteBlock) -> String {
    let attrs = &block.raw["attrs"];
    let caption = match block.kind.as_str() {
        "section" => attrs["title"].as_str(),
        "select" => attrs["label"].as_str(),
        "image_block" | "attachment" => attrs["name"].as_str(),
        _ => None,
    };
    if let Some(caption) = caption.filter(|s| !s.trim().is_empty()) {
        return snippet(caption);
    }
    let text = snippet(&block.text);
    let kind = match block.kind.as_str() {
        "table" => arx_i18n::tr!("Table"),
        "task_item" => arx_i18n::tr!("Task"),
        "list_item" => arx_i18n::tr!("List item"),
        "section" => arx_i18n::tr!("Section"),
        "select" => arx_i18n::tr!("Dropdown list"),
        "image_block" | "attachment" => arx_i18n::tr!("Attachment"),
        "callout" => arx_i18n::tr!("Callout"),
        "blockquote" => arx_i18n::tr!("Quote"),
        _ if !text.is_empty() => return text,
        "paragraph" => arx_i18n::tr!("Empty paragraph"),
        "heading" => arx_i18n::tr!("Untitled heading"),
        "code_block" => arx_i18n::tr!("Code block"),
        "math_block" => arx_i18n::tr!("Formula"),
        _ => arx_i18n::tr!("Linked block"),
    };
    if text.is_empty() {
        kind.to_owned()
    } else {
        format!("{kind} · {text}")
    }
}
fn target(note: &str, block: &NoteBlock, context: &str) -> DocHit {
    DocHit {
        note: note.into(),
        block: block.id.as_str().into(),
        context: context.into(),
        label: block_label(block).into(),
        ..Default::default()
    }
}

pub(super) fn link_targets(r: &Replica, query: &str) -> Result<ModelRc<LinkTarget>> {
    let (file_query, block_query) = query
        .split_once('#')
        .map_or((query, None), |(f, b)| (f, Some(b)));
    let mut objects = r.objects()?;
    objects.sort_by(|a, b| a.path.cmp(&b.path));
    let mut hits = vec![];
    for obj in objects {
        if !matches!(obj.kind, Kind::Arx | Kind::Arxs)
            || !obj.path.to_lowercase().contains(file_query)
        {
            continue;
        }
        if let Some(needle) = block_query {
            if obj.kind != Kind::Arx {
                continue;
            }
            for b in r.note_blocks(&obj.id)? {
                if b.editable_text
                    && (b.text.to_lowercase().contains(needle)
                        || b.id.to_lowercase().contains(needle))
                {
                    hits.push(LinkTarget {
                        href: href(&obj.path, &obj.id, &b.id).into(),
                        label: format!("{} · {}", obj.path, block_label(&b)).into(),
                    });
                    if hits.len() == 5 {
                        break;
                    }
                }
            }
        } else {
            hits.push(LinkTarget {
                href: href(&obj.path, &obj.id, "").into(),
                label: obj.path.into(),
            });
        }
        if hits.len() == 5 {
            break;
        }
    }
    Ok(model(hits))
}

fn hits(r: &Replica, note: &str, mode: &str, query: &str) -> Result<Vec<DocHit>> {
    let mut out = vec![];
    if mode == "find" || mode == "outline" {
        if mode == "find" && query.is_empty() {
            return Ok(out);
        }
        let pattern = regex::RegexBuilder::new(&regex::escape(query))
            .case_insensitive(true)
            .build()?;
        for block in r.note_blocks(note)? {
            if mode == "outline" && block.kind == "heading" {
                let mut hit = target(note, &block, "");
                hit.depth = block.raw["attrs"]["level"]
                    .as_i64()
                    .unwrap_or(1)
                    .clamp(1, 6) as i32;
                out.push(hit);
            } else if mode == "find" && block.editable_text {
                for found in pattern.find_iter(&block.text) {
                    let from = block.text[..found.start()]
                        .char_indices()
                        .rev()
                        .nth(23)
                        .map_or(0, |(i, _)| i);
                    let to = block.text[found.end()..]
                        .char_indices()
                        .nth(48)
                        .map_or(block.text.len(), |(i, _)| found.end() + i);
                    let excerpt = format!(
                        "{}{}{}",
                        if from > 0 { "…" } else { "" },
                        snippet(&block.text[from..to]),
                        if to < block.text.len() { "…" } else { "" }
                    );
                    out.push(DocHit {
                        note: note.into(),
                        block: block.id.as_str().into(),
                        label: excerpt.into(),
                        matched: found.as_str().into(),
                        start: i32::try_from(found.start())?,
                        end: i32::try_from(found.end())?,
                        ..Default::default()
                    });
                }
            }
        }
        return Ok(out);
    }
    let mut resolved = BTreeMap::new();
    let mut objects = r.objects()?;
    objects.sort_by(|a, b| a.path.cmp(&b.path));
    for obj in objects.into_iter().filter(|o| o.kind == Kind::Arx) {
        for block in r.note_blocks(&obj.id)? {
            if mode == "pick" {
                if live_kind(&block).is_some() {
                    let mut hit = target(&obj.id, &block, &obj.path);
                    hit.search_text = format!("{} {}", block.id, block.text).to_lowercase().into();
                    out.push(hit);
                }
            } else if mode == "backlinks" {
                let points_here = crate::structures::document_links(&block.raw).any(|(_, href)| {
                    *resolved.entry(href.to_owned()).or_insert_with(|| {
                        resolve_href(r, href).is_ok_and(|(owner, _)| owner == note)
                    })
                }) || (block.kind == "live_block"
                    && source(r, &obj.id, &block).is_ok_and(|(owner, _)| owner == note));
                if points_here {
                    out.push(target(&obj.id, &block, &obj.path));
                }
            }
        }
    }
    Ok(out)
}

pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    let controls = ui.global::<EditorControls>();
    controls.on_filter_doc_hits(|rows, query| {
        let query = query.to_lowercase();
        model(
            rows.iter()
                .filter(|hit| {
                    hit.search_text.contains(&query)
                        || hit.label.to_lowercase().contains(&query)
                        || hit.context.to_lowercase().contains(&query)
                })
                .collect(),
        )
    });
    let win = ui.as_weak();
    let state = session.clone();
    controls.on_doc_hits(move |file, mode, query, _| {
        let (space, id) = address(&file);
        let result = state
            .try_borrow()
            .ok()
            .map(|s| s.with_replica(space, |r| hits(r, id, &mode, &query)));
        match result {
            Some(Ok(rows)) => model(rows),
            Some(Err(e)) => {
                if let Some(ui) = win.upgrade() {
                    ui.set_activity(e.to_string().into());
                }
                Default::default()
            }
            None => Default::default(),
        }
    });
    let win = ui.as_weak();
    let state = session.clone();
    controls.on_visit_hit(move |file, origin, hit| {
        editors::update(&state, &win, |s, ui| {
            let (space, host) = address(&file);
            let from = editors::block_id(host, &origin)?;

            if hit.end > hit.start {
                let text = s.with_replica(space, |r| {
                    Ok(r.open_note_block(&hit.note, &hit.block)?
                        .ok_or(arx_i18n::tr!("Block deleted"))?
                        .text)
                })?;
                if text.get(hit.start as usize..hit.end as usize) != Some(hit.matched.as_str()) {
                    return Err(arx_i18n::tr!("Text changed. Repeat the search").into());
                }
            }
            if !focus(s, ui, &file) {
                return Ok(false);
            }
            s.reveal_note(ui, space, &hit.note, &hit.block, host, &from)?;
            if hit.end > hit.start || hit.depth > 0 {
                editors::restore_focus(
                    ui,
                    BlockFocus {
                        file: qualified(space, &hit.note).into(),
                        block: serde_json::to_string(&(hit.note.as_str(), hit.block.as_str()))?
                            .into(),
                        anchor: hit.start,
                        cursor: hit.end,
                    },
                );
            }
            Ok(true)
        })
    });
    live_blocks::wire(ui, session.clone());
    let win = ui.as_weak();
    controls.on_copy_block_href(move |file, encoded| {
        editors::update(&session, &win, |s, _| {
            let (space, id) = address(&file);
            let block = editors::block_id(id, &encoded)?;
            s.with_replica(space, |r| Ok(href(&r.object(id)?.path, id, &block).into()))
        })
    });
}

#[cfg(test)]
#[path = "note_navigation_tests.rs"]
mod tests;
