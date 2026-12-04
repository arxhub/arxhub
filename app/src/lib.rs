mod appearance;
mod compose_blocks;
mod equations;
mod language;
pub use compose_blocks::register as register_compose_block;
mod attachments;
mod block_actions;
mod block_keys;
pub use block_actions::BlockAction;
pub use shared::{SharedBlock as ComposeBlockContext, SharedBlockHandlers as ComposeBlockHandlers};
mod documents;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod documents_tests;
mod hotkey_commands;
mod hotkey_input;
mod hotkey_settings;
mod hotkeys;
mod panels;
mod picker;
mod settings;
mod shared;
mod sheets_ui;
mod shell;
mod storage;
mod structures;
mod text_editors;
mod vault_import;
mod vault_store;

use arx_collaboration::{arx_format_plugin, arxs_format_plugin, format_registry_plugin};
use arx_core::runtime::{Runtime, ServicePlugin};
use arx_editor::EditorExtension;
use arx_space::legacy::{self, LocalWorkspace, SavedNote};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{cell::RefCell, rc::Rc};
use storage::Store;

slint::include_modules!();

include!(concat!(env!("OUT_DIR"), "/external-compose.rs"));

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn boot(store: Store, sheets: bool, extra: &[fn() -> ServicePlugin]) -> Result<Runtime> {
    let mut plugins = workspace_plugins(store, sheets);
    plugins.extend([
        language::plugin(),
        appearance::plugin(),
        attachments::settings_plugin(),
    ]);
    plugins.extend(extra.iter().map(|make| make()));
    Ok(Runtime::launch(
        plugins,
        &[
            "shell",
            "documents",
            "editor",
            "settings",
            "appearance",
            "localization",
            "hotkeys",
        ],
    )?)
}

fn workspace_plugins(store: Store, sheets: bool) -> Vec<ServicePlugin> {
    #[cfg(not(target_arch = "wasm32"))]
    let vfs = arx_foundation::vfs_plugin(store.dir.join("vault"), store.dir.join("device"));
    let mut plugins = vec![
        shell::plugin(),
        arx_hotkeys::plugin(),
        hotkey_commands::plugin(),
        hotkey_settings::plugin(),
        arx_siyuan::plugin(),
        ServicePlugin::new("documents", move |c| {
            c.contribute(
                "documents",
                shell::Section::new(10, arx_i18n::msgid!("Documents"), SectionView::Documents),
            )?;
            c.contribute(
                settings::DATA,
                settings::Section::new(20, arx_i18n::msgid!("Data"), |_| {}),
            )?;
            c.contribute(
                settings::PLUGINS,
                settings::Section::new(30, arx_i18n::msgid!("Plugins"), |_| {}),
            )?;
            c.publish(store)
        })
        .contributes::<shell::Section>()
        .contributes::<settings::Section>()
        .provides::<Store>(),
        ServicePlugin::new("editor", |c| {
            c.contribute("arx", FileView::Note)?;
            c.publish(EditorExtension::default())
        })
        .contributes::<FileView>()
        .requires::<Store>()
        .provides::<EditorExtension>(),
        ServicePlugin::new("about", |ctx| {
            ctx.contribute(
                settings::ABOUT,
                settings::Section::new(100, arx_i18n::msgid!("About"), |ui| {
                    ui.global::<AboutControls>()
                        .set_version(env!("CARGO_PKG_VERSION").into());
                }),
            )?;
            Ok(())
        })
        .contributes::<settings::Section>(),
        settings::plugin(),
        attachments::policy_plugin(),
        shared::plugin(),
        arx_format_plugin(),
        arxs_format_plugin(),
        text_editors::plugin(),
        block_actions::plugin(),
        compose_blocks::plugin(),
        arx_space::lfs_format::lfs_format_plugin(),
        format_registry_plugin(),
    ];
    plugins.extend(external_compose_plugins());
    plugins.extend(arx_collaboration::text_format_plugins());
    if sheets {
        plugins.push(sheets_ui::plugin());
    }
    #[cfg(not(target_arch = "wasm32"))]
    plugins.extend([
        vfs,
        arx_foundation::config_plugin(),
        arx_space::lfs::lfs_policy_plugin(),
    ]);
    plugins
}

fn model<T: Clone + 'static>(values: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(values))
}

fn field(key: &str, label: &str, value: &str) -> BlockField {
    BlockField {
        key: key.into(),
        label: label.into(),
        value: value.into(),
    }
}

fn update_field(rows: &ModelRc<FieldRow>, key: &str, value: slint::SharedString) {
    for row in rows.iter() {
        if let Some((at, mut field)) = row
            .fields
            .iter()
            .enumerate()
            .find(|(_, field)| field.key == key)
        {
            if field.value != value {
                field.value = value;
                row.fields.set_row_data(at, field);
            }
            break;
        }
    }
}

enum Authority {
    Legacy(Option<String>),
    Migrated,
}

struct Session {
    extra_plugins: &'static [fn() -> ServicePlugin],
    app: Runtime,
    navigation: shell::Workspace,
    panels: panels::Panels,
    documents: documents::Documents,
    workspace: LocalWorkspace,
    saved: SavedNote,
    authority: Authority,
    saved_heads: Vec<arx_collaboration::ChangeHash>,
}

impl Session {
    #[cfg(test)]
    fn open(store: Store) -> Result<Self> {
        Self::open_with_plugins(store, &[])
    }

    fn open_with_plugins(
        store: Store,
        extra_plugins: &'static [fn() -> ServicePlugin],
    ) -> Result<Self> {
        #[cfg(not(target_arch = "wasm32"))]
        let migrated = legacy::load_dir(&store.dir);
        #[cfg(target_arch = "wasm32")]
        let migrated = legacy::load_browser();
        let (mut workspace, authority) = match migrated.map_err(|error| error.to_string())? {
            Some(workspace) => (workspace, Authority::Migrated),
            None => {
                let previous = store.read()?;
                let demo;
                let raw = if let Some(raw) = &previous {
                    raw.as_str()
                } else {
                    demo = serde_json::to_string(&SavedNote {
                        object_ids: None,
                        note: include_str!("../../editor/fixtures/Заметка.arx").into(),
                        workbook: include_str!("../../editor/fixtures/План.arxs").into(),
                        sheets_enabled: true,
                    })?;
                    demo.as_str()
                };
                (
                    LocalWorkspace::import(raw).map_err(|error| error.to_string())?,
                    Authority::Legacy(previous),
                )
            }
        };
        workspace.sheets_enabled = store.sheets_enabled(workspace.sheets_enabled)?;
        let app = boot(store, workspace.sheets_enabled, extra_plugins)?;
        let navigation = shell::Workspace::new(app.services().get::<shell::Shell>()?);
        let saved = Self::snapshot(&workspace)?;
        let panels = panels::Panels::new(&workspace.note_id);
        let documents = documents::Documents::load(
            app.services().get::<Store>()?,
            app.services().get::<arx_collaboration::FormatRegistry>()?,
        )?;
        Ok(Self {
            extra_plugins,
            documents,
            app,
            navigation,
            panels,
            saved_heads: workspace.replica.heads(),
            workspace,
            saved,
            authority,
        })
    }

    fn snapshot(workspace: &LocalWorkspace) -> Result<SavedNote> {
        Ok(SavedNote {
            object_ids: Some((workspace.note_id.clone(), workspace.workbook_id.clone())),
            note: String::from_utf8(workspace.replica.file(&workspace.note_id)?)?,
            workbook: String::from_utf8(workspace.replica.file(&workspace.workbook_id)?)?,
            sheets_enabled: workspace.sheets_enabled,
        })
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    fn blocks(&self) -> Result<ModelRc<BlockRow>> {
        let views = shared::views(self.app.services());
        Ok(model(shared::project_blocks(
            &self.workspace.replica,
            &self.workspace.note_id,
            &views,
            shared::BlockStyle::Local,
        )?))
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    fn edit(&mut self, id: &str, key: &str, value: &str) -> Result<()> {
        let views = shared::views(self.app.services());
        shared::edit_block(
            &mut self.workspace.replica,
            id,
            key,
            value,
            &views,
            shared::BlockStyle::Local,
        )
    }

    fn toggle(&mut self) -> Result<()> {
        let sheets = !self.workspace.sheets_enabled;
        let store = self.app.services().get::<Store>()?;
        let next = boot(store.clone(), sheets, self.extra_plugins)?;
        store.set_sheets_enabled(sheets)?;
        self.navigation
            .reconcile(next.services().get::<shell::Shell>()?);
        drop(std::mem::replace(&mut self.app, next));
        self.workspace.sheets_enabled = sheets;
        self.saved.sheets_enabled = sheets;
        Ok(())
    }

    fn sync_selection(&self, ui: &MainWindow, shell: &shell::Shell) {
        let selected = shell
            .sections()
            .iter()
            .find(|row| Some(row.id) == self.navigation.selected());
        if let Some(row) = selected {
            ui.set_active_view(row.view);
        }
        let sections = ui.get_shell_sections();
        let primary = self
            .navigation
            .mobile_row()
            .iter()
            .filter_map(|id| sections.iter().find(|row| row.id == *id))
            .collect();
        ui.set_shell_primary(model(primary));
        ui.set_active_section(selected.map_or("", |row| row.id).into());
    }

    fn navigate(&mut self, ui: &MainWindow, id: Option<&str>) -> Result<bool> {
        let shell = self.app.services().get::<shell::Shell>()?;
        let handled = if let Some(id) = id {
            self.navigation.select(shell, id) != shell::Selection::Unavailable
        } else {
            self.navigation.back(shell)
        };
        self.sync_selection(ui, shell);
        Ok(handled)
    }

    fn sync_sections(&self, ui: &MainWindow) -> Result<()> {
        let shell = self.app.services().get::<shell::Shell>()?;
        let rows = |entries: &[shell::SectionEntry]| {
            model(
                entries
                    .iter()
                    .map(|row| ShellSection {
                        id: row.id.into(),
                        label: arx_i18n::translate(&row.label).into(),
                        view: row.view,
                    })
                    .collect(),
            )
        };
        ui.set_shell_sections(rows(shell.sections()));
        self.sync_selection(ui, shell);
        Ok(())
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    fn undo(&mut self) -> Result<()> {
        self.workspace
            .replica
            .undo_local_for(&self.workspace.note_id)?;
        Ok(())
    }

    fn save_workspace(&mut self, data: SavedNote) -> Result<()> {
        match &mut self.authority {
            Authority::Legacy(previous) => {
                let raw = serde_json::to_string(&data)?;
                self.app
                    .services()
                    .get::<Store>()?
                    .write(previous.as_deref(), &raw)?;
                *previous = Some(raw);
            }
            Authority::Migrated => {
                #[cfg(not(target_arch = "wasm32"))]
                let result = self
                    .workspace
                    .save_dir(&self.app.services().get::<Store>()?.dir);
                #[cfg(target_arch = "wasm32")]
                let result = self.workspace.save_browser_locked();
                result.map_err(|error| error.to_string())?;
            }
        }
        self.saved = data;
        self.saved_heads = self.workspace.replica.heads();
        Ok(())
    }

    fn save(&mut self) -> Result<()> {
        let data = Self::snapshot(&self.workspace)?;
        let has_vault_drafts = self.documents.local.values().any(|v| v.dirty);
        if self.saved != data || !has_vault_drafts {
            self.save_workspace(data)?;
            self.documents.demo_edited = false;
        }
        let store = self.app.services().get::<Store>()?;
        for vault in self.documents.local.values_mut() {
            vault.save(store)?;
        }
        Ok(())
    }

    fn sync_status(&self, ui: &MainWindow) -> Result<()> {
        let vault_dirty = self.documents.local.values().any(|v| v.dirty);
        let mut dirty_files: Vec<slint::SharedString> = self
            .documents
            .local
            .iter()
            .flat_map(|(space, vault)| {
                vault
                    .dirty_objects
                    .iter()
                    .map(move |id| format!("{space}/{id}").into())
            })
            .collect();
        let mut dirty = vault_dirty;
        if !vault_dirty || self.documents.demo_edited {
            let current = Self::snapshot(&self.workspace)?;
            dirty |= current != self.saved;
            if current.note != self.saved.note {
                dirty_files.push(self.workspace.note_id.as_str().into());
            }
            if current.workbook != self.saved.workbook {
                dirty_files.push(self.workspace.workbook_id.as_str().into());
            }
        }
        let editor = ui.global::<EditorControls>();
        if !editor
            .get_dirty_files()
            .iter()
            .eq(dirty_files.iter().cloned())
        {
            editor.set_dirty_files(model(dirty_files));
        }
        ui.set_can_undo(
            self.workspace
                .replica
                .can_undo_local_for(&self.workspace.note_id),
        );
        if !ui.get_mobile() {
            ui.set_workbook_can_undo(
                self.workspace
                    .replica
                    .can_undo_local_for(&self.workspace.workbook_id),
            );
        }
        ui.set_dirty(dirty);
        ui.global::<PluginControls>()
            .set_sheets_enabled(self.workspace.sheets_enabled);
        if let Some(shared) = &self.documents.shared
            && let Some(message) = shared.delivery_status(&ui.get_active_vault())
        {
            let status = message.message;

            ui.set_routine_status(if dirty {
                arx_i18n::tr!("{status} · Local changes"; status).into()
            } else {
                status.into()
            });
            ui.set_activity(if message.active {
                ui.get_routine_status()
            } else {
                "".into()
            });
            return Ok(());
        }
        ui.set_activity("".into());
        ui.set_routine_status(
            if dirty {
                arx_i18n::tr!("Unsaved changes")
            } else if ui.get_active_vault() == documents::DEMO
                && matches!(self.authority, Authority::Legacy(None))
            {
                arx_i18n::tr!("Example open")
            } else if ui.get_mobile() {
                arx_i18n::tr!("Saved")
            } else {
                arx_i18n::tr!("Saved on this device")
            }
            .into(),
        );
        Ok(())
    }
}

fn finish_save(ui: &MainWindow, result: Result<()>) {
    ui.set_save_error(
        result
            .err()
            .map(|error| arx_i18n::tr!("Could not save: {error}"; error))
            .unwrap_or_default()
            .into(),
    );
}

fn wire_navigation(ui: &MainWindow, session: Rc<RefCell<Session>>) -> Result<()> {
    hotkeys::wire(ui, session.clone());
    if !ui.get_mobile() {
        const WIDTH: &str = "arxhub.device.navigation-width";
        let store = session.borrow().app.services().get::<Store>()?.clone();
        let layout = ui.global::<DesktopNavigation>();
        match store.device_value(WIDTH) {
            Ok(raw) => {
                if let Some(width) = raw.and_then(|v| v.parse::<u16>().ok()) {
                    layout.set_preferred_width(f32::from(width));
                }
            }
            Err(error) => eprintln!("Не удалось восстановить ширину панели: {error}"),
        }
        let window = ui.as_weak();
        layout.on_save_width(move |width| {
            if let Err(error) = store.set_device_value(WIDTH, &width.to_string())
                && let Some(ui) = window.upgrade()
            {
                ui.set_activity(error.to_string().into());
            }
        });
    }
    session.borrow().sync_sections(ui)?;
    let window = ui.as_weak();
    let navigate = move |id: Option<&str>| {
        let Some(ui) = window.upgrade() else {
            return false;
        };
        match session.borrow_mut().navigate(&ui, id) {
            Ok(handled) => handled,
            Err(error) => {
                ui.set_activity(error.to_string().into());
                false
            }
        }
    };
    let select = navigate.clone();
    ui.on_select_section(move |id| {
        select(Some(&id));
    });
    ui.on_shell_back(move || navigate(None));
    Ok(())
}

fn run(store: Store, mobile: bool, extra_plugins: &'static [fn() -> ServicePlugin]) -> Result<()> {
    let ui = MainWindow::new()?;
    ui.set_custom_window_frame(cfg!(any(target_os = "linux", target_os = "windows")));
    language::initialize(&ui, &store)?;
    let session = Rc::new(RefCell::new(Session::open_with_plugins(
        store,
        extra_plugins,
    )?));
    ui.set_mobile(mobile);
    let shared_views = Rc::new(RefCell::new(shared::views(session.borrow().app.services())));
    wire_navigation(&ui, session.clone())?;
    session.borrow().sync_status(&ui)?;
    settings::wire(&ui, session.borrow().app.services())?;
    ui.global::<LanguageControls>().on_retranslate({
        let state = session.clone();
        let weak = ui.as_weak();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let state = state.borrow();
            let refresh = || -> Result<()> {
                settings::labels(&ui, state.app.services())?;
                state.sync_sections(&ui)?;
                state.refresh_tree(&ui)?;
                state.refresh_documents(&ui)?;
                state.sync_status(&ui)?;
                ui.global::<SettingsControls>().invoke_refresh();
                ui.global::<HotkeyControls>().invoke_refresh();
                ui.global::<LanguageControls>().invoke_refresh_import();
                ui.invoke_shared_refresh();
                Ok(())
            };
            if let Err(e) = refresh() {
                ui.set_activity(e.to_string().into());
            }
        }
    });
    ui.global::<PluginControls>().on_toggle_sheets({
        let state = session.clone();
        let shared_views = shared_views.clone();
        let window = ui.as_weak();
        move || {
            let Some(ui) = window.upgrade() else { return };
            let mut state = state.borrow_mut();
            let result = state.toggle().and_then(|_| {
                *shared_views.borrow_mut() = shared::views(state.app.services());
                settings::wire(&ui, state.app.services())?;
                state.sync_sections(&ui)?;
                state.refresh_tree(&ui)?;
                state.refresh_documents(&ui)?;
                state.sync_status(&ui)
            });
            let error: slint::SharedString = result
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default()
                .into();
            if !error.is_empty() {
                ui.set_activity(error.clone());
            }
            ui.global::<PluginControls>().set_error(error);
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    ui.on_save({
        let state = session.clone();
        let window = ui.as_weak();
        move || {
            let Some(ui) = window.upgrade() else { return };
            let mut state = state.borrow_mut();
            finish_save(&ui, state.save().and(state.sync_status(&ui)));
        }
    });
    #[cfg(target_arch = "wasm32")]
    {
        let window = ui.as_weak();
        let state = session.clone();
        ui.on_save(move || {
            let window = window.clone();
            let state = state.clone();
            let locked_state = state.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = arx_space::browser_lock::with_exclusive_lock(
                    legacy::LOCAL_WORKSPACE_LOCK,
                    move || locked_state.borrow_mut().save(),
                )
                .await
                .map_err(|error| -> Box<dyn std::error::Error> { Box::new(error) })
                .and_then(|result| result);
                if let Some(ui) = window.upgrade() {
                    finish_save(&ui, result.and(state.borrow().sync_status(&ui)));
                }
            });
        });
    }
    let connections = if let Some(shared) = session
        .borrow()
        .app
        .services()
        .contribution::<shared::SharedUi>("shared")
    {
        let current = session.clone();
        Some(shared.wire(&ui, shared_views, move || {
            current
                .borrow()
                .app
                .services()
                .get::<Rc<attachments::Limit>>()?
                .value()
        }))
    } else {
        None
    };
    session.borrow_mut().documents.shared = connections;
    documents::wire(&ui, session.clone())?;
    hotkey_input::wire(&ui);
    ui.run()?;
    drop(ui);
    if let Ok(cell) = Rc::try_unwrap(session) {
        drop(cell.into_inner());
    }
    Ok(())
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn run_desktop() -> Result<()> {
    run_desktop_with_plugins(&[])
}

/// Start a native workspace with additional statically linked Rust plugins.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn run_desktop_with_plugins(extra_plugins: &'static [fn() -> ServicePlugin]) -> Result<()> {
    use std::{env, path::PathBuf};
    let dir = env::var_os("ARX_DEMO_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("XDG_DATA_HOME").map(|s| PathBuf::from(s).join("arxhub-slint-demo"))
        })
        .or_else(|| {
            env::var_os("HOME")
                .or_else(|| env::var_os("USERPROFILE"))
                .map(|s| PathBuf::from(s).join(".arxhub-slint-demo"))
        })
        .ok_or("Задайте ARX_DEMO_DIR для хранения примера")?;
    run(Store { dir }, false, extra_plugins)
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start_web() -> std::result::Result<(), wasm_bindgen::JsValue> {
    console_error_panic_hook::set_once();
    let mobile = web_sys::window()
        .and_then(|w| w.match_media("(max-width: 680px)").ok())
        .flatten()
        .is_some_and(|m| m.matches());
    run(Store {}, mobile, &[]).map_err(|e| wasm_bindgen::JsValue::from_str(&e.to_string()))
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    let dir = app.internal_data_path().expect("Android app data");
    picker::init_android(&app);
    slint::android::init(app).expect("Android UI");
    if let Err(error) = run(Store { dir }, true, &[]) {
        eprintln!("ArxHub: {error}");
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use serde_json::Value;

    use slint::platform::{Platform, PlatformError, WindowAdapter};

    use i_slint_renderer_software::{MinimalSoftwareWindow, RepaintBufferType};

    struct Headless;

    impl Platform for Headless {
        fn create_window_adapter(
            &self,
        ) -> std::result::Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer))
        }
    }

    pub(super) fn headless() -> Result<()> {
        slint::platform::set_platform(Box::new(Headless))?;
        Ok(())
    }

    #[test]
    fn desktop_title_buttons_follow_the_window_state_and_close_request() -> Result<()> {
        use slint::{
            CloseRequestResponse, LogicalPosition, LogicalSize,
            platform::{PointerEventButton, WindowEvent},
        };
        headless()?;
        let ui = MainWindow::new()?;
        ui.set_custom_window_frame(true);
        ui.show()?;
        let window = ui.window();
        window.set_size(LogicalSize::new(1060., 740.));
        let click = |x| {
            let position = LogicalPosition::new(x, 20.);
            let button = PointerEventButton::Left;
            window.dispatch_event(WindowEvent::PointerPressed { position, button });
            window.dispatch_event(WindowEvent::PointerReleased { position, button });
        };
        click(1000.);
        assert!(window.is_maximized());
        click(1000.);
        assert!(!window.is_maximized());
        click(960.);
        assert!(window.is_minimized());
        window.set_minimized(false);
        let requested = Rc::new(std::cell::Cell::new(false));
        window.on_close_requested({
            let requested = requested.clone();
            move || {
                requested.set(true);
                CloseRequestResponse::KeepWindowShown
            }
        });
        click(1040.);
        assert!(requested.get());
        assert!(window.is_visible());
        Ok(())
    }

    #[test]
    fn both_frames_open_a_contributed_section_and_recover_after_removal() -> Result<()> {
        use slint::{
            LogicalPosition, LogicalSize,
            platform::{Key, PointerEventButton, WindowEvent, WindowEventDispatchResult},
        };
        headless()?;
        let temp = tempfile::tempdir()?;
        for mobile in [false, true] {
            let store = Store {
                dir: temp.path().into(),
            };
            let mut session = Session::open(store.clone())?;
            let mut plugins = workspace_plugins(store, true);
            plugins.push(
                ServicePlugin::new("extra-views", |ctx| {
                    for (id, order) in [("third", 101), ("fourth", 102), ("fifth", 103)] {
                        ctx.contribute(id, shell::Section::new(order, id, SectionView::Documents))?;
                    }
                    Ok(())
                })
                .contributes::<shell::Section>(),
            );
            session.app = Runtime::launch(plugins, &["shell"])?;
            let session = Rc::new(RefCell::new(session));
            let ui = MainWindow::new()?;
            ui.set_mobile(mobile);
            wire_navigation(&ui, session.clone())?;
            ui.show()?;
            let size = if mobile {
                LogicalSize::new(390., 844.)
            } else {
                LogicalSize::new(1060., 740.)
            };
            ui.window().set_size(size);
            ui.window()
                .dispatch_event(WindowEvent::WindowActiveChanged(true));
            let click = |x, y| {
                let position = LogicalPosition::new(x, y);
                let button = PointerEventButton::Left;
                ui.window()
                    .dispatch_event(WindowEvent::PointerPressed { position, button });
                ui.window()
                    .dispatch_event(WindowEvent::PointerReleased { position, button });
            };
            let back = || -> Result<bool> {
                let key = if mobile { Key::Back } else { Key::Escape };
                let result = ui
                    .window()
                    .dispatch_event_with_result(WindowEvent::KeyPressed { text: key.into() })?;
                ui.window()
                    .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
                Ok(matches!(result, WindowEventDispatchResult::Accepted))
            };
            assert_eq!(ui.get_shell_sections().row_count(), 5);
            assert_eq!(ui.get_shell_primary().row_count(), 1);
            if mobile {
                click(350., 810.); // «Ещё» in the bottom bar
                assert!(back()?);
                assert_eq!(ui.get_active_section(), "documents");
                click(350., 810.);
                click(100., 748.); // first overflow entry
            } else {
                click(20., 212.); // fifth entry in the desktop rail
            }
            assert_eq!(ui.get_active_section(), "fifth", "mobile={mobile}");
            assert_eq!(ui.get_shell_primary().row_data(1).unwrap().id, "fifth");
            assert!(back()?);
            assert_eq!(ui.get_active_section(), "documents");
            assert!(!ui.invoke_back());
            if mobile {
                assert!(!back()?, "Android owns Back at the root");
            }
            ui.invoke_select_section("fifth".into());
            session.borrow_mut().toggle()?;
            session.borrow().sync_sections(&ui)?;
            assert_eq!(ui.get_active_section(), "documents");
            assert_eq!(ui.get_shell_sections().row_count(), 2);
            assert_eq!(ui.get_shell_primary().row_count(), 1);
        }
        Ok(())
    }

    fn block(session: &Session, index: usize) -> Result<BlockRow> {
        session
            .blocks()?
            .row_data(index)
            .ok_or_else(|| "Отсутствует блок примера".into())
    }

    fn set(session: &mut Session, index: usize, key: &str, value: &str) -> Result<()> {
        session.edit(&block(session, index)?.id, key, value)
    }

    fn cell(session: &Session, block_index: usize, key: &str) -> Result<String> {
        let block = block(session, block_index)?;
        for row in block.rows.iter() {
            if let Some(cell) = row.fields.iter().find(|field| field.key == key) {
                return Ok(cell.value.to_string());
            }
        }
        Err("Отсутствует ячейка примера".into())
    }

    #[test]
    fn plugin_choice_survives_restart_without_saving_document_drafts() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = Store {
            dir: tmp.path().into(),
        };
        let mut session = Session::open(store.clone())?;
        let initial_note = session.saved.note.clone();
        set(&mut session, 0, "text", "Черновик")?;
        session.toggle()?;
        assert_eq!(store.read()?, None);
        let reopened = Session::open(store.clone())?;
        assert!(!reopened.workspace.sheets_enabled);
        assert_eq!(reopened.saved.note, initial_note);
        assert_eq!(cell(&session, 0, "text")?, "Черновик");
        Ok(())
    }

    #[test]
    fn reopens_with_sheets_disabled_and_restores_the_original_table() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = Store {
            dir: tmp.path().into(),
        };
        let mut session = Session::open(store.clone())?;
        let original: Value = serde_json::from_str(&session.saved.note)?;
        assert_eq!(block(&session, 1)?.label, "План · A1:B4");
        assert_eq!(cell(&session, 1, "B2")?, "3");
        set(&mut session, 1, "B2", "7")?;
        assert!(
            session
                .workspace
                .replica
                .can_undo_local_for(&session.workspace.note_id)
        );
        assert_eq!(cell(&session, 1, "B2")?, "7");
        session.undo()?;
        assert_eq!(cell(&session, 1, "B2")?, "3");
        set(&mut session, 1, "B2", "7")?;
        session.toggle()?;
        set(&mut session, 0, "text", "Проверено")?;
        session.save()?;
        drop(session);

        let mut reopened = Session::open(store)?;
        assert!(!reopened.workspace.sheets_enabled);
        assert!(set(&mut reopened, 1, "B2", "8").is_err());
        let note: Value = serde_json::from_str(&reopened.saved.note)?;
        assert_eq!(note["doc"]["content"][1], original["doc"]["content"][1]);
        assert_eq!(note["doc"]["content"][0]["content"][0]["text"], "Проверено");
        reopened.toggle()?;
        assert_eq!(cell(&reopened, 1, "B2")?, "7");
        Ok(())
    }

    #[test]
    fn migrated_workspace_is_authoritative_without_rewriting_the_legacy_copy() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = Store {
            dir: tmp.path().into(),
        };
        let mut legacy_session = Session::open(store.clone())?;
        legacy_session.save()?;
        let before = store.read()?;
        legacy::migrate_dir(&store.dir).map_err(|error| error.to_string())?;
        set(&mut legacy_session, 0, "text", "Устаревшая вкладка")?;
        assert!(legacy_session.save().is_err());

        let mut migrated = Session::open(store.clone())?;
        assert!(matches!(migrated.authority, Authority::Migrated));
        let stable = block(&migrated, 0)?.id;
        set(&mut migrated, 0, "text", "Рабочая реплика")?;
        migrated.save()?;
        assert_eq!(store.read()?, before);
        let reopened = Session::open(store)?;
        assert_eq!(block(&reopened, 0)?.id, stable);
        assert_eq!(cell(&reopened, 0, "text")?, "Рабочая реплика");
        Ok(())
    }

    #[test]
    fn local_named_sheet_and_blank_row_stay_editable_with_note_undo() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = Store {
            dir: tmp.path().into(),
        };
        let mut saved = Session::open(store.clone())?.saved;
        let mut workbook: Value = serde_json::from_str(&saved.workbook)?;
        workbook["sheets"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "id": "second", "name": "Другой",
                "sheet": {"version":1,"rows":1000,"columns":26,"cells":{"B2":"до"}}
            }));
        let mut note: Value = serde_json::from_str(&saved.note)?;
        let mut sparse = note["doc"]["content"][1].clone();
        sparse["attrs"]["range"] = "B5".into();
        note["doc"]["content"]
            .as_array_mut()
            .unwrap()
            .insert(2, sparse);
        note["doc"]["content"][1]["attrs"]["sheet"] = "Другой".into();
        note["doc"]["content"][1]["attrs"]["range"] = "B2:B5".into();
        saved.note = note.to_string();
        saved.workbook = workbook.to_string();
        store.write(None, &serde_json::to_string(&saved)?)?;
        let mut session = Session::open(store.clone())?;
        assert_eq!(block(&session, 1)?.label, "Другой · B2:B5");
        assert_eq!(cell(&session, 1, "B2")?, "до");
        assert_eq!(cell(&session, 1, "B5")?, "");
        set(&mut session, 1, "B5", "новое")?;
        assert_eq!(cell(&session, 1, "B5")?, "новое");
        session.undo()?;
        assert_eq!(cell(&session, 1, "B5")?, "");
        assert_eq!(cell(&session, 2, "B5")?, "");
        set(&mut session, 2, "B5", "новая")?;
        set(&mut session, 2, "B5", "новая строка")?;
        assert_eq!(cell(&session, 2, "B5")?, "новая строка");
        session.undo()?;
        assert_eq!(cell(&session, 2, "B5")?, "новая");
        session.undo()?;
        assert_eq!(cell(&session, 2, "B5")?, "");
        set(&mut session, 1, "B2", "после")?;
        session.save()?;
        let reopened = Session::open(store)?;
        assert_eq!(cell(&reopened, 1, "B2")?, "после");
        let file: Value = serde_json::from_str(&reopened.saved.workbook)?;
        assert_eq!(file["sheets"][0], workbook["sheets"][0]);
        assert_eq!(file["sheets"][1]["sheet"]["rows"], 1000);
        Ok(())
    }

    #[test]
    fn a_damaged_save_is_reported_without_replacing_the_file() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = Store {
            dir: tmp.path().into(),
        };
        store.write(None, "broken")?;
        assert!(Session::open(store.clone()).is_err());
        assert_eq!(store.read()?.as_deref(), Some("broken"));
        Ok(())
    }
}
