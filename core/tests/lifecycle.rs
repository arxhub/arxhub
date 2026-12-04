use arx_core::{
    App, BootOptions, Extensions, Phase, Plugin, PluginManifest, PluginRegistration, PluginResult,
};
use std::{cell::RefCell, rc::Rc};

struct Recorder {
    name: &'static str,
    log: Rc<RefCell<Vec<(&'static str, Phase)>>>,
    fail_start: bool,
}

#[derive(Default)]
struct Shared(Vec<&'static str>);

impl Recorder {
    fn record(&self, phase: Phase) {
        self.log.borrow_mut().push((self.name, phase));
    }

    fn registration(self, essential: bool) -> PluginRegistration {
        PluginRegistration::new(
            PluginManifest {
                name: self.name,
                essential,
            },
            || {
                self.record(Phase::Instantiate);
                Ok(Box::new(self))
            },
        )
    }
}

impl Plugin for Recorder {
    fn setup(&mut self) -> PluginResult {
        self.record(Phase::Setup);
        Ok(())
    }

    fn create(&mut self, extensions: &mut Extensions) -> PluginResult {
        self.record(Phase::Create);
        if self.name == "provider" {
            extensions.register(Shared::default())?;
        }
        Ok(())
    }

    fn configure(&mut self, extensions: &mut Extensions) -> PluginResult {
        self.record(Phase::Configure);
        extensions.get_mut::<Shared>()?.0.push(self.name);
        Ok(())
    }

    fn start(&mut self, extensions: &Extensions) -> PluginResult {
        self.record(Phase::Start);
        assert!(extensions.get::<Shared>()?.0.contains(&self.name));
        if self.fail_start {
            return Err("start failed".into());
        }
        Ok(())
    }

    fn stop(&mut self, _extensions: &Extensions) -> PluginResult {
        self.record(Phase::Stop);
        if self.fail_start {
            return Err("cleanup failed".into());
        }
        Ok(())
    }
}

#[test]
fn all_plugins_create_before_configure_and_stop_in_reverse_order() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let registrations = ["consumer", "provider", "disabled"].map(|name| {
        Recorder {
            name,
            log: Rc::clone(&log),
            fail_start: false,
        }
        .registration(name == "provider")
    });

    let app = App::boot(
        registrations,
        BootOptions {
            disabled: &["provider", "disabled"],
            ..BootOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        app.extensions().get::<Shared>().unwrap().0,
        ["consumer", "provider"]
    );
    app.stop().unwrap();

    assert_eq!(
        *log.borrow(),
        [
            ("consumer", Phase::Instantiate),
            ("provider", Phase::Instantiate),
            ("consumer", Phase::Setup),
            ("provider", Phase::Setup),
            ("consumer", Phase::Create),
            ("provider", Phase::Create),
            ("consumer", Phase::Configure),
            ("provider", Phase::Configure),
            ("consumer", Phase::Start),
            ("provider", Phase::Start),
            ("provider", Phase::Stop),
            ("consumer", Phase::Stop),
        ]
    );
}

#[test]
fn maintenance_boots_only_essential_plugins() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let registrations = ["consumer", "provider"].map(|name| {
        Recorder {
            name,
            log: Rc::clone(&log),
            fail_start: false,
        }
        .registration(name == "provider")
    });
    let app = App::boot(
        registrations,
        BootOptions {
            maintenance: true,
            disabled: &["provider"],
        },
    )
    .unwrap();

    assert_eq!(app.extensions().get::<Shared>().unwrap().0, ["provider"]);
    app.stop().unwrap();
    assert!(log.borrow().iter().all(|(name, _)| *name == "provider"));
}

#[test]
fn failed_start_reports_the_plugin_and_stops_every_attempted_start() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let registrations = ["provider", "broken", "later"].map(|name| {
        Recorder {
            name,
            log: Rc::clone(&log),
            fail_start: name == "broken",
        }
        .registration(true)
    });

    let error = App::boot(registrations, BootOptions::default())
        .err()
        .unwrap();
    assert_eq!((error.plugin, error.phase), ("broken", Phase::Start));
    assert_eq!(error.stop_failures.len(), 1);
    assert_eq!(error.stop_failures[0].phase, Phase::Stop);
    assert_eq!(
        log.borrow()[12..],
        [
            ("provider", Phase::Start),
            ("broken", Phase::Start),
            ("broken", Phase::Stop),
            ("provider", Phase::Stop),
        ]
    );
}
