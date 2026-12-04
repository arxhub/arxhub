//! Dependency-ordered, typed service plugins. A plugin publishes its services atomically.
use crate::{Extensions, PluginError, PluginResult};
use std::any::{TypeId, type_name};
use std::collections::{HashMap, HashSet};
use std::fmt;

#[cfg(not(target_arch = "wasm32"))]
pub mod jobs;

#[derive(Clone, Copy)]
struct Service {
    id: TypeId,
    name: &'static str,
}

impl Service {
    fn of<T: 'static>() -> Self {
        Self {
            id: TypeId::of::<T>(),
            name: type_name::<T>(),
        }
    }
}

type Start = Box<dyn FnOnce(&mut Context<'_>) -> PluginResult>;

pub struct ServicePlugin {
    id: &'static str,
    provides: Vec<Service>,
    requires: Vec<Service>,
    contributes: Vec<Service>,
    collects: Vec<Service>,
    start: Start,
}

impl ServicePlugin {
    pub fn new(
        id: &'static str,
        start: impl FnOnce(&mut Context<'_>) -> PluginResult + 'static,
    ) -> Self {
        Self {
            id,
            provides: vec![],
            requires: vec![],
            contributes: vec![],
            collects: vec![],
            start: Box::new(start),
        }
    }
    pub fn provides<T: 'static>(mut self) -> Self {
        self.provides.push(Service::of::<T>());
        self
    }
    pub fn requires<T: 'static>(mut self) -> Self {
        self.requires.push(Service::of::<T>());
        self
    }
    pub fn contributes<T: 'static>(mut self) -> Self {
        self.contributes.push(Service::of::<T>());
        self
    }
    pub fn collects<T: 'static>(mut self) -> Self {
        self.collects.push(Service::of::<T>());
        self
    }
}

pub struct Context<'a> {
    id: &'static str,
    dependencies: &'a Extensions,
    requires: &'a [Service],
    provides: &'a [Service],
    contributes: &'a [Service],
    collects: &'a [Service],
    pending: Extensions,
    #[cfg(not(target_arch = "wasm32"))]
    jobs: jobs::Jobs,
}

impl Context<'_> {
    pub fn id(&self) -> &'static str {
        self.id
    }

    pub fn get<T: 'static>(&self) -> Result<&T, PluginError> {
        if !self.requires.iter().any(|key| key.id == TypeId::of::<T>()) {
            return Err(format!(
                "{} did not declare dependency {}",
                self.id,
                type_name::<T>()
            )
            .into());
        }
        Ok(self.dependencies.get::<T>()?)
    }
    pub fn contribute<T: 'static>(&mut self, id: &'static str, value: T) -> PluginResult {
        if id.is_empty() {
            return Err("empty contribution ID".into());
        }
        if !self
            .contributes
            .iter()
            .any(|key| key.id == TypeId::of::<T>())
        {
            return Err(format!(
                "{} did not declare contribution {}",
                self.id,
                type_name::<T>()
            )
            .into());
        }
        if self.dependencies.contribution::<T>(id).is_some()
            || self.pending.contribution::<T>(id).is_some()
        {
            return Err(format!("duplicate {} contribution: {id}", type_name::<T>()).into());
        }
        self.pending
            .contributions
            .entry(TypeId::of::<T>())
            .or_default()
            .insert(id, Box::new(value));
        Ok(())
    }
    pub fn contributions<T: 'static>(
        &self,
    ) -> Result<impl Iterator<Item = (&'static str, &T)>, PluginError> {
        if !self.collects.iter().any(|key| key.id == TypeId::of::<T>()) {
            return Err(format!(
                "{} did not declare collection {}",
                self.id,
                type_name::<T>()
            )
            .into());
        }
        Ok(self.dependencies.contributions::<T>())
    }

    pub fn publish<T: 'static>(&mut self, value: T) -> PluginResult {
        if !self.provides.iter().any(|key| key.id == TypeId::of::<T>()) {
            return Err(format!("{} did not declare output {}", self.id, type_name::<T>()).into());
        }
        self.pending.register(value)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn background(
        &mut self,
        operation: &'static str,
        task: impl FnOnce(jobs::Worker) -> PluginResult + Send + 'static,
    ) -> Result<jobs::Readiness, PluginError> {
        self.jobs.spawn(operation, task)
    }
}

#[derive(Debug)]
pub struct Failure {
    pub plugin: &'static str,
    pub operation: &'static str,
    pub cause: PluginError,
}

impl Failure {
    fn new(plugin: &'static str, operation: &'static str, cause: impl Into<PluginError>) -> Self {
        Self {
            plugin,
            operation,
            cause: cause.into(),
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}: {}: {}", self.plugin, self.operation, self.cause)
    }
}
impl std::error::Error for Failure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.cause)
    }
}

struct Running {
    #[cfg(not(target_arch = "wasm32"))]
    id: &'static str,
    services: Vec<Service>,
    contributions: Vec<(TypeId, &'static str)>,
    #[cfg(not(target_arch = "wasm32"))]
    jobs: jobs::Jobs,
}

/// Only successfully started plugins publish into this instance.
#[derive(Default)]
pub struct Runtime {
    services: Extensions,
    running: Vec<Running>,
    failures: Vec<Failure>,
}

impl Runtime {
    pub fn launch(plugins: Vec<ServicePlugin>, required: &[&'static str]) -> Result<Self, Failure> {
        let mut providers = HashMap::new();
        let mut contributors = HashMap::<TypeId, Vec<&'static str>>::new();
        let mut names = HashSet::new();
        for plugin in &plugins {
            if plugin.id.is_empty() || !names.insert(plugin.id) {
                return Err(Failure::new(
                    plugin.id,
                    "resolve",
                    "empty or duplicate plugin ID",
                ));
            }
            for key in &plugin.provides {
                if let Some(other) = providers.insert(key.id, plugin.id) {
                    return Err(Failure::new(
                        plugin.id,
                        "resolve",
                        format!("{} already provided by {}", key.name, other),
                    ));
                }
            }
            for key in &plugin.contributes {
                contributors.entry(key.id).or_default().push(plugin.id);
            }
        }
        for &id in required {
            if !names.contains(id) {
                return Err(Failure::new(
                    id,
                    "resolve",
                    "required plugin missing from composition",
                ));
            }
        }
        // Validate the entire graph before calling a factory. Visiting ancestors form the diagnostic path.
        fn visit(
            id: &'static str,
            plugins: &HashMap<&'static str, &ServicePlugin>,
            providers: &HashMap<TypeId, &'static str>,
            contributors: &HashMap<TypeId, Vec<&'static str>>,
            path: &mut Vec<&'static str>,
            done: &mut HashSet<&'static str>,
            order: &mut Vec<&'static str>,
        ) -> Result<(), Failure> {
            if done.contains(id) {
                return Ok(());
            }
            path.push(id);
            if path[..path.len() - 1].contains(&id) {
                return Err(Failure::new(
                    id,
                    "resolve",
                    format!("cycle: {}", path.join(" -> ")),
                ));
            }
            for key in &plugins[id].requires {
                let owner = providers.get(&key.id).ok_or_else(|| {
                    Failure::new(
                        id,
                        "resolve",
                        format!("{} -> {}: missing provider", path.join(" -> "), key.name),
                    )
                })?;
                visit(owner, plugins, providers, contributors, path, done, order)?;
            }
            for key in &plugins[id].collects {
                for owner in contributors.get(&key.id).into_iter().flatten() {
                    visit(owner, plugins, providers, contributors, path, done, order)?;
                }
            }
            path.pop();
            done.insert(id);
            order.push(id);
            Ok(())
        }
        let by_name: HashMap<_, _> = plugins.iter().map(|p| (p.id, p)).collect();
        let mut order = Vec::new();
        let mut done = HashSet::new();
        for plugin in &plugins {
            visit(
                plugin.id,
                &by_name,
                &providers,
                &contributors,
                &mut Vec::new(),
                &mut done,
                &mut order,
            )?;
        }
        // A service dependency of an essential plugin is essential. A collection can be empty.
        let mut essential: HashSet<_> = required.iter().copied().collect();
        for id in order.iter().rev() {
            if essential.contains(id) {
                essential.extend(by_name[id].requires.iter().map(|key| providers[&key.id]));
            }
        }
        let mut plugins: HashMap<_, _> = plugins.into_iter().map(|p| (p.id, p)).collect();
        let mut runtime = Self::default();
        for id in order {
            let plugin = plugins.remove(id).expect("sorted registration");
            let mut context = Context {
                id,
                dependencies: &runtime.services,
                pending: Extensions::default(),
                provides: &plugin.provides,
                requires: &plugin.requires,
                contributes: &plugin.contributes,
                collects: &plugin.collects,
                #[cfg(not(target_arch = "wasm32"))]
                jobs: Default::default(),
            };
            let result = if let Some(key) = plugin
                .requires
                .iter()
                .find(|k| !runtime.services.values.contains_key(&k.id))
            {
                Err(format!("{} unavailable from {}", key.name, providers[&key.id]).into())
            } else {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    (plugin.start)(&mut context)
                }))
                .unwrap_or_else(|_| Err("plugin panicked during startup".into()))
                .and_then(|_| {
                    if let Some(key) = plugin
                        .provides
                        .iter()
                        .find(|k| !context.pending.values.contains_key(&k.id))
                    {
                        Err(format!("missing declared output {}", key.name).into())
                    } else {
                        Ok(())
                    }
                })
            };
            if let Err(cause) = result {
                let failure = Failure::new(id, "start", cause);
                if essential.contains(id) {
                    return Err(failure);
                }
                runtime.failures.push(failure);
                continue;
            }
            let Context {
                pending,
                #[cfg(not(target_arch = "wasm32"))]
                jobs,
                ..
            } = context;
            runtime.services.values.extend(pending.values);
            let mut contributions = Vec::new();
            for (kind, items) in pending.contributions {
                let registry = runtime.services.contributions.entry(kind).or_default();
                for (key, value) in items {
                    registry.insert(key, value);
                    contributions.push((kind, key));
                }
            }
            runtime.running.push(Running {
                contributions,
                #[cfg(not(target_arch = "wasm32"))]
                id,
                services: plugin.provides,
                #[cfg(not(target_arch = "wasm32"))]
                jobs,
            });
        }
        Ok(runtime)
    }

    pub fn services(&self) -> &Extensions {
        &self.services
    }
    pub fn failures(&self) -> &[Failure] {
        &self.failures
    }

    fn shutdown(&mut self) {
        while let Some(mut plugin) = self.running.pop() {
            #[cfg(not(target_arch = "wasm32"))]
            for (operation, error) in plugin.jobs.stop() {
                self.failures
                    .push(Failure::new(plugin.id, operation, error));
            }
            for (kind, key) in plugin.contributions {
                if let Some(registry) = self.services.contributions.get_mut(&kind) {
                    registry.remove(key);
                }
            }
            for key in plugin.services.drain(..) {
                self.services.values.remove(&key.id);
            }
        }
    }

    pub fn stop(mut self) -> Vec<Failure> {
        self.shutdown();
        std::mem::take(&mut self.failures)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.shutdown();
    }
}
