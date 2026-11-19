//! MaLiLib 0.24.2 client config files (`config/<modid>.json`).
//! Loads the real Gson-compatible JSON format and retains every category/option,
//! including options unknown to Horizon, so configs survive partial mod support.
use super::{Game, malilib_json::Json};
use std::{
    fs,
    path::{Path, PathBuf},
};

const FILES: [&str; 6] = [
    "litematica.json",
    "minihud.json",
    "tweakeroo.json",
    "itemscroller.json",
    "tweakermore.json",
    "malilib.json",
];

#[derive(Default)]
pub(super) struct MalilibConfigs {
    loaded: bool,
    dirty: bool,
    /// Whether any of the mods' config files existed: the client mods are in use.
    present: bool,
    files: Vec<(PathBuf, Json)>,
    schemas: Vec<ModSchema>,
}

#[derive(Default)]
struct ModSchema {
    file: String,
    categories: Vec<(String, Vec<options::Config>)>,
}

impl ModSchema {
    fn new(file: &str) -> Self {
        Self {
            file: file.into(),
            ..Self::default()
        }
    }

    fn category(&mut self, name: &str) -> &mut Vec<options::Config> {
        if let Some(index) = self
            .categories
            .iter()
            .position(|(category, _)| category == name)
        {
            return &mut self.categories[index].1;
        }
        self.categories.push((name.to_owned(), Vec::new()));
        &mut self.categories.last_mut().expect("just inserted").1
    }

    fn apply(&mut self, doc: &Json) {
        for (category, values) in &mut self.categories {
            if category.ends_with("Hotkeys") {
                options::read_hotkeys(doc, category, values);
            } else {
                options::read_config_base(doc, category, values);
            }
        }
    }

    fn write(&self, doc: &mut Json) {
        for (category, values) in &self.categories {
            if category.ends_with("Hotkeys") {
                options::write_hotkeys(doc, category, values);
            } else {
                options::write_config_base(doc, category, values);
            }
        }
    }
}

fn schemas() -> Vec<ModSchema> {
    use options::{Config as C, KeybindSettings as K};
    let mut l = ModSchema::new("litematica.json");
    l.category("Generic").extend([
        C::boolean("easyPlaceMode", false),
        C::boolean("pickBlockEnabled", true),
        C::boolean("toolItemEnabled", true),
        C::boolean("areaSelectionsPerWorld", true),
    ]);
    l.category("Colors").extend([
        C::color("areaSelectionBoxSideColor", "#30FFFFFF"),
        C::color("schematicOverlayColorMissing", "#2C33B3E6"),
        C::color("schematicOverlayColorExtra", "#4CFF4CE6"),
    ]);
    l.category("Hotkeys").extend([
        C::hotkey("easyPlaceToggle", "", K::DEFAULT),
        C::hotkey("layerNext", "", K::DEFAULT),
        C::hotkey("layerPrevious", "", K::DEFAULT),
    ]);
    let mut m = ModSchema::new("minihud.json");
    m.category("Colors")
        .push(C::color("textColor", "#FFE0E0E0"));
    m.category("InfoTypeToggles")
        .push(C::boolean_hotkeyed("infoFPS", false, "", K::DEFAULT));
    m.category("InfoHotkeys")
        .push(C::hotkey("infoFPS", "", K::DEFAULT));
    m.category("RendererToggles").push(C::boolean_hotkeyed(
        "overlayLightLevel",
        false,
        "",
        K::DEFAULT,
    ));
    m.category("RendererHotkeys")
        .push(C::hotkey("overlayLightLevel", "", K::DEFAULT));
    let mut t = ModSchema::new("tweakeroo.json");
    t.category("TweakToggles").push(C::boolean_hotkeyed(
        "tweakGammaOverride",
        false,
        "",
        K::DEFAULT,
    ));
    t.category("DisableToggles").push(C::boolean_hotkeyed(
        "disableNauseaEffect",
        false,
        "",
        K::DEFAULT,
    ));
    t.category("TweakHotkeys")
        .push(C::hotkey("tweakGammaOverride", "", K::DEFAULT));
    let mut i = ModSchema::new("itemscroller.json");
    i.category("Generic")
        .push(C::boolean("useSlotPositionAwareScrollDirection", false));
    i.category("Toggles")
        .push(C::boolean("enableScrollingEverything", true));
    i.category("Hotkeys")
        .push(C::hotkey("keyMoveEverything", "", K::DEFAULT));
    let mut base = ModSchema::new("malilib.json");
    base.category("Generic").extend([
        C::boolean_hotkeyed("enableActionbarMessages", true, "", K::DEFAULT),
        C::boolean_hotkeyed("enableConfigSwitcher", true, "", K::DEFAULT),
    ]);
    let tm = ModSchema::new("tweakermore.json");
    vec![l, m, t, i, tm, base]
}

impl MalilibConfigs {
    fn load_from(&mut self, config_dir: &Path) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.schemas = schemas();
        for name in FILES {
            let path = config_dir.join(name);
            let parsed = match fs::read_to_string(&path) {
                Ok(text) => match Json::parse(&text) {
                    Ok(Json::Obj(root)) => {
                        self.present = true;
                        Json::Obj(root)
                    }
                    Ok(_) => {
                        log::warn!("MaLiLib config {} root must be an object", path.display());
                        continue;
                    }
                    Err(e) => {
                        log::warn!("MaLiLib config {}: {e}", path.display());
                        continue;
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Json::Obj(Vec::new()),
                Err(e) => {
                    log::warn!("MaLiLib config {}: {e}", path.display());
                    continue;
                }
            };
            if let Some(schema) = self.schemas.iter_mut().find(|s| s.file == name) {
                schema.apply(&parsed);
            }
            self.files.push((path, parsed));
        }
    }

    /// Whether the client mods are in use (any of their config files exists). Without them the
    /// game shows no mod UI, as vanilla.
    pub(super) fn present(&self) -> bool {
        self.present
    }

    /// Current parsed document for a supported mod (also exposes unknown keys).
    #[allow(dead_code)]
    pub(super) fn document(&self, mod_id: &str) -> Option<&Json> {
        let name = format!("{mod_id}.json");
        self.files
            .iter()
            .find(|(p, _)| p.file_name().is_some_and(|n| n == name.as_str()))
            .map(|(_, v)| v)
    }

    /// Writes parsed documents with Gson pretty formatting, creating absent defaults.
    fn save(&mut self) {
        let mut succeeded = true;
        for (path, doc) in &mut self.files {
            if let Some(schema) = self
                .schemas
                .iter()
                .find(|s| path.file_name().is_some_and(|n| n == s.file.as_str()))
            {
                schema.write(doc);
            }
            if let Some(parent) = path.parent()
                && let Err(e) = fs::create_dir_all(parent)
            {
                log::warn!("MaLiLib config {}: {e}", path.display());
                succeeded = false;
                continue;
            }
            if let Err(e) = fs::write(&*path, doc.to_pretty()) {
                log::warn!("MaLiLib config {}: {e}", path.display());
                succeeded = false;
            }
        }
        if succeeded {
            self.dirty = false;
        }
    }

    /// Typed value accessor used by feature integrations. Unknown names remain absent.
    #[allow(dead_code)]
    pub(super) fn boolean(&self, mod_id: &str, name: &str) -> Option<bool> {
        let schema = self
            .schemas
            .iter()
            .find(|s| s.file == format!("{mod_id}.json"))?;
        schema
            .categories
            .iter()
            .flat_map(|(_, values)| values)
            .find_map(|c| {
                if c.name() != name {
                    return None;
                }
                match c {
                    options::Config::Boolean { value, .. }
                    | options::Config::BooleanHotkeyed { value, .. } => Some(*value),
                    _ => None,
                }
            })
    }

    /// Parsed codes and MaLiLib's allow-extra setting for a loaded hotkey.
    #[allow(dead_code)]
    pub(super) fn hotkey_binding(&self, mod_id: &str, name: &str) -> Option<(Vec<i32>, bool)> {
        let schema = self
            .schemas
            .iter()
            .find(|s| s.file == format!("{mod_id}.json"))?;
        schema
            .categories
            .iter()
            .flat_map(|(_, values)| values)
            .find_map(|option| {
                if option.name() != name {
                    return None;
                }
                let bind = option.keybind()?;
                Some((bind.keys.clone(), bind.settings.allow_extra_keys))
            })
    }

    /// Updates a known boolean while preserving a BooleanHotkeyed option's keybind object.
    #[allow(dead_code)]
    pub(super) fn set_boolean(&mut self, mod_id: &str, name: &str, value: bool) -> bool {
        let filename = format!("{mod_id}.json");
        let Some(schema) = self.schemas.iter_mut().find(|s| s.file == filename) else {
            return false;
        };
        let Some((category, option)) =
            schema.categories.iter_mut().find_map(|(category, values)| {
                values
                    .iter_mut()
                    .find(|c| c.name() == name)
                    .map(|option| (category.clone(), option))
            })
        else {
            return false;
        };
        if !matches!(
            option,
            options::Config::Boolean { .. } | options::Config::BooleanHotkeyed { .. }
        ) {
            return false;
        }
        option.set_from_string(if value { "true" } else { "false" });
        let Some((_, doc)) = self
            .files
            .iter_mut()
            .find(|(p, _)| p.file_name().is_some_and(|n| n == filename.as_str()))
        else {
            return false;
        };
        let Some(section) = options::get_nested_object(doc, &category, true) else {
            return false;
        };
        match section {
            Json::Obj(fields) => {
                if let Some((_, entry)) = fields.iter_mut().find(|(key, _)| key == name) {
                    if let Json::Obj(_) = entry {
                        entry.set("enabled", Json::Bool(value));
                    } else {
                        *entry = Json::Bool(value);
                    }
                } else {
                    fields.push((name.to_owned(), option.to_json()));
                }
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }

    pub(super) fn save_if_dirty(&mut self) {
        if self.dirty {
            self.save();
        }
    }
}

impl Game<'_> {
    /// MaLiLib configs are loaded once on the first client frame, independently
    /// of Horizon's native TOML mod-config API.
    pub(super) fn malilib_configs_client_start(&mut self) {
        if self.malilib_configs.loaded {
            return;
        }
        let dir = horizon_client::logging::shared_dir(&horizon_client::logging::player_dir())
            .join("config");
        self.malilib_configs.load_from(&dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_color_coded_options_and_preserves_unknown_entries() {
        let source = "{\"Generic\":{\"areaSelectionBoxSideColor\":\"#30FFFFFF\",\"unknownFutureOption\":true},\"Hotkeys\":{\"saveAreaAsSchematicToFile\":{\"keys\":\"LEFT_CONTROL,S\",\"settings\":{\"context\":\"INGAME\"}}}}";
        let doc = Json::parse(source).unwrap();
        let text = doc.to_pretty();
        assert!(text.contains("#30FFFFFF"));
        assert!(text.contains("unknownFutureOption"));
        assert!(text.contains("LEFT_CONTROL,S"));
        assert_eq!(Json::parse(&text).unwrap(), doc);
    }

    #[test]
    fn schemas_load_values_and_save_without_losing_unknown_keys() {
        let mut registry = schemas();
        let schema = registry
            .iter_mut()
            .find(|s| s.file == "litematica.json")
            .unwrap();
        let mut doc = Json::parse(r##"{"Generic":{"easyPlaceMode":true,"future":7},"Colors":{"areaSelectionBoxSideColor":"#30FFFFFF"}}"##).unwrap();
        schema.apply(&doc);
        assert_eq!(
            schema.category("Generic")[0].string_value().as_deref(),
            Some("true")
        );
        schema.write(&mut doc);
        let output = doc.to_pretty();
        assert!(output.contains("\"future\": 7"));
        assert!(output.contains("#30FFFFFF"));
    }

    #[test]
    fn real_toggle_categories_load_update_and_save_without_losing_hotkeys() {
        let dir =
            std::env::temp_dir().join(format!("horizon-malilib-runtime-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("tweakeroo.json"),
            r##"{"TweakToggles":{"tweakGammaOverride":{"enabled":true,"hotkey":{"keys":"F8"}}},"future":{"keep":1}}"##,
        ).unwrap();
        let mut configs = MalilibConfigs::default();
        configs.load_from(&dir);
        assert_eq!(configs.files.len(), FILES.len());
        assert_eq!(
            configs.boolean("tweakeroo", "tweakGammaOverride"),
            Some(true)
        );
        assert!(configs.set_boolean("tweakeroo", "tweakGammaOverride", false));
        assert_eq!(
            configs.boolean("tweakeroo", "tweakGammaOverride"),
            Some(false)
        );
        configs.save_if_dirty();
        let saved = fs::read_to_string(dir.join("tweakeroo.json")).unwrap();
        let doc = Json::parse(&saved).unwrap();
        assert_eq!(
            doc.get("TweakToggles")
                .unwrap()
                .get("tweakGammaOverride")
                .unwrap()
                .get("enabled")
                .unwrap()
                .as_bool(),
            Some(false)
        );
        assert_eq!(
            doc.get("TweakToggles")
                .unwrap()
                .get("tweakGammaOverride")
                .unwrap()
                .get("hotkey")
                .unwrap()
                .get("keys")
                .unwrap()
                .as_string()
                .as_deref(),
            Some("F8")
        );
        assert_eq!(
            doc.get("future").unwrap().get("keep").unwrap().as_i32(),
            Some(1)
        );
        assert!(!configs.dirty);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn real_hotkey_category_maps_ma_lilib_key_names_to_glfw_codes() {
        let dir = std::env::temp_dir().join(format!("horizon-malilib-keys-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("litematica.json"),
            r##"{"Hotkeys":{"easyPlaceToggle":{"keys":"LEFT_CONTROL,G"}}}"##,
        )
        .unwrap();
        let mut configs = MalilibConfigs::default();
        configs.load_from(&dir);
        assert_eq!(
            configs.hotkey_binding("litematica", "easyPlaceToggle"),
            Some((vec![341, 71], false))
        );
        let _ = fs::remove_dir_all(dir);
    }
}

#[path = "malilib_configs_options.rs"]
pub mod options;
