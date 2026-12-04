use crate::{AppearanceControls, MainWindow, Theme, ThemeChoice, settings, storage::Store};
use arx_core::runtime::ServicePlugin;
#[cfg(not(target_arch = "wasm32"))]
use arx_foundation::{Config, Location, PluginConfig};
use slint::ComponentHandle;
use std::io;

#[derive(Clone)]
struct Preferences {
    store: Store,
    #[cfg(not(target_arch = "wasm32"))]
    config: PluginConfig,
}

pub fn plugin() -> ServicePlugin {
    let appearance = ServicePlugin::new("appearance", |ctx| {
        let preferences = Preferences {
            store: ctx.get::<Store>()?.clone(),
            #[cfg(not(target_arch = "wasm32"))]
            config: ctx.get::<Config>()?.for_plugin(ctx)?,
        };
        ctx.contribute(
            settings::APPEARANCE,
            settings::Section::new(10, arx_i18n::msgid!("Appearance"), move |ui| {
                wire(ui, &preferences)
            }),
        )
    })
    .requires::<Store>()
    .contributes::<settings::Section>();
    #[cfg(not(target_arch = "wasm32"))]
    let appearance = appearance.requires::<Config>();
    appearance
}

fn wire(ui: &MainWindow, preferences: &Preferences) {
    let controls = ui.global::<AppearanceControls>();
    match preferences.read_theme() {
        Ok(choice) => {
            ui.global::<Theme>().invoke_apply(choice);
            controls.set_error("".into());
        }
        Err(error) => {
            ui.global::<Theme>().invoke_apply(ThemeChoice::System);
            controls.set_error(error.to_string().into());
        }
    }

    let preferences = preferences.clone();
    let window = ui.as_weak();
    ui.global::<AppearanceControls>()
        .on_select_theme(move |choice| {
            let Some(ui) = window.upgrade() else { return };
            let controls = ui.global::<AppearanceControls>();
            match preferences.write_theme(choice) {
                Ok(()) => {
                    ui.global::<Theme>().invoke_apply(choice);
                    controls.set_error("".into());
                }
                Err(error) => controls.set_error(error.to_string().into()),
            }
        });
}

impl ThemeChoice {
    fn id(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Slate => "slate",
        }
    }

    fn from_id(id: &str) -> Self {
        match id {
            "light" => Self::Light,
            "dark" => Self::Dark,
            "slate" => Self::Slate,
            _ => Self::System,
        }
    }
}

impl Preferences {
    #[cfg(not(target_arch = "wasm32"))]
    fn read_theme(&self) -> io::Result<ThemeChoice> {
        if let Some(theme) = self.config.read(Location::Device)?.get("theme") {
            return Ok(ThemeChoice::from_id(theme.as_str().unwrap_or_default()));
        }
        match std::fs::read_to_string(self.store.dir.join("theme")) {
            Ok(id) => Ok(ThemeChoice::from_id(&id)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(ThemeChoice::System),
            Err(error) => Err(error),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn write_theme(&self, theme: ThemeChoice) -> io::Result<()> {
        self.config
            .set(Location::Device, "theme", theme.id().into())
    }

    #[cfg(target_arch = "wasm32")]
    fn read_theme(&self) -> io::Result<ThemeChoice> {
        self.store
            .browser()?
            .get_item("arxhub.slint-demo.theme")
            .map(|id| ThemeChoice::from_id(id.as_deref().unwrap_or_default()))
            .map_err(|_| io::Error::other(arx_i18n::tr!("Could not read the theme")))
    }

    #[cfg(target_arch = "wasm32")]
    fn write_theme(&self, theme: ThemeChoice) -> io::Result<()> {
        self.store
            .browser()?
            .set_item("arxhub.slint-demo.theme", theme.id())
            .map_err(|_| io::Error::other(arx_i18n::tr!("Could not save the theme")))
    }
}
