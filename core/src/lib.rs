use std::any::{Any, TypeId, type_name};
use std::collections::{BTreeMap, HashMap, HashSet, hash_map::Entry};
use std::error::Error;
use std::fmt;

pub type PluginError = Box<dyn Error + Send + Sync>;
pub type PluginResult = Result<(), PluginError>;

#[derive(Clone, Copy, Debug)]
pub struct PluginManifest {
    pub name: &'static str,
    pub essential: bool,
}

pub struct PluginRegistration {
    pub manifest: PluginManifest,
    factory: Box<dyn FnOnce() -> Result<Box<dyn Plugin>, PluginError>>,
}

impl PluginRegistration {
    pub fn new(
        manifest: PluginManifest,
        factory: impl FnOnce() -> Result<Box<dyn Plugin>, PluginError> + 'static,
    ) -> Self {
        Self {
            manifest,
            factory: Box::new(factory),
        }
    }
}

#[derive(Default)]
pub struct BootOptions<'a> {
    pub disabled: &'a [&'a str],
    pub maintenance: bool,
}

#[derive(Default)]
pub struct Extensions {
    values: HashMap<TypeId, Box<dyn Any>>,
    contributions: HashMap<TypeId, BTreeMap<&'static str, Box<dyn Any>>>,
}

#[derive(Debug)]
pub struct ExtensionError {
    name: &'static str,
    problem: &'static str,
}

impl fmt::Display for ExtensionError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "extension {} {}", self.name, self.problem)
    }
}

impl Error for ExtensionError {}

impl Extensions {
    pub fn contributions<T: 'static>(&self) -> impl Iterator<Item = (&'static str, &T)> {
        self.contributions
            .get(&TypeId::of::<T>())
            .into_iter()
            .flat_map(|entries| entries.iter())
            .filter_map(|(&id, value)| value.downcast_ref().map(|value| (id, value)))
    }

    pub fn contribution<T: 'static>(&self, id: &str) -> Option<&T> {
        self.contributions
            .get(&TypeId::of::<T>())?
            .get(id)?
            .downcast_ref()
    }

    pub fn register<T: 'static>(&mut self, value: T) -> PluginResult {
        match self.values.entry(TypeId::of::<T>()) {
            Entry::Vacant(entry) => {
                entry.insert(Box::new(value));
                Ok(())
            }
            Entry::Occupied(_) => Err(Box::new(ExtensionError {
                name: type_name::<T>(),
                problem: "is already registered",
            })),
        }
    }

    pub fn get<T: 'static>(&self) -> Result<&T, ExtensionError> {
        self.values
            .get(&TypeId::of::<T>())
            .and_then(|value| value.downcast_ref())
            .ok_or_else(Self::missing::<T>)
    }

    pub fn get_mut<T: 'static>(&mut self) -> Result<&mut T, ExtensionError> {
        self.values
            .get_mut(&TypeId::of::<T>())
            .and_then(|value| value.downcast_mut())
            .ok_or_else(Self::missing::<T>)
    }

    fn missing<T>() -> ExtensionError {
        ExtensionError {
            name: type_name::<T>(),
            problem: "is missing",
        }
    }
}

pub trait Plugin {
    fn setup(&mut self) -> PluginResult {
        Ok(())
    }

    fn create(&mut self, _extensions: &mut Extensions) -> PluginResult {
        Ok(())
    }

    fn configure(&mut self, _extensions: &mut Extensions) -> PluginResult {
        Ok(())
    }

    fn start(&mut self, _extensions: &Extensions) -> PluginResult {
        Ok(())
    }

    fn stop(&mut self, _extensions: &Extensions) -> PluginResult {
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Instantiate,
    Setup,
    Create,
    Configure,
    Start,
    Stop,
}

#[derive(Debug)]
pub struct BootError {
    pub plugin: &'static str,
    pub phase: Phase,
    pub cause: PluginError,
    pub stop_failures: Vec<BootError>,
}

impl BootError {
    fn new(plugin: &'static str, phase: Phase, cause: PluginError) -> Self {
        Self {
            plugin,
            phase,
            cause,
            stop_failures: Vec::new(),
        }
    }
}

impl fmt::Display for BootError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "plugin {} failed during {:?}: {}",
            self.plugin, self.phase, self.cause
        )?;
        for error in &self.stop_failures {
            write!(out, "; {error}")?;
        }
        Ok(())
    }
}

impl Error for BootError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.cause.as_ref())
    }
}

pub struct App {
    plugins: Vec<(PluginManifest, Box<dyn Plugin>)>,
    extensions: Extensions,
}

impl App {
    pub fn boot(
        registrations: impl IntoIterator<Item = PluginRegistration>,
        options: BootOptions<'_>,
    ) -> Result<Self, BootError> {
        let registrations: Vec<_> = registrations.into_iter().collect();
        let mut names = HashSet::new();
        for registration in &registrations {
            let name = registration.manifest.name;
            if !names.insert(name) {
                return Err(BootError::new(
                    name,
                    Phase::Instantiate,
                    "duplicate manifest name".into(),
                ));
            }
        }

        let mut app = Self {
            plugins: Vec::new(),
            extensions: Extensions::default(),
        };
        for PluginRegistration { manifest, factory } in registrations {
            if !manifest.essential
                && (options.maintenance || options.disabled.contains(&manifest.name))
            {
                continue;
            }
            let plugin = factory()
                .map_err(|error| BootError::new(manifest.name, Phase::Instantiate, error))?;
            app.plugins.push((manifest, plugin));
        }

        app.run_phase(Phase::Setup, |plugin, _| plugin.setup())?;
        app.run_phase(Phase::Create, |plugin, extensions| {
            plugin.create(extensions)
        })?;
        app.run_phase(Phase::Configure, |plugin, extensions| {
            plugin.configure(extensions)
        })?;
        for (index, (manifest, plugin)) in app.plugins.iter_mut().enumerate() {
            if let Err(cause) = plugin.start(&app.extensions) {
                let mut error = BootError::new(manifest.name, Phase::Start, cause);
                // A failed start may already have acquired resources.
                error.stop_failures = app.stop_through(index + 1);
                return Err(error);
            }
        }
        Ok(app)
    }

    fn run_phase(
        &mut self,
        phase: Phase,
        run: impl Fn(&mut dyn Plugin, &mut Extensions) -> PluginResult,
    ) -> Result<(), BootError> {
        for (manifest, plugin) in &mut self.plugins {
            run(plugin.as_mut(), &mut self.extensions)
                .map_err(|error| BootError::new(manifest.name, phase, error))?;
        }
        Ok(())
    }

    pub fn extensions(&self) -> &Extensions {
        &self.extensions
    }

    pub fn extensions_mut(&mut self) -> &mut Extensions {
        &mut self.extensions
    }

    pub fn stop(mut self) -> Result<(), BootError> {
        let mut failures = self.stop_through(self.plugins.len()).into_iter();
        match failures.next() {
            Some(mut first) => {
                first.stop_failures = failures.collect();
                Err(first)
            }
            None => Ok(()),
        }
    }

    fn stop_through(&mut self, count: usize) -> Vec<BootError> {
        self.plugins[..count]
            .iter_mut()
            .rev()
            .filter_map(|(manifest, plugin)| {
                plugin
                    .stop(&self.extensions)
                    .err()
                    .map(|error| BootError::new(manifest.name, Phase::Stop, error))
            })
            .collect()
    }
}

pub mod object;
pub mod runtime;
