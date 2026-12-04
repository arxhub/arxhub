//! Translate platform keyboard events before Slint turns a physical key into text.
//! The router decides ownership; unclaimed events keep the platform's native path.
use crate::MainWindow;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use slint::ComponentHandle;
use std::{cell::Cell, collections::BTreeSet};

thread_local! { static MATCHES_NATIVE: Cell<bool> = const { Cell::new(true) }; }
pub(crate) fn matches_native_key() -> bool {
    MATCHES_NATIVE.get()
}
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_macos() -> bool {
    cfg!(target_os = "macos")
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn is_macos() -> bool {
    web_sys::window()
        .and_then(|w| w.navigator().platform().ok())
        .is_some_and(|p| p.starts_with("Mac") || matches!(p.as_str(), "iPad" | "iPhone" | "iPod"))
}

#[derive(Default)]
struct Held(BTreeSet<String>);
impl Held {
    fn dispatch(
        &mut self,
        code: &str,
        down: bool,
        repeat: bool,
        action: impl FnOnce() -> bool,
    ) -> bool {
        if !down {
            return self.0.remove(code);
        }
        if !repeat {
            self.0.remove(code);
        }
        let handled = action();
        if handled {
            self.0.insert(code.to_owned());
        }
        handled || self.0.contains(code)
    }
}

#[cfg(any(test, not(target_os = "android")))]
fn native_key(code: &str, logical: &str) -> bool {
    if let Some(letter) = code.strip_prefix("Key") {
        return letter.eq_ignore_ascii_case(logical);
    }
    if let Some(digit) = code.strip_prefix("Digit") {
        return logical == digit;
    }
    match code {
        "Space" => logical == " ",
        "Backquote" => logical == "`",
        "Minus" => logical == "-",
        "Equal" => logical == "=",
        "BracketLeft" => logical == "[",
        "BracketRight" => logical == "]",
        "Backslash" => logical == "\\",
        "Semicolon" => logical == ";",
        "Quote" => logical == "'",
        "Comma" => logical == ",",
        "Period" => logical == ".",
        "Slash" => logical == "/",
        _ => true,
    }
}
struct Modifiers {
    ctrl: bool,
    alt: bool,
    shift: bool,
    meta: bool,
}
fn route(ui: &MainWindow, code: &str, same: bool, modifiers: Modifiers, repeat: bool) -> bool {
    MATCHES_NATIVE.with(|slot| {
        let Modifiers {
            ctrl,
            alt,
            shift,
            meta,
        } = modifiers;
        let previous = slot.replace(same);
        let handled = crate::hotkeys::route_physical(ui, code, ctrl, alt, shift, meta, repeat);
        slot.set(previous);
        handled
    })
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[derive(Default)]
pub(crate) struct Desktop {
    held: Held,
    modifiers: slint::winit_030::winit::keyboard::ModifiersState,
    composing: bool,
    alt_graph: bool,
}
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
impl Desktop {
    pub(crate) fn event(
        &mut self,
        ui: &MainWindow,
        event: &slint::winit_030::winit::event::WindowEvent,
    ) -> bool {
        use slint::winit_030::winit::{
            event::{ElementState, Ime, WindowEvent},
            keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
        };
        match event {
            WindowEvent::Focused(false) => *self = Self::default(),
            WindowEvent::ModifiersChanged(mods) => self.modifiers = mods.state(),
            WindowEvent::Ime(Ime::Preedit(text, _)) => self.composing = !text.is_empty(),
            WindowEvent::Ime(Ime::Commit(_) | Ime::Disabled) => self.composing = false,
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return false;
                };
                let down = event.state == ElementState::Pressed;
                if key == KeyCode::AltRight {
                    self.alt_graph = down
                        && (event.logical_key == Key::Named(NamedKey::AltGraph)
                            || (cfg!(target_os = "windows") && self.modifiers.control_key()));
                }
                let code = format!("{key:?}");
                let mods = self.modifiers;
                let usable = !self.composing
                    && !self.alt_graph
                    && !matches!(event.logical_key, Key::Dead(_));
                let same = match &event.logical_key {
                    Key::Character(s) => native_key(&code, s),
                    _ => true,
                };
                return self.held.dispatch(&code, down, event.repeat, || {
                    usable
                        && route(
                            ui,
                            &code,
                            same,
                            Modifiers {
                                ctrl: mods.control_key(),
                                alt: mods.alt_key(),
                                shift: mods.shift_key(),
                                meta: mods.super_key(),
                            },
                            event.repeat,
                        )
                });
            }
            _ => {}
        }
        false
    }
}
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn wire(_ui: &MainWindow) {}

// The web backend routes its hidden IME input around winit. Capture the canvas and its
// adjacent Slint input once at their common ancestor and never install a second winit hook.
#[cfg(target_arch = "wasm32")]
mod browser {
    use super::*;
    use std::{cell::RefCell, rc::Rc};
    use wasm_bindgen::{JsCast, closure::Closure};
    struct Listener {
        window: web_sys::Window,
        key: Closure<dyn Fn(web_sys::KeyboardEvent)>,
        blur: Closure<dyn Fn()>,
    }
    impl Drop for Listener {
        fn drop(&mut self) {
            for name in ["keydown", "keyup"] {
                let _ = self.window.remove_event_listener_with_callback_and_bool(
                    name,
                    self.key.as_ref().unchecked_ref(),
                    true,
                );
            }
            let _ = self
                .window
                .remove_event_listener_with_callback("blur", self.blur.as_ref().unchecked_ref());
        }
    }
    thread_local! {static LISTENER: RefCell<Option<Listener>> = const {RefCell::new(None)};}
    pub(super) fn wire(ui: &MainWindow) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let ui = ui.as_weak();
        let held = Rc::new(RefCell::new(Held::default()));
        let clear = held.clone();
        let blur = Closure::wrap(Box::new(move || clear.borrow_mut().0.clear()) as Box<dyn Fn()>);
        let key = Closure::wrap(Box::new(move |event: web_sys::KeyboardEvent| {
            let Some(ui) = ui.upgrade() else {
                return;
            };
            let Some(target) = event
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            else {
                return;
            };
            let editor_input = target.tag_name() == "INPUT"
                && target.get_attribute("autocapitalize").as_deref() == Some("none")
                && target
                    .next_element_sibling()
                    .is_some_and(|next| next.id() == "canvas");
            if target.id() != "canvas" && !editor_input {
                return;
            }
            let code = event.code();
            if code.is_empty() {
                return;
            }
            let valid = !event.default_prevented()
                && !event.is_composing()
                && event.key_code() != 229
                && !event.get_modifier_state("AltGraph")
                && !matches!(event.key().as_str(), "Dead" | "Process");
            let done = held.borrow_mut().dispatch(
                &code,
                event.type_() == "keydown",
                event.repeat(),
                || {
                    valid
                        && route(
                            &ui,
                            &code,
                            native_key(&code, &event.key()),
                            Modifiers {
                                ctrl: event.ctrl_key(),
                                alt: event.alt_key(),
                                shift: event.shift_key(),
                                meta: event.meta_key(),
                            },
                            event.repeat(),
                        )
                },
            );
            if done {
                event.prevent_default();
                event.stop_immediate_propagation();
            }
        }) as Box<dyn Fn(web_sys::KeyboardEvent)>);
        LISTENER.with_borrow_mut(|slot| {
            slot.take();
            for name in ["keydown", "keyup"] {
                window
                    .add_event_listener_with_callback_and_bool(
                        name,
                        key.as_ref().unchecked_ref(),
                        true,
                    )
                    .expect("register UI keyboard listener");
            }
            window
                .add_event_listener_with_callback("blur", blur.as_ref().unchecked_ref())
                .expect("register keyboard reset");
            *slot = Some(Listener { window, key, blur });
        });
    }
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn wire(ui: &MainWindow) {
    browser::wire(ui);
}

#[cfg(target_os = "android")]
mod android {
    use super::*;
    use slint::private_unstable_api::re_exports::{TextInput, WindowInner};
    use std::cell::RefCell;
    thread_local! {static INPUT:RefCell<Option<(slint::Weak<MainWindow>,Held)>>=const{RefCell::new(None)};}
    pub(super) fn wire(ui: &MainWindow) {
        INPUT.with_borrow_mut(|v| *v = Some((ui.as_weak(), Held::default())));
    }
    // NativeActivity's event thread gives the IME first refusal via this NDK call.
    // Claim app commands here while the Slint focus is available on the same thread.
    // NDK takes ownership of finished events. An unclaimed event keeps its native path.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn __wrap_AInputQueue_preDispatchEvent(
        queue: *mut ndk_sys::AInputQueue,
        event: *mut ndk_sys::AInputEvent,
    ) -> i32 {
        unsafe extern "C" {
            fn __real_AInputQueue_preDispatchEvent(
                queue: *mut ndk_sys::AInputQueue,
                event: *mut ndk_sys::AInputEvent,
            ) -> i32;
        }
        // Both pointers belong to the currently executing AInputQueue callback.
        unsafe {
            if ndk_sys::AInputEvent_getType(event) == ndk_sys::AINPUT_EVENT_TYPE_KEY as i32 {
                let action = ndk_sys::AKeyEvent_getAction(event);
                let flags = ndk_sys::AKeyEvent_getFlags(event);
                // Android KeyEvent.FLAG_PREDISPATCH identifies the first native pass.
                // The same unclaimed event can return here after the IME has seen it.
                const PREDISPATCH: i32 = 0x2000_0000;
                let down = action == ndk_sys::AKEY_EVENT_ACTION_DOWN as i32;
                if flags & PREDISPATCH != 0
                    && (down || action == ndk_sys::AKEY_EVENT_ACTION_UP as i32)
                    && flags & ndk_sys::AKEY_EVENT_FLAG_SOFT_KEYBOARD as i32 == 0
                    && physical_key(
                        ndk_sys::AKeyEvent_getScanCode(event),
                        ndk_sys::AKeyEvent_getKeyCode(event) as u32,
                        ndk_sys::AKeyEvent_getMetaState(event) as u32,
                        ndk_sys::AKeyEvent_getRepeatCount(event) > 0,
                        down,
                    )
                {
                    ndk_sys::AInputQueue_finishEvent(queue, event, 1);
                    return 1;
                }
            }
            __real_AInputQueue_preDispatchEvent(queue, event)
        }
    }
    fn physical_key(scan: i32, logical: u32, meta: u32, repeat: bool, down: bool) -> bool {
        INPUT.with_borrow_mut(|state| {
            let Some((weak, held)) = state else {
                return false;
            };
            let Some(ui) = weak.upgrade() else {
                return false;
            };
            let Some(code) = android_code(scan, logical) else {
                return false;
            };
            let same = android_code(0, logical) == Some(code.clone());
            let composing = WindowInner::from_pub(ui.window())
                .focus_item
                .borrow()
                .upgrade()
                .and_then(|i| i.downcast::<TextInput>())
                .is_some_and(|i| !i.as_pin_ref().preedit_text().is_empty());
            let ctrl = meta & 0x1000 != 0;
            let alt = meta & 0x02 != 0;
            let altgr = meta & 0x20 != 0 && (ctrl || alt);
            held.dispatch(&code, down, repeat, || {
                !composing
                    && !altgr
                    && route(
                        &ui,
                        &code,
                        same,
                        Modifiers {
                            ctrl,
                            alt,
                            shift: meta & 1 != 0,
                            meta: meta & 0x10000 != 0,
                        },
                        repeat,
                    )
            })
        })
    }
}
#[cfg(target_os = "android")]
pub(crate) fn wire(ui: &MainWindow) {
    android::wire(ui);
}

#[cfg(any(test, target_os = "android"))]
fn android_code(scan: i32, key: u32) -> Option<String> {
    // Linux evdev positions emitted by NDK hardware keyboards. Android virtual hardware
    // and accessibility key injection report 0, where Android KeyEvent names are used.
    if scan > 0 {
        let letter = match scan {
            16..=25 => Some(b"QWERTYUIOP"[(scan - 16) as usize]),
            30..=38 => Some(b"ASDFGHJKL"[(scan - 30) as usize]),
            44..=50 => Some(b"ZXCVBNM"[(scan - 44) as usize]),
            _ => None,
        };
        if let Some(c) = letter {
            return Some(format!("Key{}", char::from(c)));
        }
        if (2..=11).contains(&scan) {
            return Some(format!("Digit{}", (scan - 1) % 10));
        }
        if (59..=68).contains(&scan) {
            return Some(format!("F{}", scan - 58));
        }
        let named = match scan {
            1 => "Escape",
            12 => "Minus",
            13 => "Equal",
            14 => "Backspace",
            15 => "Tab",
            26 => "BracketLeft",
            27 => "BracketRight",
            28 => "Enter",
            39 => "Semicolon",
            40 => "Quote",
            41 => "Backquote",
            43 => "Backslash",
            51 => "Comma",
            52 => "Period",
            53 => "Slash",
            57 => "Space",
            87 => "F11",
            88 => "F12",
            96 => "NumpadEnter",
            102 => "Home",
            103 => "ArrowUp",
            104 => "PageUp",
            105 => "ArrowLeft",
            106 => "ArrowRight",
            107 => "End",
            108 => "ArrowDown",
            109 => "PageDown",
            110 => "Insert",
            111 => "Delete",
            _ => return None,
        };
        return Some(named.to_owned());
    }
    if (29..=54).contains(&key) {
        return Some(format!("Key{}", char::from(b'A' + (key - 29) as u8)));
    }
    if (7..=16).contains(&key) {
        return Some(format!("Digit{}", key - 7));
    }
    if (131..=142).contains(&key) {
        return Some(format!("F{}", key - 130));
    }
    Some(
        match key {
            19 => "ArrowUp",
            20 => "ArrowDown",
            21 => "ArrowLeft",
            22 => "ArrowRight",
            55 => "Comma",
            56 => "Period",
            61 => "Tab",
            62 => "Space",
            66 => "Enter",
            67 => "Backspace",
            68 => "Backquote",
            69 => "Minus",
            70 => "Equal",
            71 => "BracketLeft",
            72 => "BracketRight",
            73 => "Backslash",
            74 => "Semicolon",
            75 => "Quote",
            76 => "Slash",
            92 => "PageUp",
            93 => "PageDown",
            111 => "Escape",
            112 => "Delete",
            122 => "Home",
            123 => "End",
            124 => "Insert",
            160 => "NumpadEnter",
            _ => return None,
        }
        .to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hardware_position_survives_layout_and_absent_android_scancode() {
        assert_eq!(android_code(46, 45).as_deref(), Some("KeyC"));
        assert_eq!(android_code(0, 31).as_deref(), Some("KeyC"));
        assert_eq!(android_code(0, 0), None);
        assert!(native_key("KeyC", "C"));
        assert!(!native_key("KeyC", "с"));
    }
    #[test]
    fn handled_key_release_and_repeat_belong_to_original_press() {
        let mut keys = Held::default();
        assert!(keys.dispatch("KeyF", true, false, || true));
        assert!(keys.dispatch("KeyF", true, true, || false));
        assert!(keys.dispatch("KeyF", false, false, || panic!()));
        assert!(!keys.dispatch("KeyF", true, false, || false));
        assert!(!keys.dispatch("KeyF", false, false, || panic!()));
    }
}
