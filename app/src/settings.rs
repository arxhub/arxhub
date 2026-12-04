use crate::{MainWindow, Result, SettingsControls, SettingsEntry, model};
use arx_core::{Extensions, runtime::ServicePlugin};
use slint::ComponentHandle;
use std::rc::Rc;

include!(concat!(env!("OUT_DIR"), "/settings-ids.rs"));

#[derive(Clone)]
pub struct Section {
    order: u16,
    label: &'static str,
    bind: Rc<dyn Fn(&MainWindow)>,
    staged: Option<StagedSection>,
}

impl Section {
    pub fn new(order: u16, label: &'static str, bind: impl Fn(&MainWindow) + 'static) -> Self {
        Self {
            order,
            label,
            bind: Rc::new(bind),
            staged: None,
        }
    }

    pub fn with_draft(
        mut self,
        state: fn(&MainWindow) -> DraftState,
        commit: impl Fn(&MainWindow) -> Result<()> + 'static,
        discard: fn(&MainWindow),
    ) -> Self {
        self.staged = Some(StagedSection {
            state,
            commit: Rc::new(commit),
            discard,
        });
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DraftState {
    Clean,
    Valid,
    Invalid,
}

type Commit = Rc<dyn Fn(&MainWindow) -> Result<()>>;

#[derive(Clone)]
struct StagedSection {
    state: fn(&MainWindow) -> DraftState,
    commit: Commit,
    discard: fn(&MainWindow),
}

#[derive(Clone)]
struct Settings(Rc<[(&'static str, Section)]>);

impl Settings {
    fn staged(&self) -> impl Iterator<Item = (&'static str, &StagedSection)> {
        self.0.iter().filter_map(|(_, section)| {
            section
                .staged
                .as_ref()
                .map(|stage| (arx_i18n::translate(section.label), stage))
        })
    }

    fn refresh(&self, ui: &MainWindow) {
        let mut pending = 0;
        let mut invalid = None;
        for (label, stage) in self.staged() {
            let state = (stage.state)(ui);
            pending += i32::from(state != DraftState::Clean);
            if state == DraftState::Invalid && invalid.is_none() {
                invalid = Some(label);
            }
        }
        let controls = ui.global::<SettingsControls>();
        if let Some(label) = invalid {
            controls.set_status(arx_i18n::tr!("Check the “{label}” section"; label).into());
        } else if controls.get_invalid() {
            controls.set_status("".into());
        }
        controls.set_pending(pending);
        controls.set_invalid(invalid.is_some());
    }

    fn save(&self, ui: &MainWindow) {
        let controls = ui.global::<SettingsControls>();
        if self
            .staged()
            .any(|(_, stage)| (stage.state)(ui) == DraftState::Invalid)
        {
            self.refresh(ui);
            return;
        }
        let mut saved = false;
        for (label, stage) in self.staged() {
            if (stage.state)(ui) == DraftState::Valid {
                if let Err(error) = (stage.commit)(ui) {
                    controls.set_status(format!("{label} · {error}").into());
                    self.refresh(ui);
                    return;
                }
                saved = true;
            }
        }
        if saved {
            controls.set_status(arx_i18n::tr!("Settings saved").into());
        }
        self.refresh(ui);
    }
}

pub fn plugin() -> ServicePlugin {
    ServicePlugin::new("settings", |ctx| {
        ctx.contribute(
            "settings",
            crate::shell::Section::new(
                90,
                arx_i18n::msgid!("Settings"),
                crate::SectionView::Settings,
            ),
        )?;
        let mut sections = Vec::new();
        for (id, section) in ctx.contributions::<Section>()? {
            if !BUILT_IN.contains(&id) {
                return Err(format!("settings section has no built-in view: {id}").into());
            }
            if section.label.trim().is_empty() {
                return Err(format!("settings section has no label: {id}").into());
            }
            sections.push((id, section.clone()));
        }
        sections.sort_by_key(|(id, section)| (section.order, *id));
        ctx.publish(Settings(sections.into()))
    })
    .collects::<Section>()
    .contributes::<crate::shell::Section>()
    .provides::<Settings>()
}

pub(super) fn labels(ui: &MainWindow, services: &Extensions) -> Result<()> {
    let settings = services.get::<Settings>()?;
    ui.set_settings_sections(model(
        settings
            .0
            .iter()
            .filter(|(id, _)| *id != ATTACHMENTS)
            .map(|(id, section)| SettingsEntry {
                id: (*id).into(),
                label: arx_i18n::translate(section.label).into(),
            })
            .collect(),
    ));
    Ok(())
}

pub fn wire(ui: &MainWindow, services: &Extensions) -> Result<()> {
    let settings = services.get::<Settings>()?;
    ui.global::<crate::DataControls>()
        .set_has_attachments(settings.0.iter().any(|(id, _)| *id == ATTACHMENTS));
    let window = ui.as_weak();
    ui.global::<crate::DataControls>()
        .on_open_documents(move |action, id| {
            if let Some(ui) = window.upgrade() {
                ui.invoke_open_settings_documents(action, id);
            }
        });
    let selected = ui.get_settings_selected();
    if !selected.is_empty() && !settings.0.iter().any(|(id, _)| *id == selected.as_str()) {
        ui.set_settings_selected("".into());
    }
    for (_, section) in settings.0.iter() {
        (section.bind)(ui);
    }
    labels(ui, services)?;
    let controls = ui.global::<SettingsControls>();
    let window = ui.as_weak();
    let staged = settings.clone();
    controls.on_refresh(move || {
        let Some(ui) = window.upgrade() else { return };
        ui.global::<SettingsControls>().set_status("".into());
        staged.refresh(&ui);
    });
    let window = ui.as_weak();
    let staged = settings.clone();
    controls.on_save_all(move || {
        if let Some(ui) = window.upgrade() {
            staged.save(&ui);
        }
    });
    let window = ui.as_weak();
    let staged = settings.clone();
    controls.on_discard_all(move || {
        let Some(ui) = window.upgrade() else { return };
        for (_, stage) in staged.staged() {
            if (stage.state)(&ui) != DraftState::Clean {
                (stage.discard)(&ui);
            }
        }
        ui.global::<SettingsControls>().set_status("".into());
        staged.refresh(&ui);
    });
    settings.refresh(ui);
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{
        AppearanceControls, AttachmentControls, Theme, ThemeChoice, appearance, attachments,
        storage::Store, workspace_plugins,
    };
    use arx_core::runtime::Runtime;
    use slint::{ComponentHandle, Model};

    #[test]
    fn window_binds_active_sections_and_reopens_device_preferences() -> Result<()> {
        crate::tests::headless()?;
        let temp = tempfile::tempdir()?;
        let store = Store {
            dir: temp.path().into(),
        };
        let ui = MainWindow::new()?;
        slint::select_bundled_translation("en")?;
        for with_attachments in [true, false] {
            let mut plugins = workspace_plugins(store.clone(), false);
            if with_attachments {
                plugins.push(attachments::settings_plugin());
            }
            plugins.push(appearance::plugin());
            let mut runtime = Runtime::launch(plugins, &["settings", "appearance"])?;
            wire(&ui, runtime.services())?;
            let entries = ui.get_settings_sections();
            assert_eq!(
                ui.global::<crate::DataControls>().get_has_attachments(),
                with_attachments
            );
            assert_eq!(
                ui.global::<crate::DataControls>()
                    .get_navigation()
                    .description,
                if with_attachments {
                    "Vaults and attachments"
                } else {
                    "Vaults"
                }
            );
            let plugins = ui.global::<crate::PluginControls>();
            for enabled in [true, false] {
                plugins.set_sheets_enabled(enabled);
                assert_eq!(
                    plugins.get_navigation().description,
                    if enabled {
                        "Spreadsheets enabled"
                    } else {
                        "Spreadsheets disabled"
                    }
                );
            }
            let expected = [
                (APPEARANCE, "Appearance"),
                (DATA, "Data"),
                (PLUGINS, "Plugins"),
                (HOTKEYS, "Keyboard shortcuts"),
                (ABOUT, "About"),
            ];
            assert_eq!(
                ui.global::<crate::AboutControls>().get_version(),
                env!("CARGO_PKG_VERSION")
            );
            assert_eq!(entries.row_count(), expected.len());
            for (entry, &(id, label)) in entries.iter().zip(&expected) {
                assert_eq!(entry.id.as_str(), id);
                assert_eq!(entry.label.as_str(), label);
            }
            let theme = ui.global::<Theme>();
            let changes = ui.global::<SettingsControls>();
            if with_attachments {
                assert_eq!(theme.get_choice(), ThemeChoice::System);
                std::fs::write(temp.path().join("theme"), "dark")?;
                wire(&ui, runtime.services())?;
                assert_eq!(theme.get_choice(), ThemeChoice::Dark);
                for choice in [ThemeChoice::Light, ThemeChoice::System, ThemeChoice::Slate] {
                    ui.global::<AppearanceControls>()
                        .invoke_select_theme(choice);
                    assert_eq!(theme.get_choice(), choice);
                    assert_eq!(
                        ui.global::<AppearanceControls>()
                            .get_navigation()
                            .description
                            .as_str(),
                        format!("Theme · {}", theme.invoke_title(choice))
                    );
                }
                let attachments = ui.global::<AttachmentControls>();
                attachments.set_automatic(true);
                attachments.set_unit(0);
                attachments.invoke_edit("4097".into());
                changes.invoke_save_all();
                assert_eq!(attachments.get_download_limit(), "4097");
                assert_eq!(attachments.get_unit(), 0);
                attachments.set_automatic(false);
                attachments.invoke_change();
                changes.invoke_save_all();
                attachments.set_automatic(true);
                attachments.set_unit(0);
                attachments.invoke_edit(" 4294967296 ".into());
                assert_eq!(attachments.get_download_limit(), "0");
                assert_eq!(changes.get_pending(), 1);
                assert!(!changes.get_invalid());

                let mut next = workspace_plugins(store.clone(), true);
                next.extend([attachments::settings_plugin(), appearance::plugin()]);
                runtime = Runtime::launch(next, &["settings", "appearance"])?;
                ui.set_settings_selected(APPEARANCE.into());
                wire(&ui, runtime.services())?;
                assert_eq!(attachments.get_draft_limit(), " 4294967296 ");
                assert_eq!(changes.get_pending(), 1);

                let config = temp.path().join("device/plugins/lfs-policy/config.toml");
                std::fs::remove_file(&config)?;
                std::fs::create_dir_all(&config)?;
                changes.invoke_save_all();
                assert_eq!(attachments.get_download_limit(), "0");
                assert_eq!(attachments.get_draft_limit(), " 4294967296 ");
                assert_eq!(changes.get_pending(), 1);
                assert!(
                    attachments
                        .get_status()
                        .starts_with("Could not save the limit")
                );
                assert!(changes.get_status().starts_with("Attachments"));
                std::fs::remove_dir(&config)?;

                changes.invoke_save_all();
                assert_eq!(attachments.get_download_limit(), "4294967296");
                assert_eq!(attachments.get_draft_limit(), "4096");
                assert_eq!(attachments.get_unit(), 2);
                assert!(attachments.get_status().is_empty());
                assert_eq!(changes.get_status(), "Settings saved");
                assert_eq!(changes.get_pending(), 0);
                for bad_value in ["", "-1", "1.5", "18446744073709551616"] {
                    attachments.invoke_edit(bad_value.into());
                    assert!(changes.get_invalid());
                    assert_eq!(changes.get_status(), "Check the “Attachments” section");
                    changes.invoke_save_all();
                    assert_eq!(
                        attachments.get_status(),
                        "Enter a positive whole number in the selected unit"
                    );
                    assert_eq!(attachments.get_download_limit(), "4294967296");
                    assert_eq!(attachments.get_draft_limit(), bad_value);
                }
                changes.invoke_discard_all();
                assert_eq!(attachments.get_draft_limit(), "4096");
                assert_eq!(attachments.get_unit(), 2);
                assert!(attachments.get_status().is_empty());
                assert_eq!(changes.get_pending(), 0);
                ui.set_settings_selected(ATTACHMENTS.into());
                attachments.invoke_edit("0".into());
            } else {
                assert_eq!(theme.get_choice(), ThemeChoice::Slate);
                assert!(ui.get_settings_selected().is_empty());
                assert_eq!(changes.get_pending(), 0);
                changes.invoke_save_all();
            }
            assert_eq!(
                runtime
                    .services()
                    .get::<Rc<attachments::Limit>>()?
                    .value()?,
                1_u64 << 32
            );
            assert_eq!(store.read()?, None);
            assert!(
                temp.path()
                    .join("device/plugins/appearance/config.toml")
                    .is_file()
            );
        }
        Ok(())
    }
}
