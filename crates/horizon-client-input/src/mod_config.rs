//! Persistent JSON settings and a small action dispatcher for client mods.
//! The JSON value is retained verbatim so mods can preserve settings they do not yet expose.
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct ConfigFile {
    path: PathBuf,
    value: Value,
}
impl ConfigFile {
    pub fn load(path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        let value = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Value::Object(Default::default()),
            Err(e) => return Err(e),
        };
        if !value.is_object() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "mod config root must be an object",
            ));
        }
        Ok(Self { path, value })
    }
    pub fn value(&self) -> &Value {
        &self.value
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.value.get(key)
    }
    pub fn set(&mut self, key: impl Into<String>, value: Value) {
        if let Some(object) = self.value.as_object_mut() {
            object.insert(key.into(), value);
        }
    }
    /// Writes by atomic replace, creating `config/` parents when needed.
    pub fn save(&self) -> io::Result<()> {
        let parent = self.path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let mut temporary = self.path.clone();
        temporary.set_extension("json.tmp");
        let mut bytes = serde_json::to_vec_pretty(&self.value).map_err(io::Error::other)?;
        bytes.push(b'\n');
        fs::write(&temporary, bytes)?;
        if self.path.exists() {
            fs::remove_file(&self.path)?;
        }
        fs::rename(temporary, &self.path)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub action: String,
    pub key: String,
    pub modifiers: BTreeSet<String>,
}
#[derive(Default)]
pub struct Hotkeys {
    bindings: BTreeMap<String, Binding>,
    held: BTreeSet<String>,
}
impl Hotkeys {
    pub fn bind(
        &mut self,
        action: impl Into<String>,
        key: impl Into<String>,
        modifiers: impl IntoIterator<Item = String>,
    ) {
        let action = action.into();
        self.bindings.insert(
            action.clone(),
            Binding {
                action,
                key: key.into(),
                modifiers: modifiers.into_iter().collect(),
            },
        );
    }
    /// Returns actions on key-down only. Touch callers must pass an explicit key-down generated
    /// by Horizon's on-screen button; finger taps are never converted into click actions here.
    pub fn key_down(&mut self, key: &str, modifiers: &BTreeSet<String>) -> Vec<String> {
        let fresh = self.held.insert(key.to_owned());
        if !fresh {
            return Vec::new();
        }
        self.bindings
            .values()
            .filter(|b| b.key == key && &b.modifiers == modifiers)
            .map(|b| b.action.clone())
            .collect()
    }
    pub fn key_up(&mut self, key: &str) {
        self.held.remove(key);
    }
    pub fn load_json(&mut self, value: &Value) {
        for (action, spec) in value.as_object().into_iter().flatten() {
            let Some(key) = spec.get("key").and_then(Value::as_str) else {
                continue;
            };
            let modifiers = spec
                .get("modifiers")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>();
            self.bind(action, key, modifiers);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keydown_is_edge_triggered_and_rearms_on_release() {
        let mut h = Hotkeys::default();
        h.bind("test.action", "key.keyboard.g", Vec::<String>::new());
        let m = BTreeSet::new();
        assert_eq!(h.key_down("key.keyboard.g", &m), ["test.action"]);
        assert!(h.key_down("key.keyboard.g", &m).is_empty());
        h.key_up("key.keyboard.g");
        assert_eq!(h.key_down("key.keyboard.g", &m), ["test.action"]);
    }
    #[test]
    fn config_round_trips_unknown_settings() {
        let dir = std::env::temp_dir().join(format!("horizon-mod-config-{}", std::process::id()));
        let path = dir.join("config/test.json");
        let mut c = ConfigFile::load(&path).unwrap();
        c.set("known", serde_json::json!(true));
        c.set("future", serde_json::json!({"x":1}));
        c.save().unwrap();
        let c = ConfigFile::load(&path).unwrap();
        assert_eq!(c.get("future").unwrap()["x"], 1);
        let _ = fs::remove_dir_all(dir);
    }
}
