//! Runtime registry for optional client-mod hotkeys.
//!
//! Bindings are matched against the physical GLFW-style key/mouse codes. A
//! binding fires once when it becomes active and once when it becomes inactive.
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyAction {
    Press,
    Release,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeyBinding {
    pub name: String,
    /// Physical key/button codes required simultaneously.
    pub keys: Vec<i32>,
    /// Permit additional held keys (e.g. a modifier) alongside this chord.
    pub allow_extra: bool,
}

#[derive(Default)]
pub struct HotkeyRegistry {
    bindings: Vec<HotkeyBinding>,
    held: HashSet<i32>,
    active: HashSet<usize>,
    callbacks: HashMap<String, Box<dyn FnMut(HotkeyAction) + Send>>,
}

impl HotkeyRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register<F>(
        &mut self,
        name: impl Into<String>,
        keys: Vec<i32>,
        allow_extra: bool,
        callback: F,
    ) where
        F: FnMut(HotkeyAction) + Send + 'static,
    {
        let name = name.into();
        self.unregister(&name);
        self.callbacks.insert(name.clone(), Box::new(callback));
        self.bindings.push(HotkeyBinding {
            name,
            keys,
            allow_extra,
        });
    }

    pub fn unregister(&mut self, name: &str) {
        if let Some(index) = self.bindings.iter().position(|b| b.name == name) {
            if self.active.remove(&index)
                && let Some(callback) = self.callbacks.get_mut(name)
            {
                callback(HotkeyAction::Release);
            }
            self.bindings.remove(index);
            self.active = self
                .active
                .iter()
                .map(|&active| if active > index { active - 1 } else { active })
                .collect();
        }
        self.callbacks.remove(name);
    }

    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }
    pub fn held_keys(&self) -> &HashSet<i32> {
        &self.held
    }

    /// Feed one physical input transition. Repeated key-down events don't
    /// generate duplicate presses. Callbacks run after state has been updated.
    pub fn input(&mut self, code: i32, pressed: bool) {
        if pressed {
            self.held.insert(code);
        } else {
            self.held.remove(&code);
        }
        let mut transitions = Vec::new();
        for (i, binding) in self.bindings.iter().enumerate() {
            let matches = !binding.keys.is_empty()
                && binding.keys.iter().all(|key| self.held.contains(key))
                && (binding.allow_extra
                    || self.held.len() == binding.keys.iter().collect::<HashSet<_>>().len());
            let was_active = self.active.contains(&i);
            if matches && !was_active {
                self.active.insert(i);
                transitions.push((binding.name.clone(), HotkeyAction::Press));
            } else if !matches && was_active {
                self.active.remove(&i);
                transitions.push((binding.name.clone(), HotkeyAction::Release));
            }
        }
        for (name, action) in transitions {
            if let Some(callback) = self.callbacks.get_mut(&name) {
                callback(action);
            }
        }
    }

    /// Clear all held inputs, releasing any currently active bindings.
    pub fn release_all(&mut self) {
        let mut active: Vec<_> = std::mem::take(&mut self.active).into_iter().collect();
        active.sort_unstable();
        self.held.clear();
        for i in active {
            if let Some(binding) = self.bindings.get(i)
                && let Some(callback) = self.callbacks.get_mut(&binding.name)
            {
                callback(HotkeyAction::Release);
            }
        }
    }
}

use std::sync::{Mutex, OnceLock};
static GLOBAL_HOTKEYS: OnceLock<Mutex<HotkeyRegistry>> = OnceLock::new();
fn global() -> &'static Mutex<HotkeyRegistry> {
    GLOBAL_HOTKEYS.get_or_init(|| Mutex::new(HotkeyRegistry::new()))
}

/// Register a client mod hotkey. Codes use `KeyCode as i32` for keyboard
/// keys and `-100 - button_index` for mouse buttons (left is -100).
pub fn register<F>(name: impl Into<String>, keys: Vec<i32>, allow_extra: bool, callback: F)
where
    F: FnMut(HotkeyAction) + Send + 'static,
{
    if let Ok(mut registry) = global().lock() {
        registry.register(name, keys, allow_extra, callback);
    }
}

/// Remove a previously registered client mod hotkey.
pub fn unregister(name: &str) {
    if let Ok(mut registry) = global().lock() {
        registry.unregister(name);
    }
}

/// Feed a physical transition into the process-wide registry.
pub fn dispatch(code: i32, pressed: bool) {
    if let Ok(mut registry) = global().lock() {
        registry.input(code, pressed);
    }
}

/// Release held bindings when the input focus is lost.
pub fn release_all() {
    if let Ok(mut registry) = global().lock() {
        registry.release_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn callbacks_fire_once_on_chord_edges_and_release_on_modifier_up() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let mut registry = HotkeyRegistry::new();
        registry.register("example", vec![341, 65], false, move |a| {
            sink.lock().unwrap().push(a)
        });
        registry.input(341, true);
        registry.input(65, true);
        registry.input(65, true); // native repeat is not a second press
        registry.input(341, false);
        assert_eq!(
            *events.lock().unwrap(),
            vec![HotkeyAction::Press, HotkeyAction::Release]
        );
    }

    #[test]
    fn empty_registry_and_extra_keys_are_inert_by_default() {
        let mut registry = HotkeyRegistry::new();
        registry.input(65, true);
        assert!(registry.is_empty());
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        registry.register("single", vec![65], false, move |a| {
            sink.lock().unwrap().push(a)
        });
        registry.input(66, true);
        registry.input(65, true);
        assert!(events.lock().unwrap().is_empty());
    }

    #[test]
    fn unregistering_one_action_releases_only_it_and_keeps_other_indices_live() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let mut registry = HotkeyRegistry::new();
        let first = events.clone();
        registry.register("first", vec![65], true, move |a| {
            first.lock().unwrap().push(("first", a))
        });
        let second = events.clone();
        registry.register("second", vec![66], true, move |a| {
            second.lock().unwrap().push(("second", a))
        });
        registry.input(65, true);
        registry.input(66, true);
        registry.unregister("first");
        registry.input(66, false);
        assert_eq!(
            *events.lock().unwrap(),
            vec![
                ("first", HotkeyAction::Press),
                ("second", HotkeyAction::Press),
                ("first", HotkeyAction::Release),
                ("second", HotkeyAction::Release),
            ]
        );
    }

    #[test]
    fn replacing_an_active_binding_releases_the_old_callback_before_rebinding() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let mut registry = HotkeyRegistry::new();
        let old = events.clone();
        registry.register("action", vec![65], false, move |a| {
            old.lock().unwrap().push(("old", a))
        });
        registry.input(65, true);
        let new = events.clone();
        registry.register("action", vec![66], false, move |a| {
            new.lock().unwrap().push(("new", a))
        });
        registry.input(65, false);
        registry.input(66, true);
        registry.input(66, false);
        assert_eq!(
            *events.lock().unwrap(),
            vec![
                ("old", HotkeyAction::Press),
                ("old", HotkeyAction::Release),
                ("new", HotkeyAction::Press),
                ("new", HotkeyAction::Release),
            ]
        );
    }
}
