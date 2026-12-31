//! Native suffocation predicates bound to a registry and a resolved block-tag set.
use crate::{
    block_collision::{BlockCollisionRegistry, CollisionQueryError, DynamicCollisionWorld},
    compression::invalid,
    registry::BlockStateId,
};
use horizon_core::geometry::{ShapeOp, VoxelShape};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io,
    sync::Arc,
};

#[derive(Clone, Copy, Debug)]
pub enum SuffocationDefinition {
    TaggedFullCollision,
    /// 1.21.5 has no `causes_suffocation` block tag: the default predicate is
    /// `blocksMotion() && isCollisionShapeFullBlock()` (with the explicit
    /// exceptions bound around it).
    DefaultFullCollision,
    Always,
    Never,
    NotExtendedPiston,
    ClosedShulker,
}
#[derive(Clone, Copy, Debug)]
enum Rule {
    Constant(bool),
    DynamicFull,
    Shulker,
}

pub struct SuffocationRegistry<'r> {
    collisions: Arc<BlockCollisionRegistry<'r>>,
    rules: Vec<Rule>,
}
impl<'r> SuffocationRegistry<'r> {
    pub fn collisions(&self) -> &BlockCollisionRegistry<'r> {
        &self.collisions
    }

    /// Rebind after the causes_suffocation tag changes. Definition keys and tag
    /// members are canonical block identifiers from the same pinned registry.
    pub fn new(
        collisions: Arc<BlockCollisionRegistry<'r>>,
        definitions: &BTreeMap<String, SuffocationDefinition>,
        causes_suffocation: &BTreeSet<String>,
    ) -> io::Result<Self> {
        Self::with_blocks_motion(collisions, definitions, causes_suffocation, None)
    }
    /// 1.21.5's default suffocation predicate is `blocksMotion() &&
    /// isCollisionShapeFullBlock()`; `blocks_motion` supplies the exact states
    /// where that legacy-solid test passes. `None` keeps the legacy full-shape
    /// fallback for callers without motion facts.
    pub fn with_blocks_motion(
        collisions: Arc<BlockCollisionRegistry<'r>>,
        definitions: &BTreeMap<String, SuffocationDefinition>,
        causes_suffocation: &BTreeSet<String>,
        blocks_motion: Option<&BTreeSet<BlockStateId>>,
    ) -> io::Result<Self> {
        let registry = collisions.registry();
        if definitions
            .keys()
            .chain(causes_suffocation)
            .any(|name| registry.default_state(name).is_none())
        {
            return Err(invalid("unknown suffocation definition or tag member"));
        }
        let mut full_shapes = HashMap::new();
        let mut rules = Vec::with_capacity(registry.len());
        for index in 0..registry.len() {
            let id = BlockStateId(index as u32);
            let state = registry.state(id).unwrap();
            let definition = definitions
                .get(&state.name)
                .ok_or_else(|| invalid("missing suffocation definition"))?;
            let rule = match definition {
                SuffocationDefinition::Always => Rule::Constant(true),
                SuffocationDefinition::Never => Rule::Constant(false),
                SuffocationDefinition::NotExtendedPiston => {
                    Rule::Constant(match state.properties.get("extended").map(String::as_str) {
                        Some("false") => true,
                        Some("true") => false,
                        _ => return Err(invalid("invalid piston suffocation property")),
                    })
                }
                SuffocationDefinition::ClosedShulker => Rule::Shulker,
                SuffocationDefinition::TaggedFullCollision
                | SuffocationDefinition::DefaultFullCollision => {
                    let tagged_excluded = matches!(
                        *definition,
                        SuffocationDefinition::TaggedFullCollision
                    ) && !causes_suffocation.is_empty()
                        && !causes_suffocation.contains(&state.name);
                    let motion_excluded = matches!(
                        *definition,
                        SuffocationDefinition::DefaultFullCollision
                    ) && blocks_motion.is_some_and(|motion| !motion.contains(&id));
                    if tagged_excluded || motion_excluded {
                        Rule::Constant(false)
                    } else if let Some(shape) = collisions.cached_shapes().cached_shape(id)? {
                        let identity = std::ptr::from_ref(shape);
                        let full = if let Some(full) = full_shapes.get(&identity) {
                            *full
                        } else {
                            let full = !shape
                                .join_is_not_empty(&VoxelShape::block(), ShapeOp::XOR)
                                .map_err(|e| invalid(e.to_string()))?;
                            full_shapes.insert(identity, full);
                            full
                        };
                        Rule::Constant(full)
                    } else {
                        Rule::DynamicFull
                    }
                }
            };
            rules.push(rule);
        }
        Ok(Self { collisions, rules })
    }

    pub fn is_suffocating<W: DynamicCollisionWorld>(
        &self,
        world: &mut W,
        state: BlockStateId,
        position: [i32; 3],
    ) -> Result<bool, CollisionQueryError<W::Error>> {
        let rule = self.rules.get(state.0 as usize).ok_or_else(|| {
            CollisionQueryError::Data(invalid("suffocation state outside registry"))
        })?;
        match rule {
            Rule::Constant(value) => Ok(*value),
            Rule::Shulker => world
                .shulker_is_closed(position)
                .map(|closed| closed != Some(false))
                .map_err(CollisionQueryError::Context),
            Rule::DynamicFull => self
                .collisions
                .collision_shape(world, state, position)?
                .join_is_not_empty(&VoxelShape::block(), ShapeOp::XOR)
                .map(|different| !different)
                .map_err(|error| CollisionQueryError::Data(invalid(error.to_string()))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SuffocationDefinition, SuffocationRegistry};
    use crate::{
        DATA_VERSION,
        block_collision::{
            BlockCollisionRegistry, DynamicCollisionWorld, ShulkerCollisionState,
        },
        collision::CachedCollisionRegistry,
        dynamic_support::DynamicSupportWorld,
        nbt::Tag,
        registry::{BlockRegistry, BlockStateId},
    };
    use horizon_core::geometry::VoxelShape;
    use std::{
        collections::{BTreeMap, BTreeSet},
        io,
        sync::Arc,
    };

    struct TestWorld;
    impl DynamicSupportWorld for TestWorld {
        type Error = io::Error;
        fn shulker_is_closed(&mut self, _: [i32; 3]) -> io::Result<Option<bool>> {
            Ok(None)
        }
        fn moving_piston_shape(
            &mut self,
            _: [i32; 3],
        ) -> io::Result<Option<VoxelShape>> {
            Ok(None)
        }
    }
    impl DynamicCollisionWorld for TestWorld {
        fn shulker_collision_state(
            &mut self,
            _: [i32; 3],
        ) -> io::Result<Option<ShulkerCollisionState>> {
            Ok(None)
        }
    }

    fn fixture() -> (Tag, Tag) {
        let states = vec![
            Tag::String("minecraft:air".into()),
            Tag::String("minecraft:stone".into()),
        ];
        let registry = Tag::compound([
            ("DataVersion", Tag::Int(DATA_VERSION)),
            ("states", Tag::List(states.clone())),
            (
                "defaults",
                Tag::compound([
                    ("minecraft:air", Tag::Int(0)),
                    ("minecraft:stone", Tag::Int(1)),
                ]),
            ),
        ]);
        let empty = Tag::compound([
            ("x", Tag::LongArray(vec![0])),
            ("y", Tag::LongArray(vec![0])),
            ("z", Tag::LongArray(vec![0])),
            ("occupied", Tag::ByteArray(vec![])),
            ("cube", Tag::Byte(0)),
            ("cube_axes", Tag::Byte(0)),
            ("discrete_min", Tag::IntArray(vec![0; 3])),
            ("discrete_max", Tag::IntArray(vec![0; 3])),
        ]);
        let coords = Tag::LongArray(vec![0, 1.0f64.to_bits() as i64]);
        let block = Tag::compound([
            ("x", coords.clone()),
            ("y", coords.clone()),
            ("z", coords),
            ("occupied", Tag::ByteArray(vec![1])),
            ("cube", Tag::Byte(1)),
            ("cube_axes", Tag::Byte(7)),
            ("discrete_min", Tag::IntArray(vec![0; 3])),
            ("discrete_max", Tag::IntArray(vec![1; 3])),
        ]);
        let collision = Tag::compound([
            ("DataVersion", Tag::Int(DATA_VERSION)),
            ("states", Tag::List(states)),
            ("shapes", Tag::List(vec![empty, block])),
            ("cached_shapes", Tag::IntArray(vec![0, 1])),
        ]);
        (registry, collision)
    }

    /// 1.21.5 has no `causes_suffocation` tag: its default full-collision
    /// predicate suffocates stone without tag membership, while an explicit
    /// `TaggedFullCollision` binding keeps the 26.x tag rule.
    #[test]
    fn default_full_collision_needs_no_causes_suffocation_tag() {
        let (registry_tag, collision_tag) = fixture();
        let registry = BlockRegistry::from_nbt(&registry_tag).unwrap();
        let cached =
            Arc::new(CachedCollisionRegistry::from_nbt(&collision_tag, &registry).unwrap());
        let collisions = Arc::new(BlockCollisionRegistry::new(cached).unwrap());
        let definitions = |rule| {
            [
                ("minecraft:air".to_owned(), SuffocationDefinition::Never),
                ("minecraft:stone".to_owned(), rule),
            ]
            .into_iter()
            .collect::<BTreeMap<_, _>>()
        };
        let stone = registry.default_state("minecraft:stone").unwrap();
        let air = registry.default_state("minecraft:air").unwrap();
        let mut world = TestWorld;
        let empty = BTreeSet::new();
        let default = SuffocationRegistry::new(
            collisions.clone(),
            &definitions(SuffocationDefinition::DefaultFullCollision),
            &empty,
        )
        .unwrap();
        assert!(default.is_suffocating(&mut world, stone, [0, 0, 0]).unwrap());
        assert!(!default.is_suffocating(&mut world, air, [0, 0, 0]).unwrap());
        let tagged = SuffocationRegistry::new(
            collisions.clone(),
            &definitions(SuffocationDefinition::TaggedFullCollision),
            &empty,
        )
        .unwrap();
        assert!(
            tagged.is_suffocating(&mut world, stone, [0, 0, 0]).unwrap(),
            "an absent/empty tag uses the 1.21.5 default"
        );
        let motion_blocked: BTreeSet<BlockStateId> = [stone].into_iter().collect();
        let motion_allowed = SuffocationRegistry::with_blocks_motion(
            collisions.clone(),
            &definitions(SuffocationDefinition::DefaultFullCollision),
            &empty,
            Some(&motion_blocked),
        )
        .unwrap();
        assert!(motion_allowed.is_suffocating(&mut world, stone, [0, 0, 0]).unwrap());
        let no_motion = BTreeSet::new();
        let motion_off = SuffocationRegistry::with_blocks_motion(
            collisions.clone(),
            &definitions(SuffocationDefinition::DefaultFullCollision),
            &empty,
            Some(&no_motion),
        )
        .unwrap();
        assert!(
            !motion_off.is_suffocating(&mut world, stone, [0, 0, 0]).unwrap(),
            "1.21.5 default requires blocksMotion() even for a full collision shape"
        );
        let other: BTreeSet<String> = ["minecraft:air".to_owned()].into_iter().collect();
        let tagged = SuffocationRegistry::new(
            collisions.clone(),
            &definitions(SuffocationDefinition::TaggedFullCollision),
            &other,
        )
        .unwrap();
        assert!(
            !tagged.is_suffocating(&mut world, stone, [0, 0, 0]).unwrap(),
            "a non-empty tag keeps the 26.x membership rule"
        );
        let member: BTreeSet<String> = ["minecraft:stone".to_owned()].into_iter().collect();
        let tagged = SuffocationRegistry::new(
            collisions,
            &definitions(SuffocationDefinition::TaggedFullCollision),
            &member,
        )
        .unwrap();
        assert!(tagged.is_suffocating(&mut world, stone, [0, 0, 0]).unwrap());
    }
}
