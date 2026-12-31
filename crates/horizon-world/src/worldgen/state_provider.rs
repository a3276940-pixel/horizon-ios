//! Initial block-state providers, bound to immutable block and tag identities.
mod catalog;
mod noise;
pub use catalog::StateProviderCatalog;
pub(crate) mod properties;
use super::{
    DecodeError, Object,
    block_predicate::{BlockPredicate, PredicateBlockResolver},
    density::identifier,
    feature::FeatureWorld,
    optional,
    placement::{PlacementContext, PlacementQueryError},
    required,
    value_provider::IntProvider,
    weighted::WeightedList,
};
use crate::block_properties::{BlockPropertiesRegistry, BlockProperty, BoundBlockProperty};
use crate::registry::{BlockRegistry, BlockStateId, BlockStateJsonCodec};
use horizon_core::random::{InvalidBound, RandomSource};
use noise::NoiseProvider;
use properties::StateProperties;
use serde_json::value::RawValue;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, OnceLock},
};
const DIRECTIONS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
type Rotations = Arc<Vec<[BlockStateId; 6]>>;

pub struct StateProviderBindings<'r> {
    physical_properties: Option<[BoundBlockProperty; 4]>,
    biomes: Option<Arc<super::biome_predicate::BiomePredicateBindings>>,
    fluids: super::fluid_predicate::FluidPredicateBindings,
    codec: BlockStateJsonCodec<'r>,
    blocks: BTreeMap<String, BlockStateId>,
    tags: BTreeMap<String, Arc<Vec<BlockStateId>>>,
    registry: &'r BlockRegistry,
    rotations: OnceLock<Result<Rotations, String>>,
    integers: BTreeSet<(String, String)>,
    properties: OnceLock<Result<Arc<StateProperties>, String>>,
    predicate_states: OnceLock<BTreeMap<BlockStateId, Arc<BTreeSet<BlockStateId>>>>,
}
impl<'r> StateProviderBindings<'r> {
    pub fn registry(&self) -> &'r BlockRegistry {
        self.registry
    }
    pub fn with_block_properties(
        mut self,
        properties: &BlockPropertiesRegistry<'r>,
    ) -> Result<Self, DecodeError> {
        if !std::ptr::eq(self.registry, properties.registry()) {
            return Err(DecodeError::Field(
                "block properties use a different registry",
            ));
        }
        self.physical_properties = Some([
            properties.bind(BlockProperty::Solid),
            properties.bind(BlockProperty::Replaceable),
            properties.bind(BlockProperty::Liquid),
            properties.bind(BlockProperty::SolidRender),
        ]);
        Ok(self)
    }
    pub fn with_biomes(
        mut self,
        biomes: Arc<super::biome_predicate::BiomePredicateBindings>,
    ) -> Self {
        self.biomes = Some(biomes);
        self
    }

    pub fn with_fluid_tags(
        mut self,
        tags: &BTreeMap<String, Vec<String>>,
    ) -> Result<Self, DecodeError> {
        self.fluids = self.fluids.with_resolved_tags(tags)?;
        Ok(self)
    }
    /// Resolved tag lists preserve holder order, including an empty named set.
    pub fn new(
        registry: &'r BlockRegistry,
        integers: BTreeSet<(String, String)>,
        tags: &BTreeMap<String, Vec<String>>,
    ) -> Result<Self, DecodeError> {
        let codec = BlockStateJsonCodec::new(registry, integers.clone())
            .map_err(|e| DecodeError::Registry(e.to_string()))?;
        let mut blocks = BTreeMap::new();
        for index in 0..registry.len() {
            let name = &registry.state(BlockStateId(index as u32)).unwrap().name;
            blocks
                .entry(name.clone())
                .or_insert_with(|| registry.default_state(name).unwrap());
        }
        let mut bound_tags = BTreeMap::new();
        for (name, entries) in tags {
            if entries.len() > MAX_TAG_BLOCKS {
                return Err(DecodeError::Field("provider tag size"));
            }
            let values = entries
                .iter()
                .map(|name| {
                    blocks
                        .get(&identifier(name)?)
                        .copied()
                        .ok_or_else(|| DecodeError::Registry(format!("unknown block {name}")))
                })
                .collect::<Result<Vec<_>, _>>()?;
            if bound_tags
                .insert(super::tags::identifier(name)?, Arc::new(values))
                .is_some()
            {
                return Err(DecodeError::Field("duplicate provider block tag"));
            }
        }
        Ok(Self {
            codec,
            biomes: None,
            physical_properties: None,
            fluids: super::fluid_predicate::FluidPredicateBindings::new(registry)?,
            blocks,
            tags: bound_tags,
            registry,
            rotations: OnceLock::new(),
            integers,
            properties: OnceLock::new(),
            predicate_states: OnceLock::new(),
        })
    }
    fn state(&self, json: &str, full: bool) -> Result<BlockStateId, DecodeError> {
        self.codec
            .decode(json, full)
            .map_err(|e| DecodeError::Registry(e.to_string()))
    }
    pub(crate) fn state_1215(&self, json: &str) -> Result<BlockStateId, DecodeError> {
        let raw: Object = serde_json::from_str(json)
            .map_err(|_| DecodeError::Field("block state object"))?;
        let name = raw
            .get("Name")
            .ok_or(DecodeError::Field("block state Name"))?;
        let _: String = serde_json::from_str(name.get())
            .map_err(|_| DecodeError::Field("block state Name"))?;
        self.state(json, true)
    }
    fn rotations(&self) -> Result<Rotations, DecodeError> {
        self.rotations
            .get_or_init(|| rotation_table(self.registry))
            .clone()
            .map_err(DecodeError::Registry)
    }
    pub(crate) fn properties(&self) -> Result<Arc<StateProperties>, DecodeError> {
        self.properties
            .get_or_init(|| StateProperties::build(self.registry, &self.integers).map(Arc::new))
            .clone()
            .map_err(DecodeError::Registry)
    }
    fn block_set(&self, raw: &RawValue) -> Result<Arc<Vec<BlockStateId>>, DecodeError> {
        if let Ok(name) = serde_json::from_str::<String>(raw.get()) {
            if let Some(tag) = name.strip_prefix('#') {
                return self
                    .tags
                    .get(&super::tags::identifier(tag)?)
                    .cloned()
                    .ok_or_else(|| {
                        DecodeError::Registry(format!("unknown provider block tag {tag}"))
                    });
            }
            let state = self
                .blocks
                .get(&identifier(&name)?)
                .copied()
                .ok_or_else(|| DecodeError::Registry(format!("unknown block {name}")))?;
            return Ok(Arc::new(vec![state]));
        }
        let names: Vec<String> = serde_json::from_str(raw.get())?;
        if names.len() > 8192 {
            return Err(DecodeError::Field("provider block list size"));
        }
        Ok(Arc::new(
            names
                .iter()
                .map(|name| {
                    self.blocks
                        .get(&identifier(name)?)
                        .copied()
                        .ok_or_else(|| DecodeError::Registry(format!("unknown block {name}")))
                })
                .collect::<Result<Vec<_>, _>>()?,
        ))
    }
}
impl PredicateBlockResolver for StateProviderBindings<'_> {
    fn predicate_state(&self, json: &str) -> Result<BlockStateId, DecodeError> {
        self.state(json, false)
    }
    fn predicate_state_1215(&self, json: &str) -> Result<BlockStateId, DecodeError> {
        self.state_1215(json)
    }
    fn predicate_property(
        &self,
        property: BlockProperty,
    ) -> Result<BoundBlockProperty, DecodeError> {
        super::block_predicate::bound_property(self.physical_properties.as_ref(), property)
    }
    fn predicate_biome_set(
        &self,
        json: &str,
    ) -> Result<Arc<BTreeSet<super::biome::BiomeId>>, DecodeError> {
        self.biomes
            .as_ref()
            .ok_or(DecodeError::Field("predicate biome registry"))?
            .resolve(json)
    }

    fn predicate_fluid_set(
        &self,
        json: &str,
    ) -> Result<super::fluid_predicate::BoundFluidSet, DecodeError> {
        self.fluids.resolve(json)
    }
    fn predicate_block_set(&self, json: &str) -> Result<Arc<BTreeSet<BlockStateId>>, DecodeError> {
        let raw: Box<RawValue> = serde_json::from_str(json)?;
        let defaults = self.block_set(&raw)?;
        let states = self.predicate_states.get_or_init(|| {
            let mut states = BTreeMap::<BlockStateId, BTreeSet<BlockStateId>>::new();
            for id in 0..self.registry.len() {
                let id = BlockStateId(id as u32);
                let default = self.blocks[&self.registry.state(id).unwrap().name];
                states.entry(default).or_default().insert(id);
            }
            states
                .into_iter()
                .map(|(id, values)| (id, Arc::new(values)))
                .collect()
        });
        if defaults.len() == 1 {
            return Ok(states[&defaults[0]].clone());
        }
        Ok(Arc::new(
            defaults
                .iter()
                .flat_map(|id| states[id].iter().copied())
                .collect(),
        ))
    }
}
#[derive(Clone, Debug)]
pub struct BlockStateProvider(Node);
#[derive(Clone, Debug)]
enum Node {
    RuleBased {
        fallback: Option<Box<BlockStateProvider>>,
        rules: Vec<(BlockPredicate, BlockStateProvider)>,
    },
    Noise(Box<NoiseProvider>),
    Simple(BlockStateId),
    Weighted(WeightedList<BlockStateId>),
    RandomBlock(Arc<Vec<BlockStateId>>),
    Rotated {
        source: Box<BlockStateProvider>,
        direction: Option<usize>,
        rotations: Rotations,
    },
    CopyProperties(Box<BlockStateProvider>, Arc<StateProperties>),
    RandomizedInt {
        source: Box<BlockStateProvider>,
        property: String,
        values: IntProvider,
        properties: Arc<StateProperties>,
    },
}
#[derive(Debug)]
pub enum StateProviderError<E> {
    Random(InvalidBound),
    World(E),
    Query(PlacementQueryError),
    InvalidState,
    InvalidPropertyValue,
    EmptyNoiseSelection,
}
impl<E: std::fmt::Display> std::fmt::Display for StateProviderError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Random(e) => e.fmt(f),
            Self::World(e) => e.fmt(f),
            Self::Query(e) => e.fmt(f),
            Self::InvalidState => f.write_str("unregistered provider source state"),
            Self::InvalidPropertyValue => f.write_str("invalid randomized property value"),
            Self::EmptyNoiseSelection => f.write_str("empty dual-noise state selection"),
        }
    }
}
impl<E: std::error::Error + 'static> std::error::Error for StateProviderError<E> {}
impl<E> From<InvalidBound> for StateProviderError<E> {
    fn from(e: InvalidBound) -> Self {
        Self::Random(e)
    }
}
impl BlockStateProvider {
    /// Native DIRECT_CODEC is an exclusive choice: exactly one of a full state
    /// object and a typed provider must decode. Compact state strings are not
    /// direct providers; named provider holders are a separate registry layer.
    pub fn from_json(
        json: &str,
        bindings: &StateProviderBindings<'_>,
    ) -> Result<Self, DecodeError> {
        Self::decode(json, bindings, 0, &mut 65536, None)
    }
    fn decode_holder(
        json: &str,
        bindings: &StateProviderBindings<'_>,
        depth: usize,
        remaining: &mut usize,
        catalog: Option<&StateProviderCatalog>,
    ) -> Result<Self, DecodeError> {
        if depth > 128 || *remaining == 0 {
            return Err(DecodeError::Field(
                "state provider resource expansion limit",
            ));
        }
        if let Ok(name) = serde_json::from_str::<String>(json) {
            let name = identifier(&name)?;
            let resource = catalog
                .and_then(|c| c.lookup(&name))
                .ok_or_else(|| DecodeError::Registry(format!("unknown state provider {name}")))?;
            *remaining -= 1;
            Self::decode(resource, bindings, depth + 1, remaining, catalog)
        } else {
            Self::decode(json, bindings, depth, remaining, catalog)
        }
    }
    fn decode(
        json: &str,
        bindings: &StateProviderBindings<'_>,
        depth: usize,
        remaining: &mut usize,
        catalog: Option<&StateProviderCatalog>,
    ) -> Result<Self, DecodeError> {
        if depth > 128 || *remaining == 0 {
            return Err(DecodeError::Field("state provider depth"));
        }
        match (
            bindings.state(json, true),
            Self::decode_typed(json, bindings, depth, remaining, catalog),
        ) {
            (Ok(state), Err(_)) => Ok(Self(Node::Simple(state))),
            (Err(_), Ok(provider)) => Ok(provider),
            _ => Err(DecodeError::Field("exclusive state or provider")),
        }
    }
    fn decode_typed(
        json: &str,
        bindings: &StateProviderBindings<'_>,
        depth: usize,
        remaining: &mut usize,
        catalog: Option<&StateProviderCatalog>,
    ) -> Result<Self, DecodeError> {
        if depth > 128 || *remaining == 0 {
            return Err(DecodeError::Field("state provider depth"));
        }
        *remaining -= 1;
        let object: Object = serde_json::from_str(json)?;
        let kind = identifier(&serde_json::from_str::<String>(
            required(&object, "type")?.get(),
        )?)?;
        Ok(Self(match kind.as_str() {
            "minecraft:rule_based" => {
                let fallback = optional(&object, "fallback")
                    .map(|raw| {
                        Self::decode_holder(raw.get(), bindings, depth + 1, remaining, catalog)
                            .map(Box::new)
                    })
                    .transpose()?;
                let raw_rules: Vec<Box<RawValue>> =
                    serde_json::from_str(required(&object, "rules")?.get())?;
                if raw_rules.len() > 8192 {
                    return Err(DecodeError::Field("provider rule count"));
                }
                let mut rules = Vec::with_capacity(raw_rules.len());
                for raw in raw_rules {
                    if *remaining == 0 {
                        return Err(DecodeError::Field("provider node count"));
                    }
                    *remaining -= 1;
                    let rule: Object = serde_json::from_str(raw.get())?;
                    let predicate = BlockPredicate::decode_with_blocks(
                        required(&rule, "if_true")?.get(),
                        depth + 1,
                        remaining,
                        Some(bindings),
                    )?;
                    let provider = Self::decode_holder(
                        required(&rule, "then")?.get(),
                        bindings,
                        depth + 1,
                        remaining,
                        catalog,
                    )?;
                    rules.push((predicate, provider));
                }
                Node::RuleBased { fallback, rules }
            }
            "minecraft:noise" | "minecraft:noise_threshold" | "minecraft:dual_noise" => {
                Node::Noise(Box::new(NoiseProvider::decode(&object, bindings, &kind)?))
            }
            "minecraft:simple" => {
                Node::Simple(bindings.state(required(&object, "state")?.get(), false)?)
            }
            "minecraft:weighted" => {
                Node::Weighted(WeightedList::decode(required(&object, "entries")?, |v| {
                    bindings.state(v.get(), false)
                })?)
            }
            "minecraft:random_block" => {
                Node::RandomBlock(bindings.block_set(required(&object, "blocks")?)?)
            }
            "minecraft:rotated" => {
                let direction = optional(&object, "direction")
                    .map(|v| {
                        let name: String = serde_json::from_str(v.get())?;
                        DIRECTIONS
                            .iter()
                            .position(|v| *v == name)
                            .ok_or(DecodeError::Field("provider direction"))
                    })
                    .transpose()?;
                Node::Rotated {
                    source: Box::new(Self::decode_holder(
                        required(&object, "state")?.get(),
                        bindings,
                        depth + 1,
                        remaining,
                        catalog,
                    )?),
                    direction,
                    rotations: bindings.rotations()?,
                }
            }
            "minecraft:copy_properties" => Node::CopyProperties(
                Box::new(Self::decode_holder(
                    required(&object, "source")?.get(),
                    bindings,
                    depth + 1,
                    remaining,
                    catalog,
                )?),
                bindings.properties()?,
            ),
            "minecraft:randomized_int" => Node::RandomizedInt {
                source: Box::new(Self::decode_holder(
                    required(&object, "source")?.get(),
                    bindings,
                    depth + 1,
                    remaining,
                    catalog,
                )?),
                property: serde_json::from_str(required(&object, "property")?.get())?,
                values: IntProvider::decode(required(&object, "values")?, depth + 1, remaining)?,
                properties: bindings.properties()?,
            },
            _ => return Err(DecodeError::Field("block state provider type")),
        }))
    }
    fn raw_state_1215(
        value: &serde_json::Value,
        bindings: &StateProviderBindings<'_>,
    ) -> Result<BlockStateId, DecodeError> {
        let object = value
            .as_object()
            .ok_or(DecodeError::Field("block state object"))?;
        if !object.get("Name").is_some_and(serde_json::Value::is_string) {
            return Err(DecodeError::Field("block state Name"));
        }
        bindings
            .codec
            .decode(&value.to_string(), true)
            .map_err(|e| DecodeError::Registry(e.to_string()))
    }
    fn raw_int_1215(value: &serde_json::Value) -> Result<i32, DecodeError> {
        let raw: Box<RawValue> = RawValue::from_string(value.to_string())?;
        super::integer(&raw)
    }
    fn validate_raw_states(
        field: Option<&serde_json::Value>,
        bindings: &StateProviderBindings<'_>,
    ) -> Result<(), DecodeError> {
        let Some(value) = field else {
            return Ok(());
        };
        let Some(values) = value.as_array() else {
            return Ok(());
        };
        for value in values {
            Self::raw_state_1215(value, bindings)?;
        }
        Ok(())
    }
    fn validate_raw_state(
        field: Option<&serde_json::Value>,
        bindings: &StateProviderBindings<'_>,
    ) -> Result<(), DecodeError> {
        if let Some(value) = field {
            Self::raw_state_1215(value, bindings)?;
        }
        Ok(())
    }
    /// Strict 1.21.5 `BlockStateProvider.CODEC` (built-in dispatch on `type`,
    /// only the seven registered `*_state_provider` types, `Name` states).
    pub fn from_1215_json(
        json: &str,
        bindings: &StateProviderBindings<'_>,
    ) -> Result<Self, DecodeError> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        let object = value
            .as_object()
            .ok_or(DecodeError::Field("state provider object"))?;
        let raw_object: Object = serde_json::from_str(json)?;
        let kind_raw = object
            .get("type")
            .and_then(serde_json::Value::as_str)
            .ok_or(DecodeError::Field("state provider type"))?;
        let kind = identifier(kind_raw)?;
        Ok(Self(match kind.as_str() {
            "minecraft:simple_state_provider" => {
                let state = object
                    .get("state")
                    .ok_or(DecodeError::Field("simple state"))?;
                Node::Simple(Self::raw_state_1215(state, bindings)?)
            }
            "minecraft:weighted_state_provider" => {
                let entries_value = object
                    .get("entries")
                    .ok_or(DecodeError::Field("weighted entries"))?;
                let entries_array = entries_value
                    .as_array()
                    .ok_or(DecodeError::Field("weighted entries"))?;
                if entries_array.is_empty() {
                    return Err(DecodeError::Field("weighted entries"));
                }
                if entries_array.len() > 8192 {
                    return Err(DecodeError::Field("weighted list size"));
                }
                let mut entries = Vec::with_capacity(entries_array.len());
                for entry in entries_array {
                    let entry = entry
                        .as_object()
                        .ok_or(DecodeError::Field("weighted entry"))?;
                    let data = Self::raw_state_1215(
                        entry.get("data").ok_or(DecodeError::Field("weighted data"))?,
                        bindings,
                    )?;
                    let weight = Self::raw_int_1215(
                        entry
                            .get("weight")
                            .ok_or(DecodeError::Field("weight"))?,
                    )?;
                    if weight < 0 {
                        return Err(DecodeError::Field("weight"));
                    }
                    entries.push((data, weight));
                }
                Node::Weighted(WeightedList::new(entries)?)
            }
            "minecraft:noise_provider"
            | "minecraft:noise_threshold_provider"
            | "minecraft:dual_noise_provider" => {
                let prepared = match kind.as_str() {
                    "minecraft:noise_provider" => "minecraft:noise",
                    "minecraft:noise_threshold_provider" => "minecraft:noise_threshold",
                    _ => "minecraft:dual_noise",
                };
                match kind.as_str() {
                    "minecraft:noise_provider" => {
                        Self::validate_raw_states(object.get("states"), bindings)?;
                    }
                    "minecraft:noise_threshold_provider" => {
                        Self::validate_raw_state(object.get("default_state"), bindings)?;
                        Self::validate_raw_states(object.get("low_states"), bindings)?;
                        Self::validate_raw_states(object.get("high_states"), bindings)?;
                    }
                    _ => {
                        Self::validate_raw_states(object.get("states"), bindings)?;
                    }
                }
                // 1.21.5's NoiseParameters codec is firstOctave/amplitudes; the
                // shared decoder also accepts the legacy prepared 26.3 shape.
                for field in ["noise", "slow_noise"] {
                    if let Some(raw) = raw_object.get(field) {
                        let noise_object: Object = serde_json::from_str(raw.get())
                            .map_err(|_| DecodeError::Field("noise parameters"))?;
                        if !noise_object.contains_key("firstOctave")
                            || !noise_object.contains_key("amplitudes")
                        {
                            return Err(DecodeError::Field("noise parameters"));
                        }
                    }
                }
                Node::Noise(Box::new(NoiseProvider::decode(
                    &raw_object,
                    bindings,
                    prepared,
                )?))
            }
            "minecraft:rotated_block_provider" => {
                let state = Self::raw_state_1215(
                    object
                        .get("state")
                        .ok_or(DecodeError::Field("rotated state"))?,
                    bindings,
                )?;
                let name = bindings
                    .registry()
                    .state(state)
                    .ok_or(DecodeError::Field("rotated state"))?
                    .name
                    .clone();
                let default = bindings
                    .registry()
                    .default_state(&name)
                    .ok_or(DecodeError::Field("rotated block"))?;
                Node::Rotated {
                    source: Box::new(Self(Node::Simple(default))),
                    direction: None,
                    rotations: bindings.rotations()?,
                }
            }
            "minecraft:randomized_int_state_provider" => {
                let source_value = raw_object
                    .get("source")
                    .ok_or(DecodeError::Field("randomized source"))?;
                let source = Self::from_1215_json(source_value.get(), bindings)?;
                let property = object
                    .get("property")
                    .and_then(serde_json::Value::as_str)
                    .ok_or(DecodeError::Field("property"))?
                    .to_owned();
                let values_raw = raw_object
                    .get("values")
                    .ok_or(DecodeError::Field("values"))?;
                let values = IntProvider::decode(values_raw, 1, &mut 65536)?;
                Node::RandomizedInt {
                    source: Box::new(source),
                    property,
                    values,
                    properties: bindings.properties()?,
                }
            }
            _ => return Err(DecodeError::Field("1.21.5 block state provider type")),
        }))
    }
    /// Strict 1.21.5 `RuleBasedBlockStateProvider.CODEC`: a fallback provider
    /// and ordered rules, with no `type` field. Not a BlockStateProvider itself.
    pub fn rule_based_1215_json(
        json: &str,
        bindings: &StateProviderBindings<'_>,
    ) -> Result<Self, DecodeError> {
        let raw_object: Object = serde_json::from_str(json)?;
        let fallback = Self::from_1215_json(
            required(&raw_object, "fallback")?.get(),
            bindings,
        )?;
        let rules_raw = required(&raw_object, "rules")?;
        let rules_array: Vec<Box<RawValue>> = serde_json::from_str(rules_raw.get())?;
        if rules_array.len() > 8192 {
            return Err(DecodeError::Field("provider rule count"));
        }
        let mut rules = Vec::with_capacity(rules_array.len());
        let mut remaining = 65536usize;
        for rule_raw in rules_array {
            let rule: Object = serde_json::from_str(rule_raw.get())?;
            let predicate = BlockPredicate::decode_1215_with_blocks(
                required(&rule, "if_true")?.get(),
                0,
                &mut remaining,
                Some(bindings),
            )?;
            let provider =
                Self::from_1215_json(required(&rule, "then")?.get(), bindings)?;
            rules.push((predicate, provider));
        }
        Ok(Self(Node::RuleBased {
            fallback: Some(Box::new(fallback)),
            rules,
        }))
    }
    pub fn get_optional_state<W: FeatureWorld + PlacementContext>(
        &self,
        world: &mut W,
        random: &mut impl RandomSource,
        position: [i32; 3],
    ) -> Result<Option<BlockStateId>, StateProviderError<W::Error>> {
        Ok(match &self.0 {
            Node::RuleBased { fallback, rules } => {
                for (predicate, provider) in rules {
                    if predicate
                        .test(world, position)
                        .map_err(StateProviderError::Query)?
                    {
                        if let Some(state) = provider.get_optional_state(world, random, position)? {
                            return Ok(Some(state));
                        }
                    }
                }
                match fallback {
                    Some(provider) => provider.get_optional_state(world, random, position)?,
                    None => None,
                }
            }
            Node::Noise(provider) => Some(provider.sample(random, position)?),
            Node::Simple(state) => Some(*state),
            Node::Weighted(states) => Some(*states.sample(random)?),
            Node::RandomBlock(states) => {
                if states.is_empty() {
                    None
                } else {
                    Some(states[random.next_int_bound(states.len() as i32)? as usize])
                }
            }
            Node::Rotated {
                source,
                direction,
                rotations,
            } => {
                // Native orientation selection precedes the nested state draw. 1.21.5's
                // RotatedBlockProvider draws an axis (Axis.getRandom: X, Y, Z), 26.x a direction;
                // east, up and south carry those axes.
                let direction = match direction {
                    Some(value) => *value,
                    None => [5, 1, 3][random.next_int_bound(3)? as usize],
                };
                let state = source.get_state(world, random, position)?;
                Some(
                    rotations
                        .get(state.0 as usize)
                        .ok_or(StateProviderError::InvalidState)?[direction],
                )
            }
            Node::CopyProperties(source, properties) => {
                let target = source.get_state(world, random, position)?;
                let source = world.block(position).map_err(StateProviderError::World)?;
                Some(
                    properties
                        .copy(target, source)
                        .ok_or(StateProviderError::InvalidState)?,
                )
            }
            Node::RandomizedInt {
                source,
                property,
                values,
                properties,
            } => {
                let state = source.get_state(world, random, position)?;
                if properties
                    .has_integer(state, property)
                    .ok_or(StateProviderError::InvalidState)?
                {
                    let value = values.sample(random)?;
                    Some(
                        properties
                            .set_integer(state, property, value)
                            .ok_or(StateProviderError::InvalidPropertyValue)?,
                    )
                } else {
                    Some(state)
                }
            }
        })
    }
    pub fn get_state<W: FeatureWorld + PlacementContext>(
        &self,
        world: &mut W,
        random: &mut impl RandomSource,
        position: [i32; 3],
    ) -> Result<BlockStateId, StateProviderError<W::Error>> {
        match self.get_optional_state(world, random, position)? {
            Some(state) => Ok(state),
            None => world.block(position).map_err(StateProviderError::World),
        }
    }
}

/// Blocks a bound block tag may list (8,192 before content mods, vanilla's
/// tags fit well within it): content mods' blocks join the shared tags
/// (`mineable/pickaxe` takes every stone block of a pack).
pub(crate) const MAX_TAG_BLOCKS: usize = 1 << 20;

/// Bind the pinned registry's full-axis/full-facing/horizontal-facing property
/// families. A five-way facing or two-axis property is a different property and
/// is intentionally left unchanged. Unrelated properties retain their values.
fn rotation_table(registry: &BlockRegistry) -> Result<Rotations, String> {
    // 1.21.5 RotatedBlockProvider samples Direction.Axis (X, Y, Z) and tries
    // to set RotatedPillarBlock.AXIS on the block default state; it does not
    // rotate facing or horizontal-facing properties.
    let mut values = BTreeMap::<&str, BTreeSet<&str>>::new();
    for index in 0..registry.len() {
        let state = registry.state(BlockStateId(index as u32)).unwrap();
        if let Some(value) = state.properties.get("axis") {
            values
                .entry(state.name.as_str())
                .or_default()
                .insert(value.as_str());
        }
    }
    let axis: BTreeSet<&str> = ["x", "y", "z"].into_iter().collect();
    let mut result = Vec::with_capacity(registry.len());
    for index in 0..registry.len() {
        let id = BlockStateId(index as u32);
        let state = registry.state(id).unwrap();
        let full_axis = values.get(state.name.as_str()) == Some(&axis);
        let mut rotated = [id; 6];
        if !full_axis {
            result.push(rotated);
            continue;
        }
        for (direction, _) in DIRECTIONS.iter().enumerate() {
            let axis_value = ["y", "y", "z", "z", "x", "x"][direction];
            if state.properties.get("axis").map(String::as_str) == Some(axis_value) {
                continue;
            }
            let mut value = state.clone();
            value.properties.insert("axis".into(), axis_value.into());
            rotated[direction] = registry
                .id(&value)
                .ok_or_else(|| "incomplete rotation state registry".to_owned())?;
        }
        result.push(rotated);
    }
    Ok(Arc::new(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt::Tag;

    /// air, stone, oak_log axis x/y/z, furnace facing the four horizontal
    /// ways, observer facing all six with `powered` false then true, and a
    /// hopper's five-way facing.
    fn registry() -> BlockRegistry {
        let state = |id: &str, props: &[(&str, &str)]| {
            let mut entries = vec![("id", Tag::String(id.into()))];
            if !props.is_empty() {
                entries.push((
                    "properties",
                    Tag::compound(
                        props
                            .iter()
                            .map(|(k, v)| (*k, Tag::String((*v).into())))
                            .collect::<Vec<_>>(),
                    ),
                ));
            }
            Tag::compound(entries)
        };
        let mut states = vec![state("minecraft:air", &[]), state("minecraft:stone", &[])];
        for axis in ["x", "y", "z"] {
            states.push(state("minecraft:oak_log", &[("axis", axis)]));
        }
        for facing in ["north", "south", "west", "east"] {
            states.push(state("minecraft:furnace", &[("facing", facing)]));
        }
        for powered in ["false", "true"] {
            for facing in DIRECTIONS {
                states.push(state(
                    "minecraft:observer",
                    &[("facing", facing), ("powered", powered)],
                ));
            }
        }
        for facing in ["down", "north", "south", "west", "east"] {
            states.push(state("minecraft:hopper", &[("facing", facing)]));
        }
        BlockRegistry::from_nbt(&Tag::compound([
            ("DataVersion", Tag::Int(crate::DATA_VERSION)),
            ("states", Tag::List(states)),
            (
                "defaults",
                Tag::compound([
                    ("minecraft:air", Tag::Int(0)),
                    ("minecraft:stone", Tag::Int(1)),
                    ("minecraft:oak_log", Tag::Int(3)),
                    ("minecraft:furnace", Tag::Int(5)),
                    ("minecraft:observer", Tag::Int(9)),
                    ("minecraft:hopper", Tag::Int(21)),
                ]),
            ),
        ]))
        .unwrap()
    }

    /// Rotations follow the direction (down, up, north, south, west, east):
    /// a full axis turns, horizontal facing turns only for the four sides,
    /// full facing turns all six ways keeping its other properties, and a
    /// five-way facing or a block without these properties stays as it is.
    #[test]
    fn rotations_turn_axis_and_facing_families_only() {
        let registry = registry();
        let table = rotation_table(&registry).unwrap();
        let ids = |state: u32| table[state as usize].map(|id| id.0);
        assert_eq!(ids(1), [1; 6], "stone");
        assert_eq!(ids(3), [3, 3, 4, 4, 2, 2], "oak_log axis=y");
        assert_eq!(ids(2), [3, 3, 4, 4, 2, 2], "oak_log axis=x");
        assert_eq!(ids(6), [6; 6], "furnace keeps its default facing");
        assert_eq!(ids(16), [16; 6], "observer keeps its default facing");
        assert_eq!(ids(9), [9; 6], "observer keeps its default facing");
        assert_eq!(ids(22), [22; 6], "hopper facing=north");
    }
}
