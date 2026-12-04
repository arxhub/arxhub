"""Apply the Slint browser scheduling and input fixes for the Rust 1.94 workspace."""

import errno
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile


metadata = subprocess.check_output([
    "cargo", "metadata", "--locked", "--format-version", "1",
    "--filter-platform", "wasm32-unknown-unknown",
])
backend = next(p for p in json.loads(metadata)["packages"] if p["name"] == "i-slint-backend-winit")
source = Path(backend["manifest_path"]).parent
fixes = (
    (
        "frame_throttle.rs",
        "if _is_wayland {",
        'if cfg!(target_arch = "wasm32") || _is_wayland {',
    ),
    # Enter and Backspace can transfer focus before their keyup and produce no duplicate input.
    (
        "wasm_input_helper.rs",
        "shared_state2.borrow_mut().has_key_down = true;",
        """shared_state2.borrow_mut().has_key_down =
                    is_key_string && !is_shortcut_modifiers && !e.is_composing();""",
    ),
    # The browser performs clipboard operations using physical keys in non-Latin layouts.
    ("wasm_input_helper.rs", 'if !matches!(text.as_str(), "c" | "v" | "x") {',
     'if !matches!(text.as_str(), "c" | "v" | "x") && !(ctrl_key && matches!(e.code().as_str(),"KeyC"|"KeyV"|"KeyX")) {'),
    ("wasm_input_helper.rs", 'e.get_modifier_state("AltGr")', 'e.get_modifier_state("AltGraph")'),
    # DOM focus events synchronously re-enter the adapter when a block changes renderer.
    # The helper is initialized once and is immutable while show/hide dispatch events.
    (
        "winitwindowadapter.rs",
        "RefCell<Option<super::wasm_input_helper::WasmInputHelper>>",
        "std::cell::OnceCell<super::wasm_input_helper::WasmInputHelper>",
    ),
    (
        "winitwindowadapter.rs",
        """match self.virtual_keyboard_helper.try_borrow() {
            Ok(vkh) => vkh.as_ref().map_or(false, |h| h.has_focus()),
            // the only location in which the virtual_keyboard_helper is mutably borrowed is from
            // show_virtual_keyboard, which means we have the focus
            Err(_) => true,
        }""",
        "self.virtual_keyboard_helper.get().is_some_and(|h| h.has_focus())",
    ),
    (
        "winitwindowadapter.rs",
        "let mut vkh = self.virtual_keyboard_helper.borrow_mut();",
        "let vkh = &self.virtual_keyboard_helper;",
    ),
    (
        "winitwindowadapter.rs",
        "let h = vkh.get_or_insert_with(",
        "let h = vkh.get_or_init(",
    ),
    (
        "winitwindowadapter.rs",
        "if let Some(h) = &*self.virtual_keyboard_helper.borrow()",
        "if let Some(h) = self.virtual_keyboard_helper.get()",
    ),
    (
        "wasm_input_helper.rs",
        "pub struct WasmInputHelper {",
        "pub struct WasmInputHelper {\n    requested: Rc<std::cell::Cell<bool>>,",
    ),
    (
        "wasm_input_helper.rs",
        "Self { input, canvas: canvas.clone() }",
        "Self { input, canvas: canvas.clone(), requested: Default::default() }",
    ),
    (
        "wasm_input_helper.rs",
        "pub fn show(&self) {",
        "pub fn show(&self) {\n        self.requested.set(true);",
    ),
    # winit focuses the canvas on pointerdown. Slint may keep the same TextInput
    # throughout the click and therefore never issue a second IME Enable.
    (
        "wasm_input_helper.rs",
        "    /// Returns whether the fake input element has focus",
        """    pub fn restore_input_focus(&self) {
        if self.requested.get() && self.canvas.matches(":focus").unwrap_or(false) {
            let _ = self.input.focus();
        }
    }

    /// Returns whether the fake input element has focus""",
    ),
    (
        "winitwindowadapter.rs",
        "        match event {\n            WinitWindowEvent::RedrawRequested",
        """        #[cfg(target_arch = "wasm32")]
        let pointer_released = matches!(&event,
            WinitWindowEvent::MouseInput { state: winit::event::ElementState::Released, .. }
            | WinitWindowEvent::Touch(winit::event::Touch { phase: winit::event::TouchPhase::Ended, .. }));
        match event {
            WinitWindowEvent::RedrawRequested""",
    ),
    (
        "winitwindowadapter.rs",
        "        Ok(())\n    }\n\n    /// Sets the cursor to a custom source",
        """        #[cfg(target_arch = "wasm32")]
        if pointer_released && let Some(helper) = self.virtual_keyboard_helper.get() {
            helper.restore_input_focus();
        }
        Ok(())
    }

    /// Sets the cursor to a custom source""",
    ),
    # Moving DOM focus during TextInput::drop re-enters winit's change trackers.
    # Let the current dispatch finish. A new input can claim the keyboard meanwhile.
    (
        "wasm_input_helper.rs",
        """if self.has_focus() {
            self.canvas.focus().unwrap()
        }
        self.input.style().set_property("visibility", "hidden").unwrap();""",
        """self.requested.set(false);
        let requested = self.requested.clone();
        let input = self.input.clone();
        let canvas = self.canvas.clone();
        let hide = Closure::once_into_js(move || {
            if requested.get() { return; }
            if input.matches(":focus").unwrap_or(false) { let _ = canvas.focus(); }
            if !requested.get() { let _ = input.style().set_property("visibility", "hidden"); }
        });
        web_sys::window().unwrap().queue_microtask(hide.unchecked_ref());""",
    ),
)
patched = {}
for file, before, after in fixes:
    upstream = patched.get(file) or (source / file).read_text()
    if after in upstream:
        continue
    if backend["version"] != "1.18.1" or upstream.count(before) != 1:
        raise SystemExit(f"Review the Slint browser fix for {file} before building this version")
    patched[file] = upstream.replace(before, after)

if not patched:
    print("paths=[]")
else:
    fingerprint = hashlib.sha256("".join(patched.values()).encode()).hexdigest()[:12]
    destination = Path(f"target/web-overrides/i-slint-backend-winit-{backend['version']}-{fingerprint}").resolve()
    if not destination.is_dir():
        destination.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=destination.parent) as tmp:
            copy = Path(tmp) / "backend"
            shutil.copytree(source, copy)
            for file, text in patched.items():
                (copy / file).write_text(text)
            try:
                copy.rename(destination)
            except OSError as error:
                if error.errno not in (errno.EEXIST, errno.ENOTEMPTY) or not destination.is_dir():
                    raise
    print("paths=" + json.dumps([str(destination)]))
