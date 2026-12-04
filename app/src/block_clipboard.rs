use super::*;
use arx_collaboration::BlockDestination;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use slint::SharedString;

#[derive(Serialize, Deserialize)]
struct Fragment {
    space: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    path: String,
    blocks: Vec<Value>,
}

const PREFIX: &str = "<pre data-arxcompose-v1=\"";

impl Fragment {
    fn formats(&self) -> Result<(String, String)> {
        let plain = self
            .blocks
            .iter()
            .map(crate::structures::readable)
            .collect::<Vec<_>>()
            .join("\n\n");
        // Clipboard clients receive inert markup and readable text through their standard rich-text format.
        let encoded = STANDARD.encode(serde_json::to_vec(self)?);
        let escaped = plain
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        Ok((plain, format!("{PREFIX}{encoded}\">{escaped}</pre>")))
    }

    fn from_formats(space: &str, text: &str, rich: &str) -> Result<Self> {
        if let Some((_, tail)) = rich.split_once(PREFIX)
            && let Some((encoded, _)) = tail.split_once('"')
        {
            let fragment: Self = serde_json::from_slice(&STANDARD.decode(encoded)?)?;
            if fragment.blocks.iter().any(|b| {
                matches!(
                    b["type"].as_str(),
                    None | Some("" | "doc" | "text" | "properties" | "page_properties")
                )
            }) {
                return Err(arx_i18n::tr!("Invalid block fragment").into());
            }
            if fragment.space != space && fragment.blocks.iter().any(has_reference) {
                return Err(
                    arx_i18n::tr!("This fragment references objects from another vault").into(),
                );
            }
            return Ok(fragment);
        }
        let text = text.replace("\r\n", "\n");
        let blocks = if text.is_empty() {
            vec![]
        } else {
            text.split('\n')
                .map(|line| {
                    if line.is_empty() {
                        json!({"type":"paragraph"})
                    } else {
                        json!({"type":"paragraph","content":[{"type":"text","text":line}]})
                    }
                })
                .collect()
        };
        Ok(Self {
            space: space.into(),
            note: String::new(),
            path: String::new(),
            blocks,
        })
    }
}

fn has_reference(node: &Value) -> bool {
    match node {
        Value::Array(values) => values.iter().any(has_reference),
        Value::Object(object) => {
            matches!(
                object.get("type").and_then(Value::as_str),
                Some(
                    "image_block"
                        | "attachment"
                        | "audio"
                        | "video"
                        | "audio_block"
                        | "video_block"
                        | "spreadsheet_embed"
                        | "live_block"
                        | "document_link"
                )
            ) || object
                .get("attrs")
                .and_then(Value::as_object)
                .is_some_and(|attrs| {
                    attrs.values().filter_map(Value::as_str).any(|value| {
                        value.starts_with("attachments/")
                            || value.contains("#document=")
                            || value.contains("#object=")
                            || value.contains("#block=")
                    })
                })
                || object.values().any(has_reference)
        }
        _ => false,
    }
}

#[path = "clipboard_cells.rs"]
mod cells;

enum Source {
    System,
    #[cfg(target_arch = "wasm32")]
    Event(web_sys::DataTransfer),
}

pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    let win = ui.as_weak();
    #[cfg(target_arch = "wasm32")]
    let events = browser_events(ui, session.clone());
    ui.global::<BlockClipboard>()
        .on_run(move |file, target, operation| {
            #[cfg(target_arch = "wasm32")]
            let _keep = &events;
            win.upgrade()
                .is_some_and(|ui| execute(&ui, &session, file, target, &operation, Source::System))
        });
}

fn execute(
    ui: &MainWindow,
    session: &Rc<RefCell<Session>>,
    file: SharedString,
    target: SharedString,
    operation: &str,
    source: Source,
) -> bool {
    if file.is_empty() {
        return false;
    }
    if let Some(action) = operation.strip_suffix("-cells") {
        return cells::execute(ui, session, file, action, source);
    }
    let (space, note) = address(&file);
    let selected = ui.global::<BlockSelectionControls>();
    let ids = if selected.get_file() == file {
        selected.get_ids().iter().collect::<Vec<_>>()
    } else {
        vec![]
    };
    let report = |e: Box<dyn std::error::Error>| {
        ui.global::<EditorControls>()
            .set_file_error(e.to_string().into());
        false
    };
    let (read, cut) = match operation {
        "paste" | "paste-rich" => (true, false),
        "copy" => (false, false),
        "cut" => (false, true),
        _ => return false,
    };
    let raw_ids: Vec<String> = match ids
        .iter()
        .map(|id| editors::block_id(note, id))
        .collect::<Result<_>>()
    {
        Ok(ids) => ids,
        Err(e) => return report(e),
    };
    if !read && raw_ids.is_empty() {
        return false;
    }
    let fragment = if read {
        None
    } else {
        match session.borrow().with_replica(space, |r| {
            Ok(Fragment {
                space: space.into(),
                note: note.into(),
                path: r.object(note)?.path,
                blocks: r.selected_block_fragment(note, &raw_ids)?,
            })
        }) {
            Ok(f) => Some(f),
            Err(e) => return report(e),
        }
    };
    let app = session.clone();
    let weak = ui.as_weak();
    let editing = ui.global::<BlockClipboard>();
    let original_editor = (editing.get_editing_file(), editing.get_editing_block());
    let completion = move |data: Result<(String, String)>| {
        let Some(ui) = weak.upgrade() else { return };
        let (space, note) = address(&file);
        let result = (|| -> Result<()> {
            let (plain, rich) = data?;
            if !cut && !read {
                return Ok(());
            }
            let group = ui.global::<BlockSelectionControls>();
            let editing = ui.global::<BlockClipboard>();
            let current_ids = if group.get_file() == file {
                group.get_ids().iter().collect::<Vec<_>>()
            } else {
                vec![]
            };
            if !active_file(&ui, &file)
                || current_ids != ids
                || (ids.is_empty()
                    && (editing.get_editing_file(), editing.get_editing_block()) != original_editor)
            {
                return Err(arx_i18n::tr!("Selection changed during clipboard operation").into());
            }
            let mut s = app.borrow_mut();
            if read {
                let fragment = Fragment::from_formats(space, &plain, &rich)?;
                if fragment.blocks.is_empty() {
                    return Ok(());
                }
                let anchor = editors::block_id(note, &target)?;
                let destination = if anchor.is_empty() {
                    BlockDestination::End { parent: None }
                } else {
                    BlockDestination::After(anchor)
                };
                let inserted = s.change_replica(space, |r| {
                    Ok(r.insert_block_fragment_from(
                        note,
                        destination,
                        fragment.blocks,
                        &fragment.note,
                        &fragment.path,
                    )?)
                })?;
                let selection = ui.global::<BlockSelectionControls>();
                selection.set_file(file.clone());
                let ids = inserted
                    .into_iter()
                    .map(|id| Ok(serde_json::to_string(&(note, id))?.into()))
                    .collect::<Result<Vec<_>>>()?;
                selection.set_ids(model(ids));
            } else {
                let saved = Fragment::from_formats(space, &plain, &rich)?;
                s.change_replica(space, |r| {
                    if r.selected_block_fragment(note, &raw_ids)? != saved.blocks {
                        return Err(arx_i18n::tr!(
                            "Blocks changed during copying. They are still in the note"
                        )
                        .into());
                    }
                    Ok(r.delete_block_group(note, &raw_ids)?)
                })?;
                ui.global::<BlockSelectionControls>().invoke_pick(
                    file.clone(),
                    "".into(),
                    "clear".into(),
                );
            }
            s.refresh_documents(&ui)?;
            s.sync_status(&ui)
        })();
        if let Err(e) = result {
            ui.global::<EditorControls>()
                .set_file_error(e.to_string().into());
        }
    };
    let payload = match fragment.map(|f| f.formats()).transpose() {
        Ok(p) => p,
        Err(e) => return report(e),
    };
    let rich_only = operation == "paste-rich";
    exchange(source, payload, rich_only, completion)
}

fn active_file(ui: &MainWindow, file: &str) -> bool {
    ui.get_document_input_active()
        && ui
            .get_vault_panels()
            .row_data(ui.get_focused_group().max(0) as usize)
            .is_some_and(|p| p.current.id == file)
}

fn exchange(
    source: Source,
    payload: Option<(String, String)>,
    rich_only: bool,
    completion: impl FnOnce(Result<(String, String)>) + 'static,
) -> bool {
    match source {
        Source::System if rich_only => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let mut data = None;
                transfer(None, |r| data = r.ok());
                if let Some(pair) = data.filter(|(_, html)| html.contains(PREFIX)) {
                    completion(Ok(pair));
                    return true;
                }
            }
            return false;
        }
        Source::System => transfer(payload, completion),
        #[cfg(target_arch = "wasm32")]
        Source::Event(board) => {
            let data = if let Some((text, rich)) = payload {
                if board.set_data("text/plain", &text).is_err()
                    || board.set_data("text/html", &rich).is_err()
                {
                    return false;
                }
                (text, rich)
            } else {
                (
                    board.get_data("text/plain").unwrap_or_default(),
                    board.get_data("text/html").unwrap_or_default(),
                )
            };
            if rich_only && !data.1.contains(PREFIX) {
                return false;
            }
            completion(Ok(data));
        }
    }
    true
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn transfer(data: Option<(String, String)>, done: impl FnOnce(Result<(String, String)>)) {
    // X11 retains ownership only while the clipboard handle stays alive.
    thread_local! {static BOARD: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) };}
    done(BOARD.with(|b| -> Result<_> {
        let mut b = b.borrow_mut();
        if b.is_none() {
            *b = Some(arboard::Clipboard::new()?);
        }
        let clipboard = b.as_mut().unwrap();
        if let Some((text, rich)) = data {
            clipboard.set_html(rich.as_str(), Some(text.as_str()))?;
            Ok((text, rich))
        } else {
            Ok((
                clipboard.get_text()?,
                clipboard.get().html().unwrap_or_default(),
            ))
        }
    }));
}

#[cfg(target_arch = "wasm32")]
fn transfer(data: Option<(String, String)>, done: impl FnOnce(Result<(String, String)>) + 'static) {
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen(inline_js = r#"
    export async function arxBlockClipboard(write, plain, rich) {
      if (write) {
        const item = new ClipboardItem({'text/plain': new Blob([plain],{type:'text/plain'}), 'text/html': new Blob([rich],{type:'text/html'})});
        await navigator.clipboard.write([item]);
        return [plain,rich];
      }
      const items=await navigator.clipboard.read();
      for (const item of items) {
        if (item.types.includes('text/plain') || item.types.includes('text/html')) {
          const get=async t=>item.types.includes(t)?await (await item.getType(t)).text():'';
          return [await get('text/plain'),await get('text/html')];
        }
      }
      return ['',''];
    }
    "#)]
    extern "C" {
        #[wasm_bindgen(catch,js_name=arxBlockClipboard)]
        async fn exchange(
            write: bool,
            text: &str,
            rich: &str,
        ) -> std::result::Result<JsValue, JsValue>;
    }
    let write = data.is_some();
    let (text, rich) = data.unwrap_or_default();
    wasm_bindgen_futures::spawn_local(async move {
        done(
            exchange(write, &text, &rich)
                .await
                .map(|value| {
                    let pair = js_sys::Array::from(&value);
                    (
                        pair.get(0).as_string().unwrap_or_default(),
                        pair.get(1).as_string().unwrap_or_default(),
                    )
                })
                .map_err(|e| arx_i18n::tr!("System clipboard: {e:?}"; e).into()),
        );
    });
}

#[cfg(target_arch = "wasm32")]
struct Events {
    window: web_sys::Window,
    listener: wasm_bindgen::closure::Closure<dyn Fn(web_sys::ClipboardEvent)>,
}
#[cfg(target_arch = "wasm32")]
impl Drop for Events {
    fn drop(&mut self) {
        use wasm_bindgen::JsCast;
        for kind in ["copy", "cut", "paste"] {
            let _ = self.window.remove_event_listener_with_callback_and_bool(
                kind,
                self.listener.as_ref().unchecked_ref(),
                true,
            );
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn browser_events(ui: &MainWindow, session: Rc<RefCell<Session>>) -> Option<Events> {
    use wasm_bindgen::{JsCast, closure::Closure};
    let weak = ui.as_weak();
    let window = web_sys::window()?;
    let listener = Closure::wrap(Box::new(move |event: web_sys::ClipboardEvent| {
        let Some(ui) = weak.upgrade() else { return };
        let Some(layer) = crate::hotkeys::clipboard_layer(&ui) else {
            return;
        };
        let Some(data) = event.clipboard_data() else {
            return;
        };
        let op = event.type_();
        let handled = match layer {
            "blocks" => {
                let group = ui.global::<BlockSelectionControls>();
                let ids = group.get_ids();
                let target = ids
                    .row_count()
                    .checked_sub(1)
                    .and_then(|i| ids.row_data(i))
                    .unwrap_or_default();
                execute(
                    &ui,
                    &session,
                    group.get_file(),
                    target,
                    &op,
                    Source::Event(data),
                )
            }
            "cells" => cells::execute(
                &ui,
                &session,
                ui.global::<TableControls>().get_file(),
                &op,
                Source::Event(data),
            ),
            "text" if op == "paste" => {
                let input = ui.global::<BlockClipboard>();
                let file = input.get_editing_file();
                active_file(&ui, &file)
                    && execute(
                        &ui,
                        &session,
                        file,
                        input.get_editing_block(),
                        "paste-rich",
                        Source::Event(data),
                    )
            }
            _ => false,
        };
        if handled {
            event.prevent_default();
            event.stop_immediate_propagation();
        }
    }) as Box<dyn Fn(web_sys::ClipboardEvent)>);
    for kind in ["copy", "cut", "paste"] {
        window
            .add_event_listener_with_callback_and_bool(
                kind,
                listener.as_ref().unchecked_ref(),
                true,
            )
            .ok()?;
    }
    Some(Events { window, listener })
}

#[cfg(target_os = "android")]
fn transfer(data: Option<(String, String)>, done: impl FnOnce(Result<(String, String)>)) {
    done(crate::picker::block_clipboard(data));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_preserves_unknown_nodes_and_has_a_plain_alternative() -> Result<()> {
        let node = json!({"type":"paragraph","content":[{"type":"text","text":"А < Б & В"}]});
        let fragment = Fragment {
            space: "a".into(),
            note: "n".into(),
            path: "p.arx".into(),
            blocks: vec![
                node.clone(),
                json!({"type":"weather.day","attrs":{"city":"Калуга"}}),
            ],
        };
        let (text, html) = fragment.formats()?;
        assert!(text.contains("А < Б & В") && html.contains("А &lt; Б &amp; В"));
        assert_eq!(
            Fragment::from_formats("b", &text, &html)?.blocks,
            fragment.blocks
        );
        assert_eq!(
            Fragment::from_formats("b", "один\r\nдва", "")?.blocks.len(),
            2
        );
        Ok(())
    }
}
