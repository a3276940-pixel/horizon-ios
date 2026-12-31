//! The `minecraft:block_transformer` registry (axe, hoe, shovel) that
//! `BlockTransformer.transformBlock` reads: each transform's rule based state
//! provider is evaluated against the clicked block and the block above.
//! `tools/test_block_transformer_parity.py` compares every block state with
//! vanilla.
use crate::{Result, items::Items};
use horizon_world::{chunk::BlockState, registry::BlockRegistry};
use serde_json::Value;
use std::{collections::HashMap, fs, path::Path};

enum Predicate {
    Blocks(Vec<String>),
    /// The block at an offset is one of these (`HoeItem.onlyIfAirAbove`: air above).
    BlocksAt {
        names: Vec<String>,
        offset: [i32; 3],
    },
    Tag {
        tag: String,
        offset: [i32; 3],
    },
    AllOf(Vec<Predicate>),
    AnyOf(Vec<Predicate>),
}

enum Provider {
    Rules(Vec<(Predicate, Provider)>),
    State(BlockState),
    /// `CopyPropertiesProvider`: the source with the clicked block's properties.
    Copy(Box<Provider>),
}

/// One `BlockTransformData`.
pub struct Transform {
    provider: Provider,
    pub disallowed_faces: Vec<String>,
    pub sound: String,
    pub particle: String,
    pub loot: Option<String>,
    pub drop_strategy: String,
    pub update_from_neighbors: bool,
    pub transform_type: String,
    pub consume_on_use: bool,
    pub damage: u32,
}

pub struct Transformers {
    transformers: HashMap<String, Vec<Transform>>,
}

/// What the transformer reads of the world: the block state at an offset from
/// the clicked position.
pub trait Around {
    fn state(&self, offset: [i32; 3]) -> BlockState;
}

fn state_of(value: &Value, registry: &BlockRegistry) -> Option<BlockState> {
    let name = value["id"].as_str().or_else(|| value["Name"].as_str())?;
    let default = registry.default_state(name)?;
    let mut state = registry.state(default)?.clone();
    for (k, v) in value["properties"].as_object().into_iter().flatten() {
        state.properties.insert(k.clone(), v.as_str()?.to_owned());
    }
    Some(state)
}

fn predicate(value: &Value) -> Option<Predicate> {
    Some(match value["type"].as_str()? {
        "minecraft:matching_blocks" => Predicate::Blocks(match &value["blocks"] {
            Value::String(s) => vec![s.clone()],
            Value::Array(a) => a
                .iter()
                .filter_map(|b| b.as_str().map(str::to_owned))
                .collect(),
            _ => return None,
        }),
        "minecraft:matching_block_tag" => {
            let o = value["offset"].as_array();
            let at = |i: usize| {
                o.and_then(|o| o.get(i))
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32
            };
            Predicate::Tag {
                tag: value["tag"].as_str()?.to_owned(),
                offset: [at(0), at(1), at(2)],
            }
        }
        "minecraft:all_of" => Predicate::AllOf(
            value["predicates"]
                .as_array()?
                .iter()
                .map(predicate)
                .collect::<Option<_>>()?,
        ),
        "minecraft:any_of" => Predicate::AnyOf(
            value["predicates"]
                .as_array()?
                .iter()
                .map(predicate)
                .collect::<Option<_>>()?,
        ),
        _ => return None,
    })
}

fn provider(value: &Value, registry: &BlockRegistry) -> Option<Provider> {
    match value["type"].as_str() {
        Some("minecraft:rule_based") => {
            let mut rules = Vec::new();
            for rule in value["rules"].as_array()? {
                rules.push((
                    predicate(&rule["if_true"])?,
                    provider(&rule["then"], registry)?,
                ));
            }
            Some(Provider::Rules(rules))
        }
        Some("minecraft:copy_properties") => Some(Provider::Copy(Box::new(provider(
            &value["source"],
            registry,
        )?))),
        _ => state_of(value, registry).map(Provider::State),
    }
}

/// `BlockState.withPropertiesOf`: the properties both blocks have.
fn with_properties_of(
    registry: &BlockRegistry,
    mut state: BlockState,
    old: &BlockState,
) -> Option<BlockState> {
    let defaults = registry
        .default_state(&state.name)
        .and_then(|id| registry.state(id))?;
    for (k, v) in &old.properties {
        if defaults.properties.contains_key(k) {
            let mut candidate = state.clone();
            candidate.properties.insert(k.clone(), v.clone());
            if registry.resolve(&candidate).is_ok() {
                state = candidate;
            }
        }
    }
    Some(state)
}

impl Predicate {
    fn test(&self, items: &Items, around: &dyn Around) -> bool {
        match self {
            Self::Blocks(names) => {
                let state = around.state([0, 0, 0]);
                names.contains(&state.name)
            }
            Self::BlocksAt { names, offset } => names.contains(&around.state(*offset).name),
            Self::Tag { tag, offset } => {
                let state = around.state(*offset);
                items
                    .block_tags
                    .get(tag)
                    .is_some_and(|members| members.contains(&state.name))
            }
            Self::AllOf(all) => all.iter().all(|p| p.test(items, around)),
            Self::AnyOf(any) => any.iter().any(|p| p.test(items, around)),
        }
    }
}

impl Provider {
    fn state(
        &self,
        items: &Items,
        registry: &BlockRegistry,
        around: &dyn Around,
    ) -> Option<BlockState> {
        match self {
            Self::Rules(rules) => rules
                .iter()
                .find(|(p, _)| p.test(items, around))
                .and_then(|(_, then)| then.state(items, registry, around)),
            Self::State(state) => Some(state.clone()),
            Self::Copy(source) => {
                let state = source.state(items, registry, around)?;
                with_properties_of(registry, state, &around.state([0, 0, 0]))
            }
        }
    }
}

impl Transformers {
    /// Reads `data/minecraft/block_transformer/*.json`.
    pub fn load(root: &Path, registry: &BlockRegistry) -> Result<Self> {
        let mut transformers: HashMap<String, Vec<Transform>> = HashMap::new();
        let dir = root.join("data/minecraft/block_transformer");
        if dir.exists() {
            for entry in fs::read_dir(&dir)?.flatten() {
                let path = entry.path();
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let list: Value = serde_json::from_slice(&fs::read(&path)?)?;
                let mut transforms = Vec::new();
                for t in list.as_array().into_iter().flatten() {
                    let text = |k: &str, d: &str| t[k].as_str().unwrap_or(d).to_owned();
                    let Some(provider) = provider(&t["block_state_provider"], registry) else {
                        continue;
                    };
                    transforms.push(Transform {
                        provider,
                        disallowed_faces: t["disallowed_faces"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|f| f.as_str().map(str::to_owned))
                            .collect(),
                        sound: text("sound", "minecraft:empty"),
                        particle: text("particle", "none"),
                        loot: t["loot"].as_str().map(str::to_owned),
                        drop_strategy: text("drop_strategy", "from_middle"),
                        update_from_neighbors: t["update_from_neighbors"].as_bool().unwrap_or(true),
                        transform_type: text("transform_type", "single_block"),
                        consume_on_use: t["consume_on_use"].as_bool().unwrap_or(true),
                        damage: t["item_damage_per_use"].as_u64().unwrap_or(0) as u32,
                    });
                }
                transformers.insert(format!("minecraft:{stem}"), transforms);
            }
        }
        // 1.21.5 has no block_transformer data: AxeItem, HoeItem and ShovelItem keep
        // their tables in code.
        if transformers.is_empty() {
            transformers = vanilla_1215(registry);
        }
        Ok(Self { transformers })
    }

    /// `BlockTransformer.transformBlock` without the world writes: the first
    /// transform that allows the clicked face and provides a state, with its
    /// index.
    pub fn apply<'a>(
        &'a self,
        items: &Items,
        registry: &BlockRegistry,
        id: &str,
        face: &str,
        around: &dyn Around,
    ) -> Option<(usize, &'a Transform, BlockState)> {
        self.transformers
            .get(id)?
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.disallowed_faces.iter().any(|f| f == face))
            .find_map(|(i, t)| Some((i, t, t.provider.state(items, registry, around)?)))
    }

    /// `HoneycombItem.getWaxed`: the waxed twin of a copper block, found from
    /// the axe's wax-off transforms (`WAX_OFF_BY_BLOCK` is the inverse of
    /// `WAXABLES`).
    pub fn waxed(&self, registry: &BlockRegistry, old: &BlockState) -> Option<BlockState> {
        for transform in self.transformers.get("minecraft:axe")? {
            if transform.particle != "wax_off" {
                continue;
            }
            let Provider::Rules(rules) = &transform.provider else {
                continue;
            };
            for (predicate, then) in rules {
                if let (Predicate::Blocks(names), Provider::Copy(source)) = (predicate, then)
                    && let Provider::State(unwaxed) = &**source
                    && unwaxed.name == old.name
                    && let Some(waxed) = names.first()
                {
                    let target = registry
                        .default_state(waxed)
                        .and_then(|id| registry.state(id))?
                        .clone();
                    return with_properties_of(registry, target, old);
                }
            }
        }
        None
    }
}

/// The `(unwaxed, waxed)` pairs of `HoneycombItem.WAXABLES`, as block names: the
/// weathering chains of 1.21.5's `WeatheringCopper.NEXT_BY_BLOCK` with their waxed twins.
fn copper_stages() -> Vec<[String; 4]> {
    let mut chains = vec![[
        "copper_block".to_owned(),
        "exposed_copper".to_owned(),
        "weathered_copper".to_owned(),
        "oxidized_copper".to_owned(),
    ]];
    for base in [
        "cut_copper",
        "chiseled_copper",
        "cut_copper_slab",
        "cut_copper_stairs",
        "copper_door",
        "copper_trapdoor",
        "copper_grate",
        "copper_bulb",
    ] {
        chains.push([
            base.to_owned(),
            format!("exposed_{base}"),
            format!("weathered_{base}"),
            format!("oxidized_{base}"),
        ]);
    }
    chains
}

/// `AxeItem`, `HoeItem` and `ShovelItem`'s tables of 1.21.5 (`STRIPPABLES`,
/// `WeatheringCopper.getPrevious`, `HoneycombItem.WAX_OFF_BY_BLOCK`, `TILLABLES`,
/// `FLATTENABLES`) as the transforms 26.x reads from its `block_transformer` registry.
fn vanilla_1215(registry: &BlockRegistry) -> HashMap<String, Vec<Transform>> {
    let default = |name: &str| {
        registry
            .default_state(&format!("minecraft:{name}"))
            .and_then(|id| registry.state(id))
            .cloned()
    };
    let blocks = |names: &[&str]| {
        Predicate::Blocks(names.iter().map(|n| format!("minecraft:{n}")).collect())
    };
    let transform = |provider: Provider,
                     faces: &[&str],
                     sound: &str,
                     particle: &str,
                     loot: Option<&str>,
                     damage: u32| Transform {
        provider,
        disallowed_faces: faces.iter().map(|f| (*f).to_owned()).collect(),
        sound: sound.to_owned(),
        particle: particle.to_owned(),
        loot: loot.map(str::to_owned),
        drop_strategy: "from_middle".into(),
        update_from_neighbors: true,
        transform_type: "single_block".into(),
        consume_on_use: true,
        damage,
    };
    let air_above = |names: &[&str]| {
        Predicate::AllOf(vec![
            blocks(names),
            Predicate::BlocksAt {
                names: ["minecraft:air", "minecraft:cave_air", "minecraft:void_air"]
                    .map(str::to_owned)
                    .into(),
                offset: [0, 1, 0],
            },
        ])
    };
    let mut out = HashMap::new();
    // AxeItem.
    let mut strip = Vec::new();
    for wood in [
        "oak", "dark_oak", "pale_oak", "acacia", "cherry", "birch", "jungle", "spruce", "mangrove",
    ] {
        for kind in ["wood", "log"] {
            if let Some(stripped) = default(&format!("stripped_{wood}_{kind}")) {
                strip.push((
                    blocks(&[&format!("{wood}_{kind}")]),
                    Provider::Copy(Box::new(Provider::State(stripped))),
                ));
            }
        }
    }
    for (from, to) in [
        ("warped_stem", "stripped_warped_stem"),
        ("warped_hyphae", "stripped_warped_hyphae"),
        ("crimson_stem", "stripped_crimson_stem"),
        ("crimson_hyphae", "stripped_crimson_hyphae"),
        ("bamboo_block", "stripped_bamboo_block"),
    ] {
        if let Some(stripped) = default(to) {
            strip.push((
                blocks(&[from]),
                Provider::Copy(Box::new(Provider::State(stripped))),
            ));
        }
    }
    let mut scrape = Vec::new();
    let mut wax_off = Vec::new();
    for chain in copper_stages() {
        for stage in 1..4 {
            if let Some(previous) = default(&chain[stage - 1]) {
                scrape.push((
                    blocks(&[&chain[stage]]),
                    Provider::Copy(Box::new(Provider::State(previous))),
                ));
            }
        }
        for name in &chain {
            let waxed = if name == "copper_block" {
                "waxed_copper_block".to_owned()
            } else {
                format!("waxed_{name}")
            };
            if let Some(unwaxed) = default(name) {
                wax_off.push((
                    blocks(&[&waxed]),
                    Provider::Copy(Box::new(Provider::State(unwaxed))),
                ));
            }
        }
    }
    out.insert(
        "minecraft:axe".to_owned(),
        vec![
            transform(
                Provider::Rules(strip),
                &[],
                "minecraft:item.axe.strip",
                "none",
                None,
                1,
            ),
            transform(
                Provider::Rules(scrape),
                &[],
                "minecraft:item.axe.scrape",
                "scrape",
                None,
                1,
            ),
            transform(
                Provider::Rules(wax_off),
                &[],
                "minecraft:item.axe.wax_off",
                "wax_off",
                None,
                1,
            ),
        ],
    );
    // HoeItem.TILLABLES.
    let mut hoe = Vec::new();
    if let (Some(farmland), Some(dirt)) = (default("farmland"), default("dirt")) {
        hoe.push(transform(
            Provider::Rules(vec![
                (
                    air_above(&["grass_block", "dirt_path", "dirt"].map(|n| n)),
                    Provider::State(farmland),
                ),
                (air_above(&["coarse_dirt"]), Provider::State(dirt.clone())),
            ]),
            &["down"],
            "minecraft:item.hoe.till",
            "none",
            None,
            1,
        ));
        hoe.push(transform(
            Provider::Rules(vec![(blocks(&["rooted_dirt"]), Provider::State(dirt))]),
            &[],
            "minecraft:item.hoe.till",
            "none",
            Some("minecraft:till/rooted_dirt"),
            1,
        ));
    }
    out.insert("minecraft:hoe".to_owned(), hoe);
    // ShovelItem.FLATTENABLES.
    let mut shovel = Vec::new();
    if let Some(path) = default("dirt_path") {
        shovel.push(transform(
            Provider::Rules(vec![(
                air_above(&[
                    "grass_block",
                    "dirt",
                    "podzol",
                    "coarse_dirt",
                    "mycelium",
                    "rooted_dirt",
                ]),
                Provider::State(path),
            )]),
            &["down"],
            "minecraft:item.shovel.flatten",
            "none",
            None,
            1,
        ));
    }
    out.insert("minecraft:shovel".to_owned(), shovel);
    out
}

#[cfg(test)]
mod tests_1215 {
    use super::*;
    use horizon_items::items::Items;
    use horizon_world::chunk::BlockProperties;

    struct Spot(Vec<(&'static str, [i32; 3])>);
    impl Around for Spot {
        fn state(&self, offset: [i32; 3]) -> BlockState {
            let name = self
                .0
                .iter()
                .find(|(_, o)| *o == offset)
                .map_or("minecraft:air", |(n, _)| n);
            BlockState {
                name: name.to_owned(),
                properties: BlockProperties::new(),
            }
        }
    }

    /// 1.21.5 has no `block_transformer` data: the tools' tables are in code.
    #[test]
    fn axe_hoe_and_shovel_transform_as_1215s_items_do() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/horizon-client/1.21.5");
        if !root.join("items.json").exists() {
            return;
        }
        let (registry, _) = BlockRegistry::from_facts_json_with_flags(
            fs::File::open(root.join("facts.json")).unwrap(),
        )
        .unwrap();
        let facts = horizon_items::blocks::BlockFacts::load(&root, &registry).unwrap();
        let items = Items::load(
            &root,
            &registry,
            &facts,
            &horizon_world::loot::PackOverlay::NONE,
        )
        .unwrap();
        let tools = Transformers::load(&root, &registry).unwrap();
        let apply = |tool: &str, face: &str, around: Vec<(&'static str, [i32; 3])>| {
            tools
                .apply(&items, &registry, tool, face, &Spot(around))
                .map(|(_, _, state)| state.name)
        };
        let at = |n| vec![(n, [0, 0, 0])];
        assert_eq!(
            apply("minecraft:hoe", "up", at("minecraft:grass_block")).as_deref(),
            Some("minecraft:farmland")
        );
        assert_eq!(apply("minecraft:hoe", "down", at("minecraft:dirt")), None);
        assert_eq!(
            apply(
                "minecraft:hoe",
                "up",
                vec![
                    ("minecraft:dirt", [0, 0, 0]),
                    ("minecraft:stone", [0, 1, 0])
                ]
            ),
            None
        );
        assert_eq!(
            apply("minecraft:shovel", "up", at("minecraft:grass_block")).as_deref(),
            Some("minecraft:dirt_path")
        );
        assert_eq!(
            apply("minecraft:axe", "north", at("minecraft:oak_log")).as_deref(),
            Some("minecraft:stripped_oak_log")
        );
        assert_eq!(
            apply(
                "minecraft:axe",
                "north",
                at("minecraft:oxidized_cut_copper_stairs")
            )
            .as_deref(),
            Some("minecraft:weathered_cut_copper_stairs")
        );
        assert_eq!(
            apply("minecraft:axe", "north", at("minecraft:waxed_copper_block")).as_deref(),
            Some("minecraft:copper_block")
        );
        let old = registry
            .state(registry.default_state("minecraft:copper_block").unwrap())
            .unwrap()
            .clone();
        assert_eq!(
            tools.waxed(&registry, &old).map(|s| s.name).as_deref(),
            Some("minecraft:waxed_copper_block")
        );
    }
}
