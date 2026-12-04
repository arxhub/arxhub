#![doc = include_str!("../README.md")]

mod chord;
pub use chord::{format_chord, normalize_chord, validate_assignment};

use arx_core::runtime::ServicePlugin;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

pub const ID: &str = "hotkeys";

#[derive(Clone)]
pub struct Binding {
    pub id: String,
    pub layer: String,
    pub chord: String,
    pub title: String,
    pub native: bool,
    handler: Option<Rc<dyn Fn() -> bool>>,
    when: Option<Rc<dyn Fn() -> bool>>,
}

impl Binding {
    pub fn new(id: &str, layer: &str, chord: &str, title: &str) -> Self {
        Self {
            id: id.into(),
            layer: layer.into(),
            chord: chord.into(),
            title: title.into(),
            native: false,
            handler: None,
            when: None,
        }
    }

    /// The focused control owns the standard action (e.g. a text field's copy command).
    pub fn native(id: &str, layer: &str, chord: &str, title: &str) -> Self {
        Self {
            native: true,
            ..Self::new(id, layer, chord, title)
        }
    }

    pub fn on_run(mut self, action: impl Fn() -> bool + 'static) -> Self {
        self.handler = Some(Rc::new(action));
        self
    }

    pub fn when(mut self, enabled: impl Fn() -> bool + 'static) -> Self {
        self.when = Some(Rc::new(enabled));
        self
    }

    pub fn run(&self) -> Option<bool> {
        self.handler.as_ref().map(|action| action())
    }
}

/// A plugin can declare its commands without depending on the host window.
#[derive(Clone)]
pub struct Bindings(pub Vec<Binding>);

#[derive(Clone)]
pub struct Layer {
    pub id: String,
    pub title: String,
}

impl Layer {
    pub fn new(id: &str, title: &str) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
        }
    }
}

#[derive(Clone)]
pub struct Layers(pub Vec<Layer>);

type Overrides = BTreeMap<String, Option<String>>;
type Index = BTreeMap<String, BTreeMap<String, String>>;

struct Entry {
    owner: String,
    binding: Binding,
}

#[derive(Default)]
struct State {
    entries: BTreeMap<String, Entry>,
    defaults: Index,
    effective: Index,
    overrides: Overrides,
    layers: BTreeMap<String, (String, Layer)>,
    active: Vec<(u64, String)>,
    next_token: u64,
    diagnostics: Vec<(String, String)>,
}

fn effective<'a>(binding: &'a Binding, overrides: &'a Overrides) -> &'a str {
    match overrides.get(&binding.id) {
        Some(custom) => custom.as_deref().unwrap_or_default(),
        None => &binding.chord,
    }
}

fn indexed<'a>(index: &'a Index, layer: &str, chord: &str) -> Option<&'a String> {
    index.get(layer)?.get(chord)
}

fn insert(
    index: &mut Index,
    existing: Option<&Index>,
    layer: &str,
    chord: &str,
    id: &str,
) -> Result<(), String> {
    if chord.is_empty() {
        return Ok(());
    }
    let bindings = index.entry(layer.to_owned()).or_default();
    if let Some(other) = bindings
        .get(chord)
        .or_else(|| indexed(existing?, layer, chord))
    {
        return Err(
            arx_i18n::tr!("“{chord}” is already assigned to “{other}” in “{layer}” (command “{id}”)"; chord, other, layer, id
            ),
        );
    }
    bindings.insert(chord.to_owned(), id.to_owned());
    Ok(())
}

impl State {
    fn apply_overrides(&mut self, overrides: Overrides) -> Result<(), String> {
        let mut index = Index::new();
        for entry in self.entries.values() {
            let b = &entry.binding;
            insert(&mut index, None, &b.layer, effective(b, &overrides), &b.id)?;
        }
        self.effective = index;
        self.overrides = overrides;
        Ok(())
    }
}

#[derive(Default, Clone)]
pub struct Registry(Rc<RefCell<State>>);

impl Registry {
    /// A runtime registration is atomic. A rejected registration names both commands and the layer.
    pub fn register(&self, owner: &str, bindings: Bindings) -> Result<(), String> {
        let mut state = self.0.borrow_mut();
        let mut defaults = Index::new();
        let mut active = Index::new();
        let mut entries = BTreeMap::new();
        let result = (|| {
            if owner.trim().is_empty() {
                return Err(arx_i18n::tr!("Command owner missing").into());
            }
            for mut binding in bindings.0 {
                if binding.id.trim().is_empty()
                    || binding.layer.trim().is_empty()
                    || binding.title.trim().is_empty()
                {
                    return Err(arx_i18n::tr!("Command ID, scope and name are required").into());
                }
                if entries.contains_key(&binding.id) || state.entries.contains_key(&binding.id) {
                    return Err(arx_i18n::tr!(
                        "Command “{}” is already registered",
                        binding.id
                    ));
                }
                if !binding.chord.is_empty() {
                    binding.chord = validate_assignment(&binding.chord)?;
                }
                insert(
                    &mut defaults,
                    Some(&state.defaults),
                    &binding.layer,
                    &binding.chord,
                    &binding.id,
                )?;
                insert(
                    &mut active,
                    Some(&state.effective),
                    &binding.layer,
                    effective(&binding, &state.overrides),
                    &binding.id,
                )?;
                entries.insert(
                    binding.id.clone(),
                    Entry {
                        owner: owner.to_owned(),
                        binding,
                    },
                );
            }
            Ok(())
        })();
        if let Err(message) = result {
            state.diagnostics.push((owner.to_owned(), message.clone()));
            return Err(message);
        }
        state.entries.extend(entries);
        let State {
            defaults: default_index,
            effective: current_index,
            ..
        } = &mut *state;
        for (index, additions) in [(default_index, defaults), (current_index, active)] {
            for (layer, chords) in additions {
                index.entry(layer).or_default().extend(chords);
            }
        }
        Ok(())
    }

    pub fn unregister(&self, owner: &str) {
        let mut s = self.0.borrow_mut();
        s.entries.retain(|_, entry| entry.owner != owner);
        s.layers.retain(|_, (id, _)| id != owner);
        let mut active = std::mem::take(&mut s.active);
        active.retain(|(_, layer)| s.layers.contains_key(layer));
        s.active = active;
        let State {
            entries,
            defaults,
            effective,
            ..
        } = &mut *s;
        for index in [defaults, effective] {
            index.retain(|_, chords| {
                chords.retain(|_, id| entries.contains_key(id));
                !chords.is_empty()
            });
        }
        s.diagnostics.retain(|(id, _)| id != owner);
    }

    pub fn conflicts(&self) -> Vec<String> {
        self.0
            .borrow()
            .diagnostics
            .iter()
            .map(|(_, msg)| msg.clone())
            .collect()
    }

    pub fn register_layer(&self, owner: &str, layer: Layer) -> Result<(), String> {
        let mut s = self.0.borrow_mut();
        if owner.trim().is_empty() || layer.id.trim().is_empty() || layer.title.trim().is_empty() {
            let msg = arx_i18n::tr!("Owner, ID and scope name are required").to_owned();
            s.diagnostics.push((owner.to_owned(), msg.clone()));
            return Err(msg);
        }
        if s.layers.contains_key(&layer.id) {
            let msg = arx_i18n::tr!("Scope “{}” is already registered", layer.id);
            s.diagnostics.push((owner.to_owned(), msg.clone()));
            return Err(msg);
        }
        s.layers.insert(layer.id.clone(), (owner.to_owned(), layer));
        Ok(())
    }

    pub fn layer_title(&self, id: &str) -> String {
        self.0
            .borrow()
            .layers
            .get(id)
            .map(|(_, l)| l.title.clone())
            .unwrap_or_else(|| id.into())
    }

    /// Hold the guard for the lifetime of the focused panel or overlay.
    pub fn activate(&self, layer: &str) -> Result<ActiveLayer, String> {
        let mut s = self.0.borrow_mut();
        if !s.layers.contains_key(layer) {
            return Err(arx_i18n::tr!("Unknown scope “{layer}”"; layer));
        }
        s.next_token += 1;
        let token = s.next_token;
        s.active.push((token, layer.into()));
        Ok(ActiveLayer {
            state: Rc::downgrade(&self.0),
            token,
        })
    }

    pub fn active_layers(&self) -> Vec<String> {
        let mut layers = Vec::new();
        for (_, layer) in self.0.borrow().active.iter().rev() {
            if !layers.contains(layer) {
                layers.push(layer.clone());
            }
        }
        layers
    }

    pub fn list(&self) -> Vec<Binding> {
        let s = self.0.borrow();
        s.entries
            .values()
            .map(|entry| {
                let mut b = entry.binding.clone();
                b.chord = effective(&b, &s.overrides).to_owned();
                b
            })
            .collect()
    }

    pub fn resolve(&self, stack: &[&str], chord: &str) -> Option<Binding> {
        self.lookup(stack, chord, false)
    }

    /// Used when a native control must suppress its old built-in shortcut after reassignment.
    pub fn default_binding(&self, stack: &[&str], chord: &str) -> Option<Binding> {
        self.lookup(stack, chord, true)
    }

    fn lookup(&self, stack: &[&str], chord: &str, defaults: bool) -> Option<Binding> {
        let normalized = normalize_chord(chord).ok()?;
        stack.iter().find_map(|layer| {
            let mut binding = {
                let s = self.0.borrow();
                let index = if defaults { &s.defaults } else { &s.effective };
                let id = indexed(index, layer, &normalized)?;
                s.entries.get(id)?.binding.clone()
            };
            if binding.when.as_ref().is_some_and(|enabled| !enabled()) {
                return None;
            }
            binding.chord.clone_from(&normalized);
            Some(binding)
        })
    }

    /// The effective chord for a shortcut hint. Unassigned and unavailable commands have no hint.
    pub fn chord(&self, id: &str) -> Option<String> {
        let s = self.0.borrow();
        let chord = effective(&s.entries.get(id)?.binding, &s.overrides);
        (!chord.is_empty()).then(|| chord.to_owned())
    }

    pub fn default_chord(&self, id: &str) -> Option<String> {
        self.0
            .borrow()
            .entries
            .get(id)
            .map(|entry| entry.binding.chord.clone())
    }

    pub fn overridden(&self, id: &str) -> bool {
        self.0.borrow().overrides.contains_key(id)
    }

    pub fn rebind(&self, id: &str, chord: Option<&str>) -> Result<(), String> {
        self.edit(id, chord, false)
    }

    /// Explicit replacement clears the other command in this layer in the same update.
    pub fn replace(&self, id: &str, chord: Option<&str>) -> Result<(), String> {
        self.edit(id, chord, true)
    }

    fn edit(&self, id: &str, chord: Option<&str>, replace: bool) -> Result<(), String> {
        let mut s = self.0.borrow_mut();
        let entry = s
            .entries
            .get(id)
            .ok_or_else(|| arx_i18n::tr!("Unknown command “{id}”"; id))?;
        let normalized = chord.map(validate_assignment).transpose()?;
        let mut overrides = s.overrides.clone();
        if replace
            && let Some(other) = normalized
                .as_deref()
                .and_then(|c| indexed(&s.effective, &entry.binding.layer, c))
            && other != id
        {
            overrides.insert(other.clone(), None);
        }
        if normalized.as_deref().unwrap_or_default() == entry.binding.chord {
            overrides.remove(id);
        } else {
            overrides.insert(id.into(), normalized);
        }
        s.apply_overrides(overrides)
    }

    pub fn reset(&self, id: &str) -> Result<(), String> {
        let mut s = self.0.borrow_mut();
        if !s.entries.contains_key(id) {
            return Err(arx_i18n::tr!("Unknown command “{id}”"; id));
        }
        let mut overrides = s.overrides.clone();
        overrides.remove(id);
        s.apply_overrides(overrides)
    }

    /// JSON object of command IDs to chords. Null disables a command. IDs of currently
    /// absent plugins round-trip so disabling a plugin does not erase its preferences.
    pub fn load_overrides(&self, json: &str) -> Result<(), String> {
        let mut overrides: Overrides = serde_json::from_str(json).map_err(|e| e.to_string())?;
        for (id, value) in &mut overrides {
            if id.trim().is_empty() {
                return Err(arx_i18n::tr!("Empty command ID").into());
            }
            if let Some(chord) = value {
                *chord = validate_assignment(chord)?;
            }
        }
        self.0.borrow_mut().apply_overrides(overrides)
    }

    pub fn overrides_json(&self) -> String {
        serde_json::to_string(&self.0.borrow().overrides).expect("strings and null serialize")
    }
}

pub struct ActiveLayer {
    state: Weak<RefCell<State>>,
    token: u64,
}

impl Drop for ActiveLayer {
    fn drop(&mut self) {
        if let Some(state) = self.state.upgrade() {
            state
                .borrow_mut()
                .active
                .retain(|(token, _)| *token != self.token);
        }
    }
}

pub fn plugin() -> ServicePlugin {
    ServicePlugin::new(ID, |ctx| {
        let registry = Registry::default();
        for (owner, layers) in ctx.contributions::<Layers>()? {
            for layer in &layers.0 {
                // Optional declarations cannot prevent startup of the essential service.
                let _ = registry.register_layer(owner, layer.clone());
            }
        }
        for (owner, bindings) in ctx.contributions::<Bindings>()? {
            for binding in &bindings.0 {
                let _ = registry.register(owner, Bindings(vec![binding.clone()]));
            }
        }
        ctx.publish(registry)
    })
    .collects::<Bindings>()
    .collects::<Layers>()
    .provides::<Registry>()
}
