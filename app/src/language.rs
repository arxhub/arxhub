use crate::{LanguageControls, MainWindow, Result, settings, storage::Store};
use arx_core::runtime::ServicePlugin;
use arx_i18n::{Language, LanguageChanged};
use slint::ComponentHandle;

const KEY: &str = "arxhub.language";

pub fn plugin() -> ServicePlugin {
    ServicePlugin::new("localization", |ctx| {
        let store = ctx.get::<Store>()?.clone();
        let listeners: Vec<_> = ctx
            .contributions::<LanguageChanged>()?
            .map(|(_, f)| f.clone())
            .collect();
        ctx.contribute(
            settings::LANGUAGE,
            settings::Section::new(110, arx_i18n::msgid!("Language"), move |ui| {
                let weak = ui.as_weak();
                let store = store.clone();
                let listeners = listeners.clone();
                ui.global::<LanguageControls>().on_choose(move |choice| {
                    let Some(ui) = weak.upgrade() else { return };
                    let controls = ui.global::<LanguageControls>();
                    if !matches!(choice.as_str(), "en" | "ru" | "system") {
                        return;
                    }
                    let old = arx_i18n::current();
                    let result = store
                        .set_device_value(KEY, &choice)
                        .map_err(Into::into)
                        .and_then(|()| apply(&ui, &choice));
                    match result {
                        Ok(()) => {
                            controls.set_error("".into());
                            if old != arx_i18n::current() {
                                controls.invoke_retranslate();
                                for f in &listeners {
                                    (f.0)(arx_i18n::current());
                                }
                            }
                        }
                        Err(_) => {
                            controls.set_error(arx_i18n::tr!("Could not save the language").into())
                        }
                    }
                });
            }),
        )
    })
    .collects::<LanguageChanged>()
    .requires::<Store>()
    .contributes::<settings::Section>()
}

pub fn initialize(ui: &MainWindow, store: &Store) -> Result<()> {
    let choice = store.device_value(KEY).ok().flatten();
    apply(ui, choice.as_deref().unwrap_or("system"))
}

fn apply(ui: &MainWindow, preference: &str) -> Result<()> {
    let preference = match preference {
        "en" | "ru" => preference,
        _ => "system",
    };
    #[cfg(target_os = "android")]
    let system =
        crate::picker::system_locales().unwrap_or_else(|_| sys_locale::get_locales().collect());
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let system: Vec<_> = sys_locale::get_locales().collect();
    #[cfg(target_arch = "wasm32")]
    let system: Vec<_> = web_sys::window()
        .map(|w| {
            w.navigator()
                .languages()
                .iter()
                .filter_map(|s| s.as_string())
                .collect()
        })
        .unwrap_or_default();
    let language = Language::resolve(preference, system.iter().map(String::as_str));
    slint::select_bundled_translation(language.id())?;
    arx_i18n::select(language);
    ui.global::<LanguageControls>()
        .set_preference(preference.into());
    #[cfg(target_arch = "wasm32")]
    if let Some(root) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        let _ = root.set_attribute("lang", language.id());
        if let Ok(Some(canvas)) = root.query_selector("#canvas") {
            let _ = canvas.set_attribute("aria-label", arx_i18n::tr!("ArxHub workspace"));
        }
    }
    Ok(())
}
