use crate::{
    HotkeyControls, HotkeyEntry, MainWindow, Result, SectionView, model, settings, storage::Store,
};
use arx_core::runtime::ServicePlugin;
use arx_hotkeys::{Binding, Registry, format_chord};
use slint::{ComponentHandle, Model, SharedString};

const DEVICE_KEY: &str = "arxhub.device.hotkeys";

pub(crate) fn load(store: &Store, registry: &Registry) -> Result<()> {
    if let Some(raw) = store.device_value(DEVICE_KEY)? {
        registry.load_overrides(&raw)?;
    }
    Ok(())
}

pub(crate) fn mac_labels() -> bool {
    crate::hotkey_input::is_macos()
}

pub(crate) fn plugin() -> ServicePlugin {
    ServicePlugin::new("hotkey-settings", |ctx| {
        let store = ctx.get::<Store>()?.clone();
        let registry = ctx.get::<Registry>()?.clone();
        let startup_error = load(&store, &registry)
            .err()
            .map(|error| arx_i18n::tr!("Could not read device shortcuts · {error}"; error));
        let map = Keymap {
            store,
            registry,
            mac: mac_labels(),
            startup_error: std::rc::Rc::new(std::cell::RefCell::new(startup_error)),
        };
        ctx.contribute(
            settings::HOTKEYS,
            settings::Section::new(40, arx_i18n::msgid!("Keyboard shortcuts"), move |ui| {
                map.wire(ui)
            }),
        )
    })
    .requires::<Store>()
    .requires::<Registry>()
    .contributes::<settings::Section>()
}

pub(crate) fn active(ui: &MainWindow) -> bool {
    ui.get_active_view() == SectionView::Settings
        && !ui.get_active_section().is_empty()
        && ui.get_settings_selected() == settings::HOTKEYS
        && !ui.global::<HotkeyControls>().get_edit_id().is_empty()
}

pub(crate) fn capture(ui: &MainWindow, chord: &str, repeat: bool) -> Option<bool> {
    if !active(ui) {
        return None;
    }
    let controls = ui.global::<HotkeyControls>();
    if repeat {
        return Some(true);
    }
    if controls.get_candidate().is_empty() {
        controls.invoke_record(chord.into());
    } else if chord == "Escape" {
        controls.invoke_cancel();
    } else {
        // Confirmation buttons keep their native keyboard navigation even if menu keys were reassigned.
        return Some(!matches!(chord, "Tab" | "Shift+Tab" | "Enter" | "Space"));
    }
    Some(true)
}

#[derive(Clone)]
struct Keymap {
    store: Store,
    registry: Registry,
    mac: bool,
    startup_error: std::rc::Rc<std::cell::RefCell<Option<String>>>,
}

fn command_title(title: &str) -> String {
    for verb in [
        arx_i18n::msgid!("Move cursor"),
        arx_i18n::msgid!("Extend selection"),
    ] {
        if let Some(direction) = title.strip_prefix(verb).and_then(|s| s.strip_prefix(' ')) {
            return format!(
                "{} {}",
                arx_i18n::translate(verb),
                arx_i18n::translate(direction)
            );
        }
    }
    arx_i18n::translate(title).to_owned()
}

impl Keymap {
    fn wire(&self, ui: &MainWindow) {
        let controls = ui.global::<HotkeyControls>();
        let callback = |f: fn(&Self, &MainWindow)| {
            let map = self.clone();
            let window = ui.as_weak();
            move || {
                if let Some(ui) = window.upgrade() {
                    f(&map, &ui);
                }
            }
        };
        let with_text = |f: fn(&Self, &MainWindow, &str)| {
            let map = self.clone();
            let window = ui.as_weak();
            move |value: SharedString| {
                if let Some(ui) = window.upgrade() {
                    f(&map, &ui, &value);
                }
            }
        };
        controls.on_refresh(callback(Self::refresh));
        controls.on_edit(with_text(Self::edit));
        controls.on_record(with_text(Self::record));
        controls.on_apply(callback(Self::apply));
        controls.on_cancel(callback(Self::cancel));
        controls.on_reset(callback(Self::reset));
        controls.on_clear(callback(Self::clear));
        self.cancel(ui);
        controls.set_revision(controls.get_revision().wrapping_add(1));
    }

    fn label(&self, chord: &str) -> String {
        if chord.is_empty() {
            arx_i18n::tr!("Unassigned").into()
        } else {
            format_chord(chord, self.mac)
        }
    }

    fn refresh(&self, ui: &MainWindow) {
        let c = ui.global::<HotkeyControls>();
        let query = c.get_query().trim().to_lowercase();
        let mut entries = self.registry.list();
        for binding in &mut entries {
            binding.title = command_title(&binding.title);
        }
        let layer_title = |id: &str| arx_i18n::translate(&self.registry.layer_title(id)).to_owned();
        let selected = usize::try_from(c.get_layer())
            .ok()
            .and_then(|i| c.get_layer_ids().row_data(i))
            .unwrap_or_default();
        let mut layers: Vec<_> = entries
            .iter()
            .map(|b| (layer_title(&b.layer), b.layer.clone()))
            .collect();
        layers.sort();
        layers.dedup();
        c.set_layers(model(
            std::iter::once(arx_i18n::tr!("All scopes").into())
                .chain(layers.iter().map(|(title, _)| title.as_str().into()))
                .collect(),
        ));
        c.set_layer_ids(model(
            std::iter::once(SharedString::default())
                .chain(layers.iter().map(|(_, id)| id.as_str().into()))
                .collect(),
        ));
        let index = layers
            .iter()
            .position(|(_, id)| id == selected.as_str())
            .map_or(0, |i| (i + 1) as i32);
        c.set_layer(index);
        entries.sort_by_cached_key(|b| {
            (
                layer_title(&b.layer),
                b.layer.clone(),
                b.title.to_lowercase(),
                b.id.clone(),
            )
        });
        let mut rows = Vec::new();
        let mut previous = String::new();
        for b in entries {
            if index != 0 && selected.as_str() != b.layer {
                continue;
            }
            let layer = layer_title(&b.layer);
            let shortcut = self.label(&b.chord);
            let matches = [&b.title, &layer, &b.id, &b.chord, &shortcut]
                .iter()
                .any(|value| value.to_lowercase().contains(&query));
            if !matches {
                continue;
            }
            let group = previous != b.layer;
            previous = b.layer;
            rows.push(HotkeyEntry {
                id: b.id.into(),
                title: b.title.into(),
                layer: layer.into(),
                shortcut: shortcut.into(),
                group,
            });
        }
        c.set_rows(model(rows));
    }

    fn binding(&self, id: &str) -> Option<Binding> {
        self.registry.list().into_iter().find(|b| b.id == id)
    }

    fn cancel(&self, ui: &MainWindow) {
        let c = ui.global::<HotkeyControls>();
        c.set_edit_id("".into());
        c.set_candidate("".into());
        c.set_conflict("".into());
        let mut diagnostics = self.registry.conflicts();
        diagnostics.extend(self.startup_error.borrow().iter().cloned());
        c.set_status(diagnostics.join("\n").into());
        self.refresh(ui);
    }

    fn edit(&self, ui: &MainWindow, id: &str) {
        let Some(binding) = self.binding(id) else {
            self.cancel(ui);
            return;
        };
        let c = ui.global::<HotkeyControls>();
        c.set_edit_id(binding.id.into());
        c.set_edit_title(command_title(&binding.title).into());
        c.set_edit_layer(arx_i18n::translate(&self.registry.layer_title(&binding.layer)).into());
        c.set_current(self.label(&binding.chord).into());
        c.set_assigned(!binding.chord.is_empty());
        c.set_customized(self.registry.overridden(id));
        c.set_candidate("".into());
        c.set_conflict("".into());
        c.set_status("".into());
    }

    fn record(&self, ui: &MainWindow, value: &str) {
        let c = ui.global::<HotkeyControls>();
        if !c.get_candidate().is_empty() {
            return;
        }
        let Some(binding) = self.binding(c.get_edit_id().as_str()) else {
            self.cancel(ui);
            return;
        };
        let chord = match arx_hotkeys::validate_assignment(value) {
            Ok(chord) => chord,
            Err(error) => {
                c.set_status(error.into());
                return;
            }
        };
        let owner = self
            .registry
            .list()
            .into_iter()
            .find(|b| b.id != binding.id && b.layer == binding.layer && b.chord == chord);
        c.set_conflict(
            owner.map_or_else(SharedString::default, |b| command_title(&b.title).into()),
        );
        c.set_proposed(self.label(&chord).into());
        c.set_candidate(chord.into());
        c.set_status("".into());
    }

    fn save(&self, ui: &MainWindow, edit: impl FnOnce() -> std::result::Result<(), String>) {
        let c = ui.global::<HotkeyControls>();
        let previous = self.registry.overrides_json();
        if let Err(error) = edit() {
            c.set_status(error.into());
        } else if let Err(error) = self
            .store
            .set_device_value(DEVICE_KEY, &self.registry.overrides_json())
        {
            let _ = self.registry.load_overrides(&previous);
            c.set_status(arx_i18n::tr!("Could not save shortcut · {error}"; error).into());
        } else {
            self.startup_error.borrow_mut().take();
            c.set_revision(c.get_revision().wrapping_add(1));
            self.cancel(ui);
        }
    }

    fn apply(&self, ui: &MainWindow) {
        let c = ui.global::<HotkeyControls>();
        let (id, value) = (c.get_edit_id(), c.get_candidate());
        if id.is_empty() || value.is_empty() {
            return;
        }
        self.save(ui, || {
            if c.get_conflict().is_empty() {
                self.registry.rebind(&id, Some(&value))
            } else {
                self.registry.replace(&id, Some(&value))
            }
        });
    }

    fn clear(&self, ui: &MainWindow) {
        let id = ui.global::<HotkeyControls>().get_edit_id();
        self.save(ui, || self.registry.rebind(&id, None));
    }

    fn reset(&self, ui: &MainWindow) {
        let c = ui.global::<HotkeyControls>();
        let id = c.get_edit_id();
        let Some(chord) = self.registry.default_chord(&id) else {
            return;
        };
        // Restoring a default may displace a command reassigned to these keys.
        if !chord.is_empty() {
            c.set_candidate("".into());
            self.record(ui, &chord);
            if !c.get_conflict().is_empty() {
                return;
            }
        }
        self.save(ui, || self.registry.reset(&id));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn settings_record_replace_cancel_reset_and_restore_on_device() -> Result<()> {
        crate::tests::headless()?;
        let temp = tempfile::tempdir()?;
        let store = Store {
            dir: temp.path().into(),
        };
        store.set_device_value(DEVICE_KEY, "damaged")?;
        let app = crate::boot(store.clone(), false, &[])?;
        let ui = MainWindow::new()?;
        settings::wire(&ui, app.services())?;
        ui.set_active_section("settings".into());
        ui.set_active_view(SectionView::Settings);
        ui.set_settings_selected(settings::HOTKEYS.into());
        let c = ui.global::<HotkeyControls>();
        assert!(c.get_status().contains("Could not read"));
        let document_layer = c
            .get_layers()
            .iter()
            .position(|label| label == "Note")
            .unwrap();
        c.set_layer(document_layer as i32);
        c.invoke_refresh();
        assert!(c.get_rows().row_count() > 1);
        assert!(c.get_rows().iter().all(|row| row.layer == "Note"));
        c.set_query("FIND IN NOTE".into());
        c.invoke_refresh();
        assert_eq!(c.get_rows().row_count(), 1);
        assert_eq!(c.get_rows().row_data(0).unwrap().id, "document.find");
        c.invoke_edit("document.find".into());
        assert_eq!(capture(&ui, "F3", false), Some(true));
        assert_eq!(c.get_conflict(), "Next match");
        assert_eq!(capture(&ui, "Tab", false), Some(false));
        assert_eq!(capture(&ui, "Mod+G", false), Some(true));
        assert_eq!(c.get_candidate(), "F3");
        c.invoke_cancel();
        assert_eq!(capture(&ui, "Tab", false), None);
        assert_eq!(store.device_value(DEVICE_KEY)?.as_deref(), Some("damaged"));
        c.invoke_edit("document.find".into());
        assert_eq!(capture(&ui, "Escape", false), Some(true));
        assert_eq!(capture(&ui, "Escape", true), Some(true));
        assert_eq!(c.get_candidate(), "Escape");
        c.invoke_apply();
        let registry = app.services().get::<Registry>()?;
        assert_eq!(
            registry.resolve(&["document"], "Escape").unwrap().id,
            "document.find"
        );
        c.invoke_edit("document.find".into());
        assert_eq!(capture(&ui, "F3", false), Some(true));
        c.invoke_apply();
        assert_eq!(
            registry.resolve(&["document"], "F3").unwrap().id,
            "document.find"
        );
        assert_eq!(
            registry
                .list()
                .iter()
                .find(|b| b.id == "document.next")
                .unwrap()
                .chord,
            ""
        );
        let next = crate::boot(store.clone(), false, &[])?;
        settings::wire(&ui, next.services())?;
        let registry = next.services().get::<Registry>()?;
        assert_eq!(
            registry.resolve(&["document"], "F3").unwrap().id,
            "document.find"
        );
        c.invoke_edit("document.next".into());
        c.invoke_reset();
        assert_eq!(c.get_candidate(), "F3");
        assert_eq!(c.get_conflict(), "Find in note");
        c.invoke_cancel();
        c.invoke_edit("document.find".into());
        c.invoke_reset();
        c.invoke_edit("document.next".into());
        c.invoke_reset();
        assert_eq!(registry.overrides_json(), "{}");
        c.invoke_edit("document.find".into());
        c.invoke_clear();
        assert!(registry.resolve(&["document"], "Mod+F").is_none());
        c.invoke_edit("document.find".into());
        assert!(!c.get_assigned());
        c.invoke_reset();
        assert_eq!(store.device_value(DEVICE_KEY)?.as_deref(), Some("{}"));
        Ok(())
    }

    #[test]
    fn failed_device_write_keeps_previous_key_and_editable_candidate() -> Result<()> {
        crate::tests::headless()?;
        let temp = tempfile::tempdir()?;
        let store = Store {
            dir: temp.path().into(),
        };
        let app = crate::boot(store.clone(), false, &[])?;
        let ui = MainWindow::new()?;
        settings::wire(&ui, app.services())?;
        let c = ui.global::<HotkeyControls>();
        c.invoke_edit("document.find".into());
        c.invoke_record("Mod+Alt+G".into());
        std::fs::create_dir_all(store.dir.join("device").join(DEVICE_KEY))?;
        c.invoke_apply();
        assert!(c.get_status().contains("Could not save"));
        assert_eq!(c.get_candidate(), "Mod+Alt+G");
        assert_eq!(app.services().get::<Registry>()?.overrides_json(), "{}");
        Ok(())
    }
}
