use super::*;
use slint::SharedString;
use slint::private_unstable_api::re_exports::{ItemRc, TextInput, WindowInner};
use slint::winit_030::{
    EventResult, WinitWindowAccessor,
    winit::event::{ElementState, MouseButton, WindowEvent},
    winit::keyboard::ModifiersState,
};

type Id = SharedString;

struct Hit {
    file: Id,
    block: Id,
    cell: crate::CellTarget,
}

fn hits_text(item: &ItemRc, x: f32, y: f32) -> bool {
    if item.downcast::<TextInput>().is_some() {
        let start = item.map_to_window(Default::default());
        let size = item.geometry().size;
        return x >= start.x
            && y >= start.y
            && x < start.x + size.width
            && y < start.y + size.height
            && item.is_visible();
    }
    let mut child = item.first_child();
    while let Some(node) = child {
        if hits_text(&node, x, y) {
            return true;
        }
        child = node.next_sibling();
    }
    false
}

fn target(ui: &MainWindow, x: f32, y: f32) -> Option<Hit> {
    let ctrl = ui.global::<BlockSelectionControls>();
    for panel in ui.get_vault_panels().iter() {
        let file = panel.current.id;
        let block = ctrl.invoke_hit(file.clone(), x, y);
        if !block.is_empty() {
            let cell = ui
                .global::<crate::TableControls>()
                .invoke_hit(file.clone(), x, y);
            return Some(Hit { file, block, cell });
        }
    }
    None
}

pub(super) fn wire(ui: &MainWindow) {
    let win = ui.as_weak();
    #[cfg(not(target_arch = "wasm32"))]
    let mut keyboard = crate::hotkey_input::Desktop::default();
    let mut mouse = (0., 0.);
    let mut modifiers = ModifiersState::default();
    let mut drag: Option<Hit> = None;
    let mut last_text: Option<(Id, Id)> = None;
    let mut last_range: Option<Id> = None;
    let mut modifier_click = false;
    ui.window().on_winit_window_event(move |window, event| {
        let Some(ui) = win.upgrade() else {
            return EventResult::Propagate;
        };
        #[cfg(not(target_arch = "wasm32"))]
        if keyboard.event(&ui, event) {
            return EventResult::PreventDefault;
        }
        // A popup can receive the release after Ctrl+F was pressed in the document.
        // Winit only reports changed modifiers, including those sampled on mouse-down.
        if let WindowEvent::ModifiersChanged(current) = event {
            modifiers = current.state();
        }
        let inner = WindowInner::from_pub(window);
        let ctrl = ui.global::<BlockSelectionControls>();
        let cells = ui.global::<crate::TableControls>();
        if ui.get_mobile() || !inner.active_popups().is_empty() || !ui.get_document_input_active() {
            ctrl.set_text_dragging(false);
            drag = None;
            modifier_click = false;
            return EventResult::Propagate;
        }
        match event {
            WindowEvent::Focused(false) => {
                // Slint focuses its IME input while the browser canvas is handling pointer-down.
                #[cfg(target_arch = "wasm32")]
                if web_sys::window()
                    .and_then(|w| w.document())
                    .is_some_and(|d| d.has_focus().unwrap_or(false))
                {
                    return EventResult::Propagate;
                }
                ctrl.set_text_dragging(false);
                drag = None;
                modifier_click = false;
                modifiers = ModifiersState::default();
            }
            // The browser backend can lose the release event once the pointer leaves its canvas.
            #[cfg(target_arch = "wasm32")]
            WindowEvent::CursorLeft { .. } => {
                ctrl.set_text_dragging(false);
                drag = None;
                last_range = None;
                modifier_click = false;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(f64::from(window.scale_factor()));
                mouse = (p.x, p.y);
                if drag
                    .as_ref()
                    .is_some_and(|origin| origin.cell.id.is_empty())
                {
                    ctrl.set_tip_x(p.x);
                    ctrl.set_tip_y(p.y);
                    ctrl.set_text_dragging(true);
                }
                if let Some(origin) = &drag
                    && let Some(tip) = target(&ui, p.x, p.y)
                    && origin.file == tip.file
                {
                    if !origin.cell.id.is_empty() && origin.cell.table == tip.cell.table {
                        cells.set_file(tip.file);
                        cells.set_anchor(origin.cell.clone());
                        cells.set_tip(tip.cell);
                    } else if origin.block != tip.block {
                        cells.set_file(Id::default());
                        if last_range.as_ref() != Some(&tip.block) {
                            ctrl.invoke_range(tip.file, origin.block.clone(), tip.block.clone());
                            last_range = Some(tip.block);
                        }
                    } else if last_range.take().is_some() || ctrl.get_ids().row_count() > 0 {
                        ctrl.invoke_pick(tip.file, Id::default(), "clear".into());
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if *state == ElementState::Released {
                    ctrl.set_text_dragging(false);
                    drag = None;
                    last_range = None;
                    if std::mem::take(&mut modifier_click) {
                        return EventResult::PreventDefault;
                    }
                } else {
                    drag = None;
                    last_range = None;
                    modifier_click = false;
                    let Some(hit) = target(&ui, mouse.0, mouse.1) else {
                        return EventResult::Propagate;
                    };
                    // Controls and handles keep their own clicks. TextInput continues to own the native drag,
                    // allowing reversal into the original paragraph to restore its exact character range.
                    if hit.cell.over_menu
                        || (hit.cell.id.is_empty()
                            && !hits_text(&ItemRc::new_root(inner.component()), mouse.0, mouse.1))
                    {
                        return EventResult::Propagate;
                    }
                    if !hit.cell.id.is_empty() {
                        if cells.get_file() == hit.file
                            && cells.get_anchor().table == hit.cell.table
                            && (cells.get_extending() || modifiers.shift_key())
                        {
                            cells.set_tip(hit.cell);
                            cells.set_extending(false);
                            modifier_click = true;
                            return EventResult::PreventDefault;
                        }
                        cells.set_file(hit.file.clone());
                        cells.set_anchor(hit.cell.clone());
                        cells.set_tip(hit.cell.clone());
                    } else {
                        cells.set_file(Id::default());
                    }
                    if modifiers.control_key() || modifiers.super_key() {
                        ctrl.invoke_pick(hit.file, hit.block, "toggle".into());
                        modifier_click = true;
                        return EventResult::PreventDefault;
                    }
                    if modifiers.shift_key() {
                        if ctrl.get_file() == hit.file && ctrl.get_ids().row_count() > 0 {
                            ctrl.invoke_pick(hit.file, hit.block, "extend".into());
                            modifier_click = true;
                        } else if let Some((file, anchor)) = &last_text
                            && file == &hit.file
                            && anchor != &hit.block
                        {
                            ctrl.invoke_range(hit.file, anchor.clone(), hit.block);
                            modifier_click = true;
                        }
                        if modifier_click {
                            return EventResult::PreventDefault;
                        }
                    } else {
                        last_text = Some((hit.file.clone(), hit.block.clone()));
                        if ctrl.get_ids().row_count() > 0 {
                            ctrl.invoke_pick(hit.file.clone(), Id::default(), "clear".into());
                        }
                        ctrl.set_text_file(hit.file.clone());
                        ctrl.set_text_anchor(hit.block.clone());
                        drag = Some(hit);
                    }
                }
            }
            _ => {}
        }
        EventResult::Propagate
    });
}
