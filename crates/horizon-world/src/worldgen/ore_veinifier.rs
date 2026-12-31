//! 1.21.5 `OreVeinifier`: copper and iron vein blocks evaluated per position
//! during the terrain noise fill.
use crate::{
    registry::{BlockRegistry, BlockStateId},
    worldgen::terrain::TerrainVeinifier,
};
use horizon_core::{
    density::{DensitySampler, SampleError, SamplerContext},
    position::BlockPos,
    random::{PositionalRandom, RandomSource},
};
use std::sync::Arc;

pub const VEININESS_THRESHOLD: f64 = 0.4000000059604645;
pub const EDGE_ROUNDOFF_BEGIN: f64 = 20.0;
pub const MAX_EDGE_ROUNDOFF: f64 = 0.2;
pub const VEIN_SOLIDNESS: f32 = 0.7;
pub const MIN_RICHNESS: f64 = 0.10000000149011612;
pub const MAX_RICHNESS: f64 = 0.30000001192092896;
pub const MAX_RICHNESS_THRESHOLD: f64 = 0.6000000238418579;
pub const CHANCE_OF_RAW_ORE_BLOCK: f32 = 0.02;
pub const SKIP_ORE_IF_GAP_NOISE_IS_BELOW: f64 = -0.30000001192092896;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VeinType {
    Copper,
    Iron,
}
impl VeinType {
    /// `VeinType.getFromToggle`: strictly positive toggles are copper; zero,
    /// negatives and NaN are iron (Java `dcmpl`/`ifle` keeps NaN on the false
    /// branch).
    pub fn from_toggle(toggle: f64) -> Self {
        if toggle > 0.0 {
            Self::Copper
        } else {
            Self::Iron
        }
    }
    /// Inclusive world-Y bounds.
    pub fn y_bounds(self) -> (i32, i32) {
        match self {
            Self::Copper => (0, 50),
            Self::Iron => (-60, -8),
        }
    }
}

/// Block states of the two vein types, resolved from the registry's defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VeinBlocks {
    pub copper_ore: BlockStateId,
    pub raw_copper_block: BlockStateId,
    pub granite: BlockStateId,
    pub deepslate_iron_ore: BlockStateId,
    pub raw_iron_block: BlockStateId,
    pub tuff: BlockStateId,
}
impl VeinBlocks {
    pub fn from_registry(registry: &BlockRegistry) -> Result<Self, String> {
        fn block(registry: &BlockRegistry, name: &str) -> Result<BlockStateId, String> {
            registry
                .default_state(name)
                .ok_or_else(|| format!("missing block {name}"))
        }
        Ok(Self {
            copper_ore: block(registry, "minecraft:copper_ore")?,
            raw_copper_block: block(registry, "minecraft:raw_copper_block")?,
            granite: block(registry, "minecraft:granite")?,
            deepslate_iron_ore: block(registry, "minecraft:deepslate_iron_ore")?,
            raw_iron_block: block(registry, "minecraft:raw_iron_block")?,
            tuff: block(registry, "minecraft:tuff")?,
        })
    }
    fn for_type(self, kind: VeinType) -> (BlockStateId, BlockStateId, BlockStateId) {
        match kind {
            VeinType::Copper => (self.copper_ore, self.raw_copper_block, self.granite),
            VeinType::Iron => (self.deepslate_iron_ore, self.raw_iron_block, self.tuff),
        }
    }
}

/// `Mth.inverseLerp`.
fn inverse_lerp(value: f64, start: f64, end: f64) -> f64 {
    (value - start) / (end - start)
}

/// `Mth.clampedLerp`.
fn clamped_lerp(start: f64, end: f64, delta: f64) -> f64 {
    if delta < 0.0 {
        start
    } else if delta > 1.0 {
        end
    } else {
        start + delta * (end - start)
    }
}

/// `Mth.clampedMap(value, oldMin, oldMax, newMin, newMax)`.
fn clamped_map(value: f64, old_min: f64, old_max: f64, new_min: f64, new_max: f64) -> f64 {
    clamped_lerp(new_min, new_max, inverse_lerp(value, old_min, old_max))
}

#[derive(Debug)]
pub struct OreVeinifier<P: PositionalRandom> {
    vein_toggle: Arc<dyn DensitySampler>,
    vein_ridged: Arc<dyn DensitySampler>,
    vein_gap: Arc<dyn DensitySampler>,
    random: P,
    blocks: VeinBlocks,
}

impl<P: PositionalRandom + Send + Sync> OreVeinifier<P> {
    pub fn new(
        vein_toggle: Arc<dyn DensitySampler>,
        vein_ridged: Arc<dyn DensitySampler>,
        vein_gap: Arc<dyn DensitySampler>,
        random: P,
        blocks: VeinBlocks,
    ) -> Self {
        Self {
            vein_toggle,
            vein_ridged,
            vein_gap,
            random,
            blocks,
        }
    }

    /// Evaluates `OreVeinifier.doOreVeinify` for one world position. Density
    /// samplers and positional random draws run in vanilla's exact order and
    /// only when every earlier check passed:
    ///
    /// 1. `vein_toggle` (always);
    /// 2. Y bounds and edge roundoff (no random source);
    /// 3. random `at(pos)` then draw #1 (`> 0.7f` rejects);
    /// 4. `vein_ridged` (`>= 0.0` rejects);
    /// 5. draw #2 (`< richness` gates the gap noise);
    /// 6. `vein_gap` (`> -0.3f` gates the raw-ore draw);
    /// 7. draw #3 (`< 0.02f` picks the raw block, else the ore block).
    pub fn vein_at(
        &self,
        context: &mut SamplerContext,
        position: [i32; 3],
    ) -> Result<Option<BlockStateId>, SampleError> {
        let toggle = self.vein_toggle.sample_value(context, position)?;
        let y = position[1];
        let kind = VeinType::from_toggle(toggle);
        let e = toggle.abs();
        let (min_y, max_y) = kind.y_bounds();
        let upper = max_y.wrapping_sub(y);
        let lower = y.wrapping_sub(min_y);
        if lower < 0 || upper < 0 {
            return Ok(None);
        }
        let edge = upper.min(lower);
        let roundoff = clamped_map(
            f64::from(edge),
            0.0,
            EDGE_ROUNDOFF_BEGIN,
            -MAX_EDGE_ROUNDOFF,
            0.0,
        );
        if e + roundoff < VEININESS_THRESHOLD {
            return Ok(None);
        }
        let mut rng = self.random.at(BlockPos::new(position[0], y, position[2]));
        if rng.next_float() > VEIN_SOLIDNESS {
            return Ok(None);
        }
        let ridged = self.vein_ridged.sample_value(context, position)?;
        if ridged >= 0.0 {
            return Ok(None);
        }
        let richness = clamped_map(
            e,
            VEININESS_THRESHOLD,
            MAX_RICHNESS_THRESHOLD,
            MIN_RICHNESS,
            MAX_RICHNESS,
        );
        let (ore_block, raw_block, filler_block) = self.blocks.for_type(kind);
        if f64::from(rng.next_float()) < richness {
            let gap = self.vein_gap.sample_value(context, position)?;
            if gap > SKIP_ORE_IF_GAP_NOISE_IS_BELOW {
                let raw = rng.next_float() < CHANCE_OF_RAW_ORE_BLOCK;
                return Ok(Some(if raw { raw_block } else { ore_block }));
            }
        }
        Ok(Some(filler_block))
    }
}

impl<P: PositionalRandom + Send + Sync> TerrainVeinifier for OreVeinifier<P> {
    fn vein(
        &self,
        context: &mut SamplerContext,
        position: [i32; 3],
    ) -> Result<Option<BlockStateId>, SampleError> {
        self.vein_at(context, position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt::Tag;
    use horizon_core::random::InvalidBound;
    use std::sync::Mutex;

    const TEST_BLOCKS: [&str; 7] = [
        "minecraft:air",
        "minecraft:copper_ore",
        "minecraft:raw_copper_block",
        "minecraft:granite",
        "minecraft:deepslate_iron_ore",
        "minecraft:raw_iron_block",
        "minecraft:tuff",
    ];
    const COPPER_ORE: BlockStateId = BlockStateId(1);
    const RAW_COPPER_BLOCK: BlockStateId = BlockStateId(2);
    const GRANITE: BlockStateId = BlockStateId(3);
    const DEEPSLATE_IRON_ORE: BlockStateId = BlockStateId(4);
    const RAW_IRON_BLOCK: BlockStateId = BlockStateId(5);
    const TUFF: BlockStateId = BlockStateId(6);

    fn registry(names: &[&str]) -> BlockRegistry {
        BlockRegistry::from_nbt(&Tag::compound([
            ("DataVersion", Tag::Int(crate::DATA_VERSION)),
            (
                "states",
                Tag::List(
                    names
                        .iter()
                        .map(|name| Tag::compound([("id", Tag::String((*name).into()))]))
                        .collect(),
                ),
            ),
            (
                "defaults",
                Tag::compound(
                    names
                        .iter()
                        .enumerate()
                        .map(|(index, name)| (*name, Tag::Int(index as i32))),
                ),
            ),
        ]))
        .unwrap()
    }

    fn test_blocks() -> VeinBlocks {
        VeinBlocks::from_registry(&registry(&TEST_BLOCKS)).unwrap()
    }

    #[derive(Clone, Debug, PartialEq)]
    enum Event {
        Sample(&'static str, [i32; 3]),
        At(BlockPos),
        Draw(f32),
    }

    #[derive(Clone, Debug, Default)]
    struct Trace(Arc<Mutex<Vec<Event>>>);
    impl Trace {
        fn record(&self, event: Event) {
            self.0.lock().unwrap().push(event);
        }
        fn events(&self) -> Vec<Event> {
            self.0.lock().unwrap().clone()
        }
    }

    #[derive(Debug)]
    struct ScriptedSampler {
        name: &'static str,
        value: f64,
        trace: Trace,
    }
    impl DensitySampler for ScriptedSampler {
        fn sample_value(
            &self,
            _context: &mut SamplerContext,
            position: [i32; 3],
        ) -> Result<f64, SampleError> {
            self.trace.record(Event::Sample(self.name, position));
            Ok(self.value)
        }
    }

    #[derive(Debug)]
    struct MockRngState {
        trace: Trace,
        script: Vec<f32>,
        next_draw: usize,
        at_calls: Vec<BlockPos>,
    }

    #[derive(Clone, Debug)]
    struct TestPositionalRandom {
        state: Arc<Mutex<MockRngState>>,
    }
    impl PositionalRandom for TestPositionalRandom {
        type Source = TestRandomSource;
        fn at(&self, position: BlockPos) -> Self::Source {
            let mut state = self.state.lock().unwrap();
            state.at_calls.push(position);
            state.trace.record(Event::At(position));
            TestRandomSource {
                state: self.state.clone(),
            }
        }
        fn from_seed(&self, _seed: i64) -> Self::Source {
            TestRandomSource {
                state: self.state.clone(),
            }
        }
        fn from_hash_of(&self, _name: &str) -> Self::Source {
            TestRandomSource {
                state: self.state.clone(),
            }
        }
        fn from_hash_of_utf16(&self, _name: &[u16]) -> Self::Source {
            TestRandomSource {
                state: self.state.clone(),
            }
        }
    }

    #[derive(Clone, Debug)]
    struct TestRandomSource {
        state: Arc<Mutex<MockRngState>>,
    }
    impl RandomSource for TestRandomSource {
        type Positional = TestPositionalRandom;
        fn set_seed(&mut self, _seed: i64) {}
        fn next_int(&mut self) -> i32 {
            0
        }
        fn next_int_bound(&mut self, _bound: i32) -> Result<i32, InvalidBound> {
            Ok(0)
        }
        fn next_long(&mut self) -> i64 {
            0
        }
        fn next_boolean(&mut self) -> bool {
            false
        }
        fn next_float(&mut self) -> f32 {
            let mut state = self.state.lock().unwrap();
            let index = state.next_draw;
            assert!(
                index < state.script.len(),
                "unexpected random draw #{}",
                index + 1
            );
            let value = state.script[index];
            state.next_draw += 1;
            state.trace.record(Event::Draw(value));
            value
        }
        fn next_double(&mut self) -> f64 {
            0.0
        }
        fn next_gaussian(&mut self) -> f64 {
            0.0
        }
        fn fork_positional(&mut self) -> Self::Positional {
            TestPositionalRandom {
                state: self.state.clone(),
            }
        }
        fn fork(&mut self) -> Self {
            self.clone()
        }
    }

    fn sampler(name: &'static str, value: f64, trace: &Trace) -> Arc<dyn DensitySampler> {
        Arc::new(ScriptedSampler {
            name,
            value,
            trace: trace.clone(),
        })
    }

    struct Harness {
        veinifier: OreVeinifier<TestPositionalRandom>,
        trace: Trace,
        state: Arc<Mutex<MockRngState>>,
        context: SamplerContext,
    }
    impl Harness {
        fn new(toggle: f64, ridged: f64, gap: f64, script: &[f32]) -> Self {
            let trace = Trace::default();
            let state = Arc::new(Mutex::new(MockRngState {
                trace: trace.clone(),
                script: script.to_vec(),
                next_draw: 0,
                at_calls: Vec::new(),
            }));
            let veinifier = OreVeinifier::new(
                sampler("toggle", toggle, &trace),
                sampler("ridged", ridged, &trace),
                sampler("gap", gap, &trace),
                TestPositionalRandom {
                    state: state.clone(),
                },
                test_blocks(),
            );
            Self {
                veinifier,
                trace,
                state,
                context: SamplerContext::sparse(),
            }
        }
        fn vein(&mut self, position: [i32; 3]) -> Result<Option<BlockStateId>, SampleError> {
            let Harness {
                veinifier, context, ..
            } = self;
            veinifier.vein_at(context, position)
        }
        fn events(&self) -> Vec<Event> {
            self.trace.events()
        }
        fn at_calls(&self) -> Vec<BlockPos> {
            self.state.lock().unwrap().at_calls.clone()
        }
        fn draws(&self) -> usize {
            self.events()
                .iter()
                .filter(|event| matches!(event, Event::Draw(_)))
                .count()
        }
    }

    fn pos(x: i32, y: i32, z: i32) -> [i32; 3] {
        [x, y, z]
    }

    #[test]
    fn constants_match_java_float_promotions() {
        assert_eq!(VEININESS_THRESHOLD, f64::from(0.4f32));
        assert_eq!(EDGE_ROUNDOFF_BEGIN, 20.0);
        assert_eq!(MAX_EDGE_ROUNDOFF, 0.2);
        assert_eq!(VEIN_SOLIDNESS, 0.7f32);
        assert_eq!(MIN_RICHNESS, f64::from(0.1f32));
        assert_eq!(MAX_RICHNESS, f64::from(0.3f32));
        assert_eq!(MAX_RICHNESS_THRESHOLD, f64::from(0.6f32));
        assert_eq!(CHANCE_OF_RAW_ORE_BLOCK, 0.02f32);
        assert_eq!(SKIP_ORE_IF_GAP_NOISE_IS_BELOW, f64::from(-0.3f32));
    }

    #[test]
    fn vein_type_selection_and_bounds() {
        assert_eq!(VeinType::from_toggle(1.0), VeinType::Copper);
        assert_eq!(VeinType::from_toggle(f64::MIN_POSITIVE), VeinType::Copper);
        assert_eq!(VeinType::from_toggle(0.0), VeinType::Iron);
        assert_eq!(VeinType::from_toggle(-0.0), VeinType::Iron);
        assert_eq!(VeinType::from_toggle(-1.0), VeinType::Iron);
        assert_eq!(VeinType::from_toggle(f64::NAN), VeinType::Iron);
        assert_eq!(VeinType::from_toggle(f64::NEG_INFINITY), VeinType::Iron);
        assert_eq!(VeinType::Copper.y_bounds(), (0, 50));
        assert_eq!(VeinType::Iron.y_bounds(), (-60, -8));
    }

    #[test]
    fn clamped_map_matches_mth() {
        assert_eq!(clamped_map(0.0, 0.0, 20.0, -0.2, 0.0), -0.2);
        assert_eq!(clamped_map(-1.0, 0.0, 20.0, -0.2, 0.0), -0.2);
        assert_eq!(clamped_map(10.0, 0.0, 20.0, -0.2, 0.0), -0.1);
        assert_eq!(clamped_map(20.0, 0.0, 20.0, -0.2, 0.0), 0.0);
        assert_eq!(clamped_map(100.0, 0.0, 20.0, -0.2, 0.0), 0.0);
        assert_eq!(
            clamped_map(
                VEININESS_THRESHOLD,
                VEININESS_THRESHOLD,
                MAX_RICHNESS_THRESHOLD,
                MIN_RICHNESS,
                MAX_RICHNESS,
            ),
            MIN_RICHNESS
        );
        assert_eq!(
            clamped_map(
                MAX_RICHNESS_THRESHOLD,
                VEININESS_THRESHOLD,
                MAX_RICHNESS_THRESHOLD,
                MIN_RICHNESS,
                MAX_RICHNESS,
            ),
            MAX_RICHNESS
        );
        assert_eq!(
            clamped_map(
                VEININESS_THRESHOLD - 1.0,
                VEININESS_THRESHOLD,
                MAX_RICHNESS_THRESHOLD,
                MIN_RICHNESS,
                MAX_RICHNESS,
            ),
            MIN_RICHNESS
        );
        assert!(clamped_map(f64::NAN, 0.0, 20.0, -0.2, 0.0).is_nan());
    }

    #[test]
    fn vein_blocks_map_registry_and_report_missing_block() {
        let blocks = test_blocks();
        assert_eq!(blocks.copper_ore, COPPER_ORE);
        assert_eq!(blocks.raw_copper_block, RAW_COPPER_BLOCK);
        assert_eq!(blocks.granite, GRANITE);
        assert_eq!(blocks.deepslate_iron_ore, DEEPSLATE_IRON_ORE);
        assert_eq!(blocks.raw_iron_block, RAW_IRON_BLOCK);
        assert_eq!(blocks.tuff, TUFF);
        let without_tuff: Vec<&str> = TEST_BLOCKS
            .iter()
            .copied()
            .filter(|&name| name != "minecraft:tuff")
            .collect();
        assert_eq!(
            VeinBlocks::from_registry(&registry(&without_tuff)).unwrap_err(),
            "missing block minecraft:tuff"
        );
        assert_eq!(
            VeinBlocks::from_registry(&registry(&["minecraft:air"])).unwrap_err(),
            "missing block minecraft:copper_ore"
        );
    }

    #[test]
    fn early_rejections_draw_no_randomness() {
        // Iron: bounds -60..=-8. Copper: bounds 0..=50.
        for (toggle, y) in [(-1.0, -61), (-1.0, -7), (1.0, -1), (1.0, 51)] {
            let position = pos(4, y, 9);
            let mut h = Harness::new(toggle, -1.0, 0.0, &[]);
            assert_eq!(h.vein(position).unwrap(), None);
            assert_eq!(h.events(), vec![Event::Sample("toggle", position)]);
            assert!(h.at_calls().is_empty());
            assert_eq!(h.draws(), 0);
        }
        // |toggle| + roundoff < VEININESS_THRESHOLD rejects before the random
        // source is created: no `at` and no draws.
        for (toggle, y) in [(0.2, 10), (0.4, 0), (0.4, 10)] {
            let position = pos(4, y, 9);
            let mut h = Harness::new(toggle, -1.0, 0.0, &[]);
            assert_eq!(h.vein(position).unwrap(), None);
            assert_eq!(h.events(), vec![Event::Sample("toggle", position)]);
            assert!(h.at_calls().is_empty());
            assert_eq!(h.draws(), 0);
        }
    }

    #[test]
    fn inclusive_y_bounds_are_evaluated() {
        for y in [-60, -8] {
            let position = pos(4, y, 9);
            let mut h = Harness::new(-1.0, -1.0, 0.0, &[0.5, 0.1, 0.0]);
            assert_eq!(h.vein(position).unwrap(), Some(RAW_IRON_BLOCK));
            assert_eq!(h.draws(), 3);
            assert_eq!(
                h.events(),
                vec![
                    Event::Sample("toggle", position),
                    Event::At(BlockPos::new(4, y, 9)),
                    Event::Draw(0.5),
                    Event::Sample("ridged", position),
                    Event::Draw(0.1),
                    Event::Sample("gap", position),
                    Event::Draw(0.0),
                ]
            );
        }
        for y in [0, 50] {
            let position = pos(4, y, 9);
            let mut h = Harness::new(0.7, -1.0, 0.0, &[0.5, 0.1, 0.0]);
            assert_eq!(h.vein(position).unwrap(), Some(RAW_COPPER_BLOCK));
            assert_eq!(h.draws(), 3);
        }
    }

    #[test]
    fn threshold_edges_pass() {
        // Copper y=20 has edge 20, where clampedMap reaches 0.0 roundoff.
        // 0.4f32 promoted equals VEININESS_THRESHOLD exactly, so `<` does not reject.
        let position = pos(1, 20, 2);
        let mut h = Harness::new(f64::from(0.4f32), -1.0, 0.0, &[0.9]);
        assert_eq!(h.vein(position).unwrap(), None);
        assert_eq!(
            h.events(),
            vec![
                Event::Sample("toggle", position),
                Event::At(BlockPos::new(1, 20, 2)),
                Event::Draw(0.9),
            ]
        );
        // At edge 0 the roundoff is -0.2; 0.6f32 promoted still clears the threshold.
        let position = pos(1, 0, 2);
        let mut h = Harness::new(f64::from(0.6f32), -1.0, 0.0, &[0.9]);
        assert_eq!(h.vein(position).unwrap(), None);
        assert_eq!(
            h.events(),
            vec![
                Event::Sample("toggle", position),
                Event::At(BlockPos::new(1, 0, 2)),
                Event::Draw(0.9),
            ]
        );
    }

    #[test]
    fn nan_toggle_uses_iron_filler_after_two_draws() {
        assert_eq!(VeinType::from_toggle(f64::NAN), VeinType::Iron);
        let position = pos(1, -20, 3);
        let mut h = Harness::new(f64::NAN, -1.0, 0.0, &[0.0, 0.9]);
        assert_eq!(h.vein(position).unwrap(), Some(TUFF));
        assert_eq!(
            h.events(),
            vec![
                Event::Sample("toggle", position),
                Event::At(BlockPos::new(1, -20, 3)),
                Event::Draw(0.0),
                Event::Sample("ridged", position),
                Event::Draw(0.9),
            ]
        );
        assert_eq!(h.draws(), 2);
    }

    #[test]
    fn first_draw_above_solidness_rejects_before_ridged() {
        let position = pos(1, 10, 3);
        let mut h = Harness::new(0.8, -1.0, 0.0, &[0.71]);
        assert_eq!(h.vein(position).unwrap(), None);
        assert_eq!(
            h.events(),
            vec![
                Event::Sample("toggle", position),
                Event::At(BlockPos::new(1, 10, 3)),
                Event::Draw(0.71),
            ]
        );
        assert_eq!(h.draws(), 1);
    }

    #[test]
    fn first_draw_equal_to_solidness_passes() {
        let position = pos(1, 10, 3);
        let mut h = Harness::new(0.8, 0.0, 0.0, &[VEIN_SOLIDNESS]);
        assert_eq!(h.vein(position).unwrap(), None);
        assert_eq!(
            h.events(),
            vec![
                Event::Sample("toggle", position),
                Event::At(BlockPos::new(1, 10, 3)),
                Event::Draw(VEIN_SOLIDNESS),
                Event::Sample("ridged", position),
            ]
        );
        assert_eq!(h.draws(), 1);
    }

    #[test]
    fn ridged_nonnegative_rejects_after_first_draw() {
        for ridged in [0.0, 1.0] {
            let position = pos(1, 10, 3);
            let mut h = Harness::new(0.8, ridged, -1.0, &[0.5]);
            assert_eq!(h.vein(position).unwrap(), None);
            assert_eq!(
                h.events(),
                vec![
                    Event::Sample("toggle", position),
                    Event::At(BlockPos::new(1, 10, 3)),
                    Event::Draw(0.5),
                    Event::Sample("ridged", position),
                ],
                "ridged {ridged}"
            );
            assert_eq!(h.draws(), 1);
        }
    }

    #[test]
    fn nan_ridged_continues_to_richness() {
        let position = pos(1, 10, 3);
        let mut h = Harness::new(0.8, f64::NAN, 0.0, &[0.5, 0.1, 0.03]);
        assert_eq!(h.vein(position).unwrap(), Some(COPPER_ORE));
        assert_eq!(h.draws(), 3);
    }

    #[test]
    fn second_draw_at_or_above_richness_gives_filler_without_gap() {
        let position = pos(1, 10, 3);
        // toggle 0.8 clamps richness to MAX_RICHNESS (0.3f32 promoted).
        for draw2 in [0.3f32, 0.9f32] {
            let mut h = Harness::new(0.8, -1.0, -1.0, &[0.5, draw2]);
            assert_eq!(h.vein(position).unwrap(), Some(GRANITE), "draw2 {draw2}");
            assert_eq!(
                h.events(),
                vec![
                    Event::Sample("toggle", position),
                    Event::At(BlockPos::new(1, 10, 3)),
                    Event::Draw(0.5),
                    Event::Sample("ridged", position),
                    Event::Draw(draw2),
                ]
            );
            assert_eq!(h.draws(), 2);
        }
    }

    #[test]
    fn gap_at_or_below_skip_threshold_gives_filler_without_third_draw() {
        let position = pos(1, 10, 3);
        for gap in [SKIP_ORE_IF_GAP_NOISE_IS_BELOW, -0.5] {
            let mut h = Harness::new(0.8, -1.0, gap, &[0.5, 0.2]);
            assert_eq!(h.vein(position).unwrap(), Some(GRANITE), "gap {gap}");
            assert_eq!(
                h.events(),
                vec![
                    Event::Sample("toggle", position),
                    Event::At(BlockPos::new(1, 10, 3)),
                    Event::Draw(0.5),
                    Event::Sample("ridged", position),
                    Event::Draw(0.2),
                    Event::Sample("gap", position),
                ],
                "gap {gap}"
            );
            assert_eq!(h.draws(), 2);
        }
    }

    #[test]
    fn full_evaluation_order_and_copper_iron_selection() {
        let position = pos(1, 10, 3);
        let mut h = Harness::new(1.0, -1.0, 0.5, &[0.5, 0.1, 0.01]);
        assert_eq!(h.vein(position).unwrap(), Some(RAW_COPPER_BLOCK));
        assert_eq!(
            h.events(),
            vec![
                Event::Sample("toggle", position),
                Event::At(BlockPos::new(1, 10, 3)),
                Event::Draw(0.5),
                Event::Sample("ridged", position),
                Event::Draw(0.1),
                Event::Sample("gap", position),
                Event::Draw(0.01),
            ]
        );
        for (draw3, expected) in [
            (0.0f32, RAW_COPPER_BLOCK),
            (0.019f32, RAW_COPPER_BLOCK),
            (0.02f32, COPPER_ORE),
            (0.5f32, COPPER_ORE),
        ] {
            let mut h = Harness::new(1.0, -1.0, 0.0, &[0.5, 0.1, draw3]);
            assert_eq!(h.vein(position).unwrap(), Some(expected), "copper draw3 {draw3}");
            assert_eq!(h.draws(), 3);
        }
        let iron_position = pos(2, -20, 4);
        for (draw3, expected) in [
            (0.0f32, RAW_IRON_BLOCK),
            (0.019f32, RAW_IRON_BLOCK),
            (0.02f32, DEEPSLATE_IRON_ORE),
            (0.5f32, DEEPSLATE_IRON_ORE),
        ] {
            let mut h = Harness::new(-1.0, -1.0, 0.0, &[0.5, 0.1, draw3]);
            assert_eq!(h.vein(iron_position).unwrap(), Some(expected), "iron draw3 {draw3}");
            assert_eq!(h.draws(), 3);
        }
    }

    #[test]
    fn terrain_veinifier_trait_delegates_to_vein_at() {
        let position = pos(1, 10, 3);
        let mut h = Harness::new(1.0, -1.0, 0.0, &[0.5, 0.1, 0.0]);
        let result = {
            let Harness {
                veinifier, context, ..
            } = &mut h;
            let veinifier: &OreVeinifier<TestPositionalRandom> = veinifier;
            TerrainVeinifier::vein(veinifier, context, position).unwrap()
        };
        assert_eq!(result, Some(RAW_COPPER_BLOCK));
        assert_eq!(h.draws(), 3);
    }

    #[test]
    fn sampler_errors_propagate() {
        #[derive(Debug)]
        struct FailingSampler;
        impl DensitySampler for FailingSampler {
            fn sample_value(
                &self,
                _context: &mut SamplerContext,
                _position: [i32; 3],
            ) -> Result<f64, SampleError> {
                Err(SampleError::ZeroGradientPeriod)
            }
        }
        let state = Arc::new(Mutex::new(MockRngState {
            trace: Trace::default(),
            script: Vec::new(),
            next_draw: 0,
            at_calls: Vec::new(),
        }));
        let veinifier = OreVeinifier::new(
            Arc::new(FailingSampler),
            Arc::new(FailingSampler),
            Arc::new(FailingSampler),
            TestPositionalRandom {
                state: state.clone(),
            },
            test_blocks(),
        );
        let mut context = SamplerContext::sparse();
        assert_eq!(
            veinifier
                .vein_at(&mut context, pos(1, 10, 3))
                .unwrap_err(),
            SampleError::ZeroGradientPeriod
        );
        let state = state.lock().unwrap();
        assert!(state.at_calls.is_empty());
        assert_eq!(state.next_draw, 0);
    }
}
