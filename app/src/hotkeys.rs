use crate::{
    BlockClipboard, BlockSelectionControls, EditorControls, FileView, KeyRouter, MainWindow,
    NoteNavigator, Session, SlashPicker, TableControls,
};
use arx_hotkeys::{Binding, Registry};
use i_slint_core::input::{InternalKeyEvent, KeyEventResult};
use i_slint_core::item_tree::ParentItemTraversalMode;
use slint::private_unstable_api::re_exports::{ItemRc, TextInput, WindowInner};
use slint::{ComponentHandle, Model, SharedString, platform::Key};
use std::{cell::RefCell, rc::Rc};

pub(crate) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    ui.global::<KeyRouter>()
        .on_name(|id| id.rsplit('.').next().unwrap_or("").into());
    let win = ui.as_weak();
    let state = session.clone();
    ui.global::<KeyRouter>().on_dispatch(move |chord, repeat| {
        let Some(registry) = state
            .try_borrow()
            .ok()
            .and_then(|s| s.app.services().get::<Registry>().ok().cloned())
        else {
            return false;
        };
        win.upgrade()
            .is_some_and(|ui| dispatch(&ui, &registry, &chord, repeat))
    });
    let weak = ui.as_weak();
    let state = session.clone();
    ui.global::<KeyRouter>().on_resolve(move |event| {
        let Some(ui) = weak.upgrade() else {
            return "".into();
        };
        if crate::hotkey_settings::active(&ui) {
            return "".into();
        }
        let Some(reg) = state
            .try_borrow()
            .ok()
            .and_then(|s| s.app.services().get::<Registry>().ok().cloned())
        else {
            return "".into();
        };
        let scope = Focus::new(&ui, reg.active_layers());
        let layers: Vec<_> = scope.stack.iter().map(String::as_str).collect();
        let key = logical_key(&event.text);
        let chord = format!(
            "{}{}{}{key}",
            if event.modifiers.control { "Mod+" } else { "" },
            if event.modifiers.alt { "Alt+" } else { "" },
            if event.modifiers.shift || event.text == SharedString::from(Key::Backtab) {
                "Shift+"
            } else {
                ""
            }
        );
        if scope.is_text_input(&chord) {
            return "".into();
        }
        reg.resolve(&layers, &chord)
            .map(|b| b.id.into())
            .unwrap_or_default()
    });
    ui.global::<KeyRouter>().on_label(move |id, _revision| {
        let command = id
            .strip_prefix("group-")
            .map(|action| format!("blocks.{action}"));
        session
            .try_borrow()
            .ok()
            .and_then(|s| {
                s.app
                    .services()
                    .get::<Registry>()
                    .ok()?
                    .chord(command.as_deref().unwrap_or(&id))
            })
            .map(|chord| arx_hotkeys::format_chord(&chord, crate::hotkey_input::is_macos()).into())
            .unwrap_or_default()
    });
}

pub(crate) fn route_physical(
    ui: &MainWindow,
    code: &str,
    ctrl: bool,
    alt: bool,
    shift: bool,
    meta: bool,
    repeat: bool,
) -> bool {
    let key = code
        .strip_prefix("Key")
        .or_else(|| code.strip_prefix("Digit"))
        .unwrap_or(match code {
            "Backquote" => "`",
            "Minus" => "-",
            "Equal" => "=",
            "BracketLeft" => "[",
            "BracketRight" => "]",
            "Backslash" => "\\",
            "Semicolon" => ";",
            "Quote" => "'",
            "Comma" => ",",
            "Period" => ".",
            "Slash" => "/",
            "NumpadEnter" => "Enter",
            other => other,
        });
    let mac = crate::hotkey_input::is_macos();
    if (mac && ctrl) || (!mac && meta) {
        return false;
    }
    let chord = format!(
        "{}{}{}{key}",
        if ctrl || meta { "Mod+" } else { "" },
        if alt { "Alt+" } else { "" },
        if shift { "Shift+" } else { "" }
    );
    let Ok(chord) = arx_hotkeys::normalize_chord(&chord) else {
        return false;
    };
    if let Some(handled) = crate::hotkey_settings::capture(ui, &chord, repeat) {
        return handled;
    }
    ui.global::<KeyRouter>()
        .invoke_dispatch(chord.into(), repeat)
}

struct Focus {
    file: SharedString,
    editing: SharedString,
    item: Option<ItemRc>,
    text: bool,
    close_popup_directly: bool,
    stack: Vec<String>,
}

impl Focus {
    fn is_text_input(&self, chord: &str) -> bool {
        let field = self.item.as_ref().and_then(|i| i.downcast::<TextInput>());
        if field.is_some_and(|field| !field.as_pin_ref().preedit_text().is_empty()) {
            return true;
        }
        let key = chord.strip_prefix("Shift+").unwrap_or(chord);
        self.text
            && !self
                .stack
                .iter()
                .any(|layer| matches!(layer.as_str(), "blocks" | "cells"))
            && (key.chars().count() == 1 || key == "Space")
    }

    fn new(ui: &MainWindow, mut active: Vec<String>) -> Self {
        let inner = WindowInner::from_pub(ui.window());
        let item = inner
            .focus_item
            .borrow()
            .upgrade()
            .filter(ItemRc::is_visible);
        // A tooltip can be present while typing in the field underneath it.
        let popups = inner.active_popups();
        let mut visible_popups = popups
            .iter()
            .rev()
            .filter(|p| !matches!(p.window_kind, i_slint_core::window::WindowKind::ToolTip));
        let top = visible_popups.next();
        let nested_popup = visible_popups.next().is_some();
        let item = item.filter(|focus| {
            top.is_none_or(|popup| {
                std::iter::successors(Some(focus.clone()), |i| {
                    i.parent_item(ParentItemTraversalMode::StopAtPopups)
                })
                .any(|i| i.is_root_item_of(&popup.component))
            })
        });
        let text = item
            .as_ref()
            .is_some_and(|i| i.downcast::<TextInput>().is_some());
        let popup = top.is_some();
        let menu =
            top.is_some_and(|p| matches!(p.window_kind, i_slint_core::window::WindowKind::Menu));
        let block = ui.global::<BlockSelectionControls>();
        let cells = ui.global::<TableControls>();
        let editor = ui.global::<BlockClipboard>();
        let panel = usize::try_from(ui.get_focused_group())
            .ok()
            .and_then(|index| ui.get_vault_panels().row_data(index));
        let view = panel.as_ref().map(|p| p.current.view);
        let file = panel.map(|p| p.current.id).unwrap_or_default();
        let editing = editor.get_editing_block();
        let navigates = !ui.global::<NoteNavigator>().get_file().is_empty();
        let slash = !ui.global::<SlashPicker>().get_file().is_empty();
        let mut stack = Vec::new();
        if popup || ui.get_hotkey_modal() || navigates || slash {
            if menu {
                stack.push("menu");
            }
            if !popup && navigates {
                stack.push("navigator");
            }
            if !popup && slash {
                stack.push("slash");
            }
            if text && !menu {
                stack.push("dialog-text");
            }
            stack.push("dialog");
        } else {
            let document = ui.get_document_input_active() && !file.is_empty();
            let note = document && view == Some(FileView::Note);
            if document {
                match view {
                    Some(FileView::Workbook) => stack.push("workbook"),
                    Some(FileView::Markdown | FileView::Text) => stack.push("source"),
                    _ => {}
                }
            }
            let editor_focus = !text || editor.get_editing_file() == file;
            if note && editor_focus && block.get_file() == file && block.get_ids().row_count() > 0 {
                stack.push("blocks");
            } else if note
                && editor_focus
                && cells.get_file() == file
                && cells.get_anchor().id != cells.get_tip().id
            {
                stack.push("cells");
            } else if text {
                if note && editor.get_editing_file() == file {
                    stack.push("prose");
                    stack.push("document");
                }
                stack.push("text");
            }
            if note && !stack.contains(&"document") && editor_focus {
                stack.push("document");
            }
        }
        let mut layers: Vec<String> = stack.into_iter().map(str::to_owned).collect();
        if !popup && !navigates && !slash && !ui.get_hotkey_modal() {
            active.append(&mut layers);
            layers = active;
            layers.push("app".into());
        }
        Self {
            file,
            editing,
            item,
            text,
            close_popup_directly: popup && (!ui.get_hotkey_modal() || nested_popup),
            stack: layers,
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn clipboard_layer(ui: &MainWindow) -> Option<&'static str> {
    let focus = Focus::new(ui, Vec::new());
    match focus.stack.first()?.as_str() {
        "blocks" => Some("blocks"),
        "cells" => Some("cells"),
        "prose" if !focus.editing.is_empty() => Some("text"),
        _ => None,
    }
}

fn native_text_motion(binding: &Binding) -> bool {
    if !binding.native || !matches!(binding.layer.as_str(), "text" | "dialog-text") {
        return false;
    }
    let Some((_, action)) = binding.id.rsplit_once('.') else {
        return false;
    };
    action.starts_with("move-") || action.starts_with("select-") && action != "select-all"
}

fn dispatch(ui: &MainWindow, registry: &Registry, chord: &str, repeat: bool) -> bool {
    let focus = Focus::new(ui, registry.active_layers());
    let layers: Vec<_> = focus.stack.iter().map(String::as_str).collect();
    if focus.is_text_input(chord) {
        return false;
    }
    let Some(binding) = registry.resolve(&layers, chord) else {
        // An old default may otherwise reappear via Slint or a browser clipboard event.
        return (layers.contains(&"dialog")
            && !layers.contains(&"dialog-text")
            && registry
                .default_binding(&["text"], chord)
                .is_some_and(|b| !native_text_motion(&b)))
            || registry.default_binding(&layers, chord).is_some()
            || (matches!(layers.first(), Some(&"blocks" | &"cells"))
                && registry
                    .default_binding(&["prose", "text"], chord)
                    .is_some_and(|b| !native_text_motion(&b)));
    };
    let default = registry.default_chord(&binding.id).unwrap_or_default();
    let original = chord == default;
    let action = binding.id.rsplit('.').next().unwrap_or(&binding.id);
    if repeat
        && !native_text_motion(&binding)
        && !matches!(
            action,
            "previous"
                | "next"
                | "left"
                | "right"
                | "backspace"
                | "delete"
                | "undo"
                | "redo"
                | "redo-alt"
        )
    {
        return true;
    }
    if let Some(handled) = binding.run() {
        return handled;
    }
    if matches!(action, "copy" | "cut" | "paste") {
        #[cfg(target_arch = "wasm32")]
        if original {
            return false;
        } // The trusted DOM clipboard event carries the system payload.
        if binding.layer == "blocks" {
            return ui.global::<BlockSelectionControls>().invoke_command(
                focus.file,
                focus.editing,
                action.into(),
            );
        }
        if binding.layer == "cells" {
            return ui.global::<BlockClipboard>().invoke_run(
                focus.file,
                focus.editing,
                format!("{action}-cells").into(),
            );
        }
        if binding.native {
            #[cfg(target_arch = "wasm32")]
            return browser_text_clipboard(ui, action);
            #[cfg(not(target_arch = "wasm32"))]
            {
                if action == "paste"
                    && layers.contains(&"prose")
                    && ui.global::<BlockClipboard>().get_editing_file() == focus.file
                    && ui.global::<BlockClipboard>().invoke_run(
                        focus.file.clone(),
                        focus.editing.clone(),
                        "paste-rich".into(),
                    )
                {
                    return true;
                }
                return native_text(ui, &focus, action);
            }
        }
    }
    match binding.layer.as_str() {
        "workbook" | "source" if matches!(action, "undo" | "redo" | "redo-alt") => {
            if action == "undo" {
                ui.invoke_undo_file(focus.file);
            } else {
                ui.global::<EditorControls>().invoke_redo_file(focus.file);
            }
            true
        }
        "blocks" => ui.global::<BlockSelectionControls>().invoke_command(
            focus.file,
            focus.editing,
            if action == "backspace" {
                "delete"
            } else {
                action
            }
            .into(),
        ),
        "cells" => {
            if action == "clear" {
                ui.global::<TableControls>().set_file("".into());
                true
            } else {
                ui.global::<BlockClipboard>().invoke_run(
                    focus.file,
                    focus.editing,
                    format!("{action}-cells").into(),
                )
            }
        }
        "document" => {
            let nav = ui.global::<NoteNavigator>();
            match action {
                "undo" | "redo" | "redo-alt" => ui
                    .global::<EditorControls>()
                    .invoke_note_history(focus.file, action != "undo"),
                "next" | "previous" => {
                    nav.invoke_repeat_find(focus.file, focus.editing, action == "previous")
                }
                "find" => {
                    if !focus.text || !deliver(ui, &focus, &binding.id, &default, repeat) {
                        nav.invoke_open(focus.file, "find".into(), focus.editing);
                    }
                    true
                }
                _ => false,
            }
        }
        "slash" if matches!(action, "choose" | "complete") => {
            let handled = menu_action(ui, &binding, action);
            drop(focus);
            finish_editor_focus(ui);
            handled
        }
        "navigator" | "slash" => menu_action(ui, &binding, action),
        "app" if action == "save" => {
            ui.invoke_save();
            true
        }
        "app" | "dialog" if matches!(action, "back" | "close") => {
            if focus.close_popup_directly {
                WindowInner::from_pub(ui.window()).close_top_popup();
                true
            } else {
                ui.invoke_back()
            }
        }
        "menu" if action == "close" => {
            WindowInner::from_pub(ui.window()).close_top_popup();
            true
        }
        "text" | "dialog-text" if matches!(action, "select-all" | "undo" | "redo" | "redo-alt") => {
            // A linked field can supply its source document's undo history.
            if matches!(action, "undo" | "redo" | "redo-alt")
                && deliver_input_callback(ui, &focus, &binding.id, &default, repeat)
            {
                true
            } else {
                native_text(ui, &focus, action)
            }
        }
        "source" | "prose" if matches!(action, "indent" | "outdent") => {
            let handled = deliver_input_callback(ui, &focus, &binding.id, &default, repeat);
            if handled && binding.layer == "prose" {
                drop(focus);
                finish_editor_focus(ui);
            }
            handled
        }
        "prose" | "menu" => {
            if original && crate::hotkey_input::matches_native_key() {
                return false;
            }
            deliver(ui, &focus, &binding.id, &default, repeat)
        }
        _ if binding.native => {
            if original {
                false
            } else {
                deliver(ui, &focus, &binding.id, &default, repeat)
            }
        }
        _ => false,
    }
}

fn finish_editor_focus(ui: &MainWindow) {
    // Replace stale inputs before the queued focus transfer. Typing can precede the next frame.
    i_slint_core::item_tree::ensure_item_tree_instantiated(
        &WindowInner::from_pub(ui.window()).component(),
    );
    slint::platform::update_timers_and_animations();
}

fn menu_action(ui: &MainWindow, binding: &Binding, action: &str) -> bool {
    macro_rules! act {
        ($c:expr,$rows:ident) => {{
            let c = $c;
            let idx = c.get_active();
            let len = c.$rows().row_count() as i32;
            match action {
                "close" => c.invoke_dismiss(),
                "choose" | "complete" => c.invoke_choose(idx),
                "next" | "previous" if len > 0 => {
                    c.set_active((idx + if action == "next" { 1 } else { -1 }).rem_euclid(len))
                }
                _ => return false,
            }
            true
        }};
    }
    if binding.layer == "slash" {
        act!(ui.global::<SlashPicker>(), get_choices)
    } else {
        act!(ui.global::<NoteNavigator>(), get_hits)
    }
}

pub(super) fn focused_selection(ui: &MainWindow, expected: &str) -> Option<(usize, usize)> {
    let item = WindowInner::from_pub(ui.window())
        .focus_item
        .borrow()
        .upgrade()?;
    let field = item.downcast::<TextInput>()?;
    let field = field.as_pin_ref();
    (field.text() == expected && field.preedit_text().is_empty()).then(|| {
        (
            field.anchor_position(expected),
            field.cursor_position(expected),
        )
    })
}

fn native_text(ui: &MainWindow, focus: &Focus, action: &str) -> bool {
    let Some(item) = &focus.item else {
        return false;
    };
    let Some(field) = item.downcast::<TextInput>() else {
        return false;
    };
    let field = field.as_pin_ref();
    let adapter = WindowInner::from_pub(ui.window()).window_adapter();
    match action {
        "copy" => field.copy(&adapter, item),
        "cut" if !field.read_only() => field.cut(&adapter, item),
        "paste" if !field.read_only() => field.paste(&adapter, item),
        "select-all" => field.select_all(&adapter, item),
        "undo" if !field.read_only() => field.undo(&adapter, item),
        "redo" | "redo-alt" if !field.read_only() => field.redo(&adapter, item),
        _ => return false,
    }
    true
}

// Only the native adapter translates a semantic command back into an event. The current item
// retains its caret, selection, and Slint editing behavior when its shortcut is rebound.
fn canonical_event(default: &str, repeat: bool) -> Option<InternalKeyEvent> {
    let key = default.rsplit('+').next()?;
    let shift = default.contains("Shift+");
    let text = match key {
        "Tab" if shift => "Backtab",
        "Enter" => "Return",
        "ArrowUp" => "UpArrow",
        "ArrowDown" => "DownArrow",
        "ArrowLeft" => "LeftArrow",
        "ArrowRight" => "RightArrow",
        "Space" => " ",
        other => other,
    };
    let keys = slint::Keys::from_parts([text]).ok()?;
    let text = i_slint_core::input::KeysInner::from_pub(&keys).key.clone();
    let mut ev = InternalKeyEvent::default();
    ev.key_event.text = text;
    ev.key_event.repeat = repeat;
    ev.key_event.modifiers.control = default.contains("Mod+");
    ev.key_event.modifiers.shift = shift;
    ev.key_event.modifiers.alt = default.contains("Alt+");
    Some(ev)
}

fn deliver_input_callback(
    ui: &MainWindow,
    focus: &Focus,
    id: &str,
    default: &str,
    repeat: bool,
) -> bool {
    let Some(field) = focus.item.as_ref().and_then(|i| i.downcast::<TextInput>()) else {
        return false;
    };
    let Some(event) = canonical_event(default, repeat) else {
        return false;
    };
    with_command(ui, id, || {
        TextInput::FIELD_OFFSETS
            .key_pressed()
            .apply_pin(field.as_pin_ref())
            .call(&(event.key_event,))
            == slint::private_unstable_api::re_exports::EventResult::Accept
    })
}

fn with_command(ui: &MainWindow, id: &str, invoke: impl FnOnce() -> bool) -> bool {
    let router = ui.global::<KeyRouter>();
    let original = router.get_forwarded();
    router.set_forwarded(id.into());
    let result = invoke();
    router.set_forwarded(original);
    result
}

fn logical_key(text: &str) -> String {
    for (key, name) in [
        (Key::Return, "Enter"),
        (Key::Backtab, "Tab"),
        (Key::Tab, "Tab"),
        (Key::Escape, "Escape"),
        (Key::Backspace, "Backspace"),
        (Key::Delete, "Delete"),
        (Key::LeftArrow, "ArrowLeft"),
        (Key::RightArrow, "ArrowRight"),
        (Key::UpArrow, "ArrowUp"),
        (Key::DownArrow, "ArrowDown"),
        (Key::F3, "F3"),
    ] {
        if SharedString::from(key) == text {
            return name.into();
        }
    }
    text.to_ascii_uppercase()
}
fn deliver(ui: &MainWindow, focus: &Focus, id: &str, default: &str, repeat: bool) -> bool {
    let Some(ev) = canonical_event(default, repeat) else {
        return false;
    };
    let adapter = WindowInner::from_pub(ui.window()).window_adapter();
    let mut item = focus.item.clone();
    with_command(ui, id, || {
        while let Some(i) = item {
            if i.borrow().as_ref().key_event(&ev, &adapter, &i) == KeyEventResult::EventAccepted {
                return true;
            }
            item = i.parent_item(ParentItemTraversalMode::StopAtPopups);
        }
        false
    })
}

#[cfg(target_arch = "wasm32")]
fn browser_text_clipboard(ui: &MainWindow, action: &str) -> bool {
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen(inline_js = r#"
    export function arxNativeClipboardCommand(action) {
      if (action !== "paste") return document.execCommand(action);
      return false;
    }
    export async function arxReadPaste() {
      const dt = new DataTransfer();
      for (const item of await navigator.clipboard.read()) {
        for (const type of ['text/plain','text/html']) {
          if (item.types.includes(type)) dt.setData(type,await (await item.getType(type)).text());
        }
      }
      return dt;
    }
    export function arxPasteData(data) {
      document.activeElement?.dispatchEvent(new ClipboardEvent("paste",{clipboardData:data,bubbles:true,cancelable:true}));
    }
    "#)]
    extern "C" {
        fn arxNativeClipboardCommand(action: &str) -> bool;
        #[wasm_bindgen(catch)]
        async fn arxReadPaste() -> std::result::Result<JsValue, JsValue>;
        fn arxPasteData(data: JsValue);
    }
    if action != "paste" {
        return arxNativeClipboardCommand(action);
    }
    let inner = WindowInner::from_pub(ui.window());
    let Some(item) = inner.focus_item.borrow().upgrade() else {
        return false;
    };
    let Some(field) = item.downcast::<TextInput>() else {
        return false;
    };
    let field = field.as_pin_ref();
    let snapshot = (field.text(), field.selection_anchor_and_cursor());
    let target = Focus::new(ui, Vec::new());
    let panel = ui.get_focused_group();
    let weak = ui.as_weak();
    wasm_bindgen_futures::spawn_local(async move {
        let data = arxReadPaste().await;
        let Some(ui) = weak.upgrade() else { return };
        let now = Focus::new(&ui, Vec::new());
        if now.item.as_ref() != Some(&item)
            || now.file != target.file
            || now.stack != target.stack
            || ui.get_focused_group() != panel
        {
            return;
        }
        let Some(field) = item.downcast::<TextInput>() else {
            return;
        };
        let field = field.as_pin_ref();
        if (field.text(), field.selection_anchor_and_cursor()) != snapshot {
            return;
        }
        match data {
            Ok(data) => arxPasteData(data),
            Err(e) => ui.set_activity(arx_i18n::tr!("System clipboard: {e:?}"; e).into()),
        }
    });
    true
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use arx_hotkeys::{Bindings, Layer};
    use std::cell::Cell;

    #[test]
    fn external_command_follows_focus_and_modal_scope_then_releases_old_chord() -> crate::Result<()>
    {
        crate::tests::headless()?;
        let temp = tempfile::tempdir()?;
        let session = Rc::new(RefCell::new(Session::open(crate::storage::Store {
            dir: temp.path().into(),
        })?));
        let registry = session.borrow().app.services().get::<Registry>()?.clone();
        let hits = Rc::new(Cell::new(0));
        let track = |id, layer, increment| {
            let hits = hits.clone();
            Binding::new(id, layer, "Mod+G", id).on_run(move || {
                hits.set(hits.get() + increment);
                true
            })
        };
        registry.register_layer("test-plugin", Layer::new("graph", "Граф"))?;
        registry.register(
            "test-plugin",
            Bindings(vec![
                track("graph.go", "graph", 10),
                track("app.go", "app", 1),
            ]),
        )?;
        let ui = MainWindow::new()?;
        crate::wire_navigation(&ui, session)?;
        let press = |chord: &str| {
            ui.global::<KeyRouter>()
                .invoke_dispatch(chord.into(), false)
        };
        assert!(press("Mod+G"));
        let focus = registry.activate("graph")?;
        assert!(press("Mod+G"));
        ui.global::<NoteNavigator>().set_file("note".into());
        assert!(!press("Mod+G"));
        ui.global::<NoteNavigator>().set_file("".into());
        registry.rebind("graph.go", Some("Mod+J"))?;
        assert!(press("Mod+G"));
        assert!(press("Mod+J"));
        drop(focus);
        assert!(!press("Mod+J"));
        registry.unregister("test-plugin");
        assert!(!press("Mod+G"));
        assert_eq!(hits.get(), 22);
        Ok(())
    }
}
