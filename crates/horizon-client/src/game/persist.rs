//! Saving and loading the game state that lives outside chunk blocks:
//! entities (`entities/*.mca`, per chunk like vanilla's `EntityStorage`) and
//! scheduled block/fluid ticks (chunk `block_ticks`/`fluid_ticks`).
use super::{FallingBlock, Game};
use horizon_client::{
    Result,
    chunk::Chunk,
    entity_nbt,
    mobs::Who,
    save::{ChunkExtras, random_uuid, text, uuid_from_tag, uuid_from_text, uuid_text},
    scoreboard::Scoreboard,
};
use horizon_core::{
    geometry::{Direction, Vec3},
    position::{BlockPos, ChunkPos},
    random::RandomSource,
    ticks::ChunkTicks,
};
use horizon_world::attachments::{ATTACHMENTS_KEY, attachment_compound};
use horizon_world::{
    level::MovingPiston,
    nbt::{Compound, JavaString, Tag},
    registry::BlockStateId,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// What Horizon remembers about loaded entities to save them faithfully.
#[derive(Default)]
pub struct EntityMemory {
    /// UUIDs of entities by Horizon entity ID: the one each was loaded with,
    /// or made up once something needed it (a save, a native mod's attachment).
    pub(super) uuids: HashMap<u32, [i32; 4]>,
    /// The compound each mob or item entity was loaded with.
    pub(super) raw: HashMap<u32, Tag>,
    /// Entities of types Horizon does not simulate, kept per chunk and
    /// written back unchanged.
    unknown: HashMap<(i32, i32), Vec<Tag>>,
    /// The compound of orbs, arrows, falling blocks, tridents, crystals and the
    /// dragon as they were loaded, found again by type and position (one that
    /// has moved since loading is saved afresh); their UUIDs are in `uuids`.
    anon: HashMap<(String, [u64; 3]), (Vec3, Tag)>,
    /// UUIDs of the vehicles `restore_saved_vehicle` brought in from the
    /// player's file: their chunk copies must not spawn a second one. Cleared
    /// with the rest when a world closes.
    restored: HashSet<[i32; 4]>,
    /// Entities a native mod kept out of the level (`native_entity_join_level`),
    /// counted so `/summon` can fail as vanilla's refused add does.
    pub(super) joins_canceled: u32,
    /// The highest entity id `native_entity_join_level` has been told of.
    pub(super) joined_mark: u32,
    /// The entities mods were told of and that have not left since: id (in
    /// increasing order), type, and whether the last leave sweep saw it.
    /// Only filled while a mod is loaded.
    pub(super) live: Vec<(u32, String, bool)>,
}

/// The key that marks a compound queued with the chunk loads as a fresh add
/// (`PersistentEntitySectionManager.addNewEntity`: `/summon`, a portal
/// arrival), not an entity loaded from disk. Taken off before the compound
/// is kept or saved.
const FRESH_ADD: &str = "horizon:fresh_add";

/// Queue `tag` with the chunk loads as a fresh add.
pub(super) fn mark_fresh(tag: &mut Tag) {
    if let Tag::Compound(c) = tag {
        c.insert(FRESH_ADD.into(), Tag::Byte(1));
    }
}

/// The key that marks a compound queued with the chunk loads as an entity
/// moving within its level (an End gateway: `Entity.teleport` takes
/// `teleportSameDimension`, which moves the entity without removing it), so
/// it doesn't join the level again. Taken off like [`FRESH_ADD`].
const SAME_LEVEL_MOVE: &str = "horizon:same_level_move";

/// Queue `tag` with the chunk loads as an entity moving within its level.
pub(super) fn mark_moved(tag: &mut Tag) {
    if let Tag::Compound(c) = tag {
        c.insert(SAME_LEVEL_MOVE.into(), Tag::Byte(1));
    }
}

/// Whether `tag` was queued as a move within its level; the mark comes off.
fn take_moved(tag: &mut Tag) -> bool {
    match tag {
        Tag::Compound(c) => c.remove(&SAME_LEVEL_MOVE.into()).is_some(),
        _ => false,
    }
}

/// Whether `tag` was queued as a fresh add; the mark comes off.
fn take_fresh(tag: &mut Tag) -> bool {
    match tag {
        Tag::Compound(c) => c.remove(&FRESH_ADD.into()).is_some(),
        _ => false,
    }
}

fn anon_key(kind: &str, p: Vec3) -> (String, [u64; 3]) {
    (
        kind.to_owned(),
        [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()],
    )
}
/// What `with_raw` owns: keys the live entity builders model (or default) so
/// a loaded compound's stale value must not survive when the modelled tag
/// leaves the key out.
const OWNED_KEYS: &[&str] = &[
    "Fire",
    "Air",
    "Invulnerable",
    "PortalCooldown",
    "OnGround",
    "fall_distance",
    "HasBeenShot",
    "LeftOwner",
    "DealtDamage",
    "AgeLocked",
    "current_impulse_context_reset_grace_time",
    "SleepingX",
    "SleepingY",
    "SleepingZ",
    "sleeping_pos",
    "Age",
    "ForcedAge",
    "HurtByTimestamp",
    "last_hurt_by_mob",
    "ticks_since_last_hurt_by_mob",
    "last_hurt_by_player",
    "last_hurt_by_player_memory_time",
    "DeathLootTable",
    "DeathLootTableSeed",
    "LoveCause",
    "CanPickUpLoot",
    "FallFlying",
    "AttachedToEntity",
    "custom_particle",
];
/// Kinds whose save carries a `Projectile.Owner` UUID.
fn is_owner_projectile(id: &str) -> bool {
    matches!(
        id.strip_prefix("minecraft:").unwrap_or(id),
        "arrow"
            | "spectral_arrow"
            | "trident"
            | "firework_rocket"
            | "snowball"
            | "egg"
            | "ender_pearl"
            | "experience_bottle"
            | "splash_potion"
            | "lingering_potion"
            | "llama_spit"
            | "shulker_bullet"
            | "fireball"
            | "small_fireball"
            | "wither_skull"
            | "wind_charge"
            | "breeze_wind_charge"
            | "eye_of_ender"
    )
}
/// `*_boat`, `*_raft` and the minecart types, whose containers save `Items`
/// and a loot table.
fn is_boat_or_cart(id: &str) -> bool {
    let short = id.strip_prefix("minecraft:").unwrap_or(id);
    short.ends_with("_boat")
        || short.ends_with("_raft")
        || short == "minecart"
        || short.ends_with("_minecart")
}
/// The loaded compound underneath the fields Horizon models: what the entity was
/// loaded with, with every key of `modelled` replacing its loaded value. Keys
/// the live builders own are cleared from the raw compound unless `modelled`
/// supplies them; other loaded fields (Tags, custom data) pass through.
pub(super) fn with_raw(modelled: Tag, raw: Option<&Tag>) -> Tag {
    let kind = entity_nbt::kind(&modelled);
    let (Some(Tag::Compound(raw)), Tag::Compound(modelled)) = (raw, &modelled) else {
        return modelled;
    };
    let mut out = raw.clone();
    let clear_absent = |out: &mut Compound, key: &str| {
        if !modelled.contains_key(&JavaString::from(key)) {
            out.remove(&JavaString::from(key));
        }
    };
    for &key in OWNED_KEYS {
        clear_absent(&mut out, key);
    }
    if let Some(id) = kind.as_deref() {
        let short = id.strip_prefix("minecraft:").unwrap_or(id);
        if is_owner_projectile(short) {
            clear_absent(&mut out, "Owner");
        }
        match short {
            "end_crystal" => clear_absent(&mut out, "beam_target"),
            "ender_dragon" => clear_absent(&mut out, "sitting_damage_received"),
            "falling_block" => clear_absent(&mut out, "TileEntityData"),
            _ => {}
        }
        // Kinds whose own builder writes `NoGravity` only when it is set:
        // `put_flag`/`put_projectile` clears it from the modelled tag when
        // false, so a loaded raw `NoGravity` must not resurrect it.
        if matches!(
            short,
            "item"
                | "experience_orb"
                | "falling_block"
                | "arrow"
                | "spectral_arrow"
                | "trident"
                | "snowball"
                | "egg"
                | "ender_pearl"
                | "experience_bottle"
                | "splash_potion"
                | "lingering_potion"
                | "llama_spit"
                | "shulker_bullet"
                | "fireball"
                | "small_fireball"
                | "wither_skull"
                | "wind_charge"
                | "breeze_wind_charge"
        ) || entity_nbt::throwable_kind(id).is_some()
        {
            clear_absent(&mut out, "NoGravity");
        }
        if is_boat_or_cart(short) {
            clear_absent(&mut out, "Items");
            clear_absent(&mut out, "LootTable");
            clear_absent(&mut out, "LootTableSeed");
        }
    }
    for (k, v) in modelled {
        out.insert(k.clone(), v.clone());
    }
    Tag::Compound(out)
}

/// Writes the live `NoGravity` byte, or removes a stale one when the entity
/// has gravity.
pub(super) fn stamp_no_gravity(tag: &mut Tag, no_gravity: bool) {
    if let Tag::Compound(map) = tag {
        if no_gravity {
            map.insert("NoGravity".into(), Tag::Byte(1));
        } else {
            map.remove(&"NoGravity".into());
        }
    }
}

/// Stamp a live portal cooldown on saved tags by UUID, passengers included.
fn stamp_portal_cooldown_tree(tag: &mut Tag, cooldowns: &HashMap<[i32; 4], i32>) {
    if let Some(uuid) = entity_nbt::uuid(tag)
        && let Some(&cooldown) = cooldowns.get(&uuid)
        && let Tag::Compound(map) = tag
    {
        map.insert("PortalCooldown".into(), Tag::Int(cooldown));
    }
    if let Tag::Compound(map) = tag
        && let Some(Tag::List(passengers)) = map.get_mut(&"Passengers".into())
    {
        for passenger in passengers {
            stamp_portal_cooldown_tree(passenger, cooldowns);
        }
    }
}

fn read_attachments(
    tag: &Tag,
    uuid: [i32; 4],
    maps: &mut HashMap<[i32; 4], horizon_world::attachments::Attachments>,
) {
    if let Ok(Some(data)) = attachment_compound(tag.get(ATTACHMENTS_KEY)) {
        maps.entry(uuid)
            .or_insert_with(|| horizon_world::attachments::Attachments::from_nbt(data.clone()));
    }
}

/// Overlay live attachment maps on entity tags, including passenger trees.
pub(super) fn write_attachments(
    tag: &mut Tag,
    maps: &HashMap<[i32; 4], horizon_world::attachments::Attachments>,
) {
    let uuid = entity_nbt::uuid(tag);
    if let Tag::Compound(root) = tag {
        if let Some(map) = uuid.and_then(|id| maps.get(&id))
            && attachment_compound(root.get(&ATTACHMENTS_KEY.into())).is_ok()
        {
            let data = map.to_nbt();
            if data.is_empty() {
                root.remove(&ATTACHMENTS_KEY.into());
            } else {
                root.insert(ATTACHMENTS_KEY.into(), Tag::Compound(data));
            }
        }
        if let Some(Tag::List(passengers)) = root.get_mut(&"Passengers".into()) {
            for passenger in passengers {
                write_attachments(passenger, maps);
            }
        }
    }
}

fn painting_center(p: &horizon_client::entities::Painting) -> Vec3 {
    let (lo, hi) = p.bounds();
    Vec3::new(
        (lo[0] + hi[0]) / 2.0,
        (lo[1] + hi[1]) / 2.0,
        (lo[2] + hi[2]) / 2.0,
    )
}
fn block_entity_pos(tag: &Tag) -> [i32; 3] {
    [tag.get("x"), tag.get("y"), tag.get("z")]
        .map(|v| horizon_client::save::number(v).unwrap_or(0) as i32)
}
/// `EntitySectionStorage.getExistingSectionsInChunk`: a chunk's sections in
/// packed `SectionPos` order, whose low 20 bits are the section Y: section 0
/// upward, then the negative sections. A record without a position goes last.
fn section_order(tag: &Tag) -> u32 {
    entity_nbt::position(tag).map_or(u32::MAX, |at| {
        ((at.y.floor() as i32 >> 4) as u32) & 0xF_FFFF
    })
}

fn chunk_of(p: Vec3) -> (i32, i32) {
    ((p.x.floor() as i32) >> 4, (p.z.floor() as i32) >> 4)
}

impl Game<'_> {
    /// Saved ticks and the save time for a chunk about to be written.
    pub(super) fn attach_save_data(&self, chunk: &mut Chunk) {
        let pos = ChunkPos::new(chunk.x, chunk.z);
        let time = self.world.game_time;
        let mut extras: ChunkExtras = chunk.saved.as_deref().cloned().unwrap_or_default();
        extras.block_entity_attachments = self
            .world
            .block_entities
            .chunk_attachments(chunk.x, chunk.z);
        // A chunk the scheduler hasn't registered yet (one loaded and
        // unloaded again before the next tick) still holds its saved ticks:
        // `register_chunk_ticks` empties that list once it takes them.
        if let Some(t) = self.block_ticks.blocks.chunk(pos) {
            extras.block_ticks = t.pack(time);
        }
        if let Some(t) = self.block_ticks.fluids.chunk(pos) {
            extras.fluid_ticks = t.pack(time);
        }
        extras.last_update = time;
        // HopperBlockEntity.saveAdditional: TransferCooldown is live state
        // kept in Game::hoppers; put it in the block entity's source tag so
        // the encoder writes it (and keeps it through the overlay).
        let hoppers: Vec<(i32, i32, i32)> = chunk
            .block_entities
            .iter()
            .filter(|(p, e)| {
                matches!(e, horizon_client::containers::BlockEntity::Chest(items)
                    if items.len() == horizon_client::containers::HOPPER_SLOTS)
                    && &*self.res.facts().get(self.world.block(p.0, p.1, p.2)).name
                        == "minecraft:hopper"
            })
            .map(|(p, _)| *p)
            .collect();
        for pos in hoppers {
            let existing = extras
                .block_entity_sources
                .iter()
                .find(|(p, _)| *p == pos)
                .filter(|(_, tag)| {
                    horizon_client::block_entity_nbt::id(tag).as_deref() == Some("minecraft:hopper")
                })
                .map(|(_, tag)| tag);
            let cooldown = self.hoppers.get(&pos).map_or_else(
                || {
                    existing.map_or(0, |tag| {
                        horizon_client::block_entity_nbt::int_or(tag, "TransferCooldown", 0)
                    })
                },
                |h| h.cooldown(),
            );
            let source = Tag::compound([
                ("id", Tag::String("minecraft:hopper".into())),
                ("x", Tag::Int(pos.0)),
                ("y", Tag::Int(pos.1)),
                ("z", Tag::Int(pos.2)),
                ("TransferCooldown", Tag::Int(cooldown)),
            ]);
            if let Some((_, tag)) = extras
                .block_entity_sources
                .iter_mut()
                .find(|(p, _)| *p == pos)
            {
                if horizon_client::block_entity_nbt::id(tag).as_deref() == Some("minecraft:hopper")
                {
                    if let Tag::Compound(map) = tag {
                        map.insert("TransferCooldown".into(), Tag::Int(cooldown));
                    }
                } else {
                    *tag = source;
                }
            } else {
                extras.block_entity_sources.push((pos, source));
            }
        }
        // ComparatorBlockEntity.saveAdditional: OutputSignal is the live
        // circuit output in Ticks::comparator_outputs.
        for (pos, output) in &self.block_ticks.comparator_outputs {
            if (pos.x >> 4, pos.z >> 4) != (chunk.x, chunk.z)
                || &*self
                    .res
                    .facts()
                    .get(self.world.block(pos.x, pos.y, pos.z))
                    .name
                    != "minecraft:comparator"
            {
                continue;
            }
            let at = [pos.x, pos.y, pos.z];
            let fresh = Tag::compound([
                ("id", Tag::String("minecraft:comparator".into())),
                ("x", Tag::Int(pos.x)),
                ("y", Tag::Int(pos.y)),
                ("z", Tag::Int(pos.z)),
                ("OutputSignal", Tag::Int(*output)),
            ]);
            if let Some(tag) = extras
                .block_entities
                .iter_mut()
                .find(|tag| block_entity_pos(tag) == at)
            {
                if horizon_client::block_entity_nbt::id(tag).as_deref()
                    == Some("minecraft:comparator")
                    && let Tag::Compound(map) = tag
                {
                    map.insert("OutputSignal".into(), Tag::Int(*output));
                } else {
                    *tag = fresh;
                }
            } else {
                extras.block_entities.push(fresh);
            }
        }
        // PistonMovingBlockEntity.saveAdditional: a block caught mid-move is
        // saved with its chunk (#3310).
        for (p, piston) in &self.block_ticks.moving_pistons {
            if (p.x >> 4, p.z >> 4) != (chunk.x, chunk.z) {
                continue;
            }
            extras
                .block_entities
                .retain(|tag| block_entity_pos(tag) != [p.x, p.y, p.z]);
            extras
                .block_entities
                .push(self.moving_piston_to_nbt(*p, piston));
        }
        // TheEndGatewayBlockEntity saves its Age (the server copy's).
        for tag in &mut extras.block_entities {
            let pos = [tag.get("x"), tag.get("y"), tag.get("z")]
                .map(|v| horizon_client::save::number(v).unwrap_or(0) as i32);
            if let Some(g) = self.be_anims.gateway_servers.get(&pos)
                && let Some(age) = tag.get_mut("Age")
            {
                *age = horizon_world::nbt::Tag::Long(g.age);
            }
        }
        if let Some(t) = self.world.inhabited.get(&(chunk.x, chunk.z)) {
            extras
                .root
                .insert("InhabitedTime".into(), horizon_world::nbt::Tag::Long(*t));
        }
        chunk.saved = Some(Arc::new(extras));
    }
    /// Register a newly resident chunk with the tick scheduler, with the
    /// block and fluid ticks it was saved with (`LevelChunk.registerTickContainerInLevel`
    /// at FULL). They are unpacked when the chunk starts ticking
    /// (`start_ticking_chunks`).
    /// Restore the live block-entity state a chunk's saved NBT carries
    /// outside `world.block_entities` (`HopperBlockEntity.TransferCooldown`
    /// and `ComparatorBlockEntity.OutputSignal`).
    fn restore_live_block_entity_state(&mut self, saved: &ChunkExtras) {
        for (pos, tag) in &saved.block_entity_sources {
            if horizon_client::block_entity_nbt::id(tag).as_deref() != Some("minecraft:hopper") {
                continue;
            }
            let here = self.world.block(pos.0, pos.1, pos.2);
            if &*self.res.facts().get(here).name != "minecraft:hopper" {
                continue;
            }
            let cooldown = horizon_client::block_entity_nbt::int_or(tag, "TransferCooldown", 0);
            self.load_hopper_cooldown(*pos, cooldown);
        }
        for tag in &saved.block_entities {
            if horizon_client::block_entity_nbt::id(tag).as_deref() != Some("minecraft:comparator")
            {
                continue;
            }
            let at = block_entity_pos(tag);
            let here = self.world.block(at[0], at[1], at[2]);
            if &*self.res.facts().get(here).name != "minecraft:comparator" {
                continue;
            }
            let output = horizon_client::block_entity_nbt::int_or(tag, "OutputSignal", 0);
            self.block_ticks
                .comparator_outputs
                .insert(BlockPos::new(at[0], at[1], at[2]), output);
        }
    }
    pub(super) fn register_chunk_ticks(&mut self, key: (i32, i32)) {
        let pos = ChunkPos::new(key.0, key.1);
        let saved = self.world.chunks.get(&key).and_then(|c| c.saved.clone());
        if let Some(saved) = saved.as_deref() {
            self.restore_live_block_entity_state(saved);
        }
        // ChunkAccess.inhabitedTime as saved.
        if let Some(Tag::Long(t)) = saved
            .as_deref()
            .and_then(|s| s.root.get(&"InhabitedTime".into()))
        {
            self.world.inhabited.insert(key, *t);
        }
        let (blocks, fluids) = saved.as_deref().map_or((Vec::new(), Vec::new()), |s| {
            (s.block_ticks.clone(), s.fluid_ticks.clone())
        });
        let loaded = !blocks.is_empty() || !fluids.is_empty();
        if self
            .block_ticks
            .add_chunk(
                pos,
                ChunkTicks::from_saved(blocks),
                ChunkTicks::from_saved(fluids),
            )
            .is_ok()
            && loaded
        {
            self.tick_chunks.wait(key);
        }
        // The saved list is consumed: later saves take the scheduler's ticks.
        if loaded && let Some(c) = self.world.chunks.get_mut(&key) {
            let c = Arc::make_mut(c);
            if let Some(s) = c.saved.as_mut() {
                let s = Arc::make_mut(s);
                s.block_ticks.clear();
                s.fluid_ticks.clear();
            }
        }
        // PistonMovingBlockEntity.loadAdditional: blocks saved mid-move carry
        // on moving; later saves take them from the level (#3310).
        let pistons: Vec<_> = saved.as_deref().map_or_else(Vec::new, |s| {
            s.block_entities
                .iter()
                .filter_map(|tag| self.moving_piston_from_nbt(tag))
                .collect()
        });
        if pistons.is_empty() {
            return;
        }
        for &(pos, piston) in &pistons {
            self.block_ticks.load_moving_piston(pos, piston);
        }
        if let Some(c) = self.world.chunks.get_mut(&key) {
            let c = Arc::make_mut(c);
            if let Some(s) = c.saved.as_mut() {
                Arc::make_mut(s).block_entities.retain(|tag| {
                    let at = block_entity_pos(tag);
                    !pistons.iter().any(|(p, _)| [p.x, p.y, p.z] == at)
                });
            }
        }
    }
    /// `PistonMovingBlockEntity.saveAdditional`.
    pub(super) fn moving_piston_to_nbt(&self, pos: BlockPos, piston: &MovingPiston) -> Tag {
        let flag = |b: bool| Tag::Byte(i8::from(b));
        Tag::compound([
            ("id", Tag::String("minecraft:piston".into())),
            ("x", Tag::Int(pos.x)),
            ("y", Tag::Int(pos.y)),
            ("z", Tag::Int(pos.z)),
            ("blockState", self.state_to_nbt(piston.moved_state)),
            // Direction.LEGACY_ID_CODEC: the 3D data value as a byte.
            ("facing", Tag::Byte(piston.direction as i8)),
            ("progress", Tag::Float(piston.progress_o.to_bits())),
            ("extending", flag(piston.extending)),
            ("source", flag(piston.source)),
        ])
    }
    /// `PistonMovingBlockEntity.loadAdditional`, for a `minecraft:piston`
    /// entity whose block is still a moving piston.
    fn moving_piston_from_nbt(&self, tag: &Tag) -> Option<(BlockPos, MovingPiston)> {
        use horizon_client::save::{float, number, text};
        if text(tag.get("id")).as_deref() != Some("minecraft:piston") {
            return None;
        }
        let [x, y, z] = block_entity_pos(tag);
        let here = self.world.block(x, y, z);
        if &*self.res.facts().get(here).name != "minecraft:moving_piston" {
            return None;
        }
        let moved_state = tag
            .get("blockState")
            .and_then(|t| self.state_from_nbt(t))
            .or_else(|| self.pack.assets.registry.default_state("minecraft:air"))?;
        let direction = usize::try_from(number(tag.get("facing")).unwrap_or(0))
            .ok()
            .and_then(|i| Direction::ALL.get(i).copied())
            .unwrap_or(Direction::Down);
        let progress = float(tag.get("progress")).unwrap_or(0.0) as f32;
        let flag = |k: &str| number(tag.get(k)).unwrap_or(0) != 0;
        Some((
            BlockPos::new(x, y, z),
            MovingPiston {
                moved_state,
                direction,
                extending: flag("extending"),
                source: flag("source"),
                progress,
                progress_o: progress,
                last_ticked: 0,
                death_ticks: 0,
                id: 0,
            },
        ))
    }
    /// Spawn the entities of chunks that finished loading.
    pub(super) fn spawn_loaded_entities(&mut self) {
        let loaded = std::mem::take(&mut self.world.loaded_entities);
        let player_uuid = self.level.player_uuid;
        for (key, tags) in loaded {
            let count = tags.len();
            for mut tag in tags {
                // PersistentEntitySectionManager.addEntity's `loaded`.
                let from_disk = !take_fresh(&mut tag);
                let lifetime_marker =
                    super::server_mods::lifetime::take_fresh_spawn_reason(&mut tag);
                // An End gateway's traveller never left the level: nothing joins.
                let moved = take_moved(&mut tag);
                // Whatever was added since the last tick joins before this one.
                self.native_joins_flush(false, 0);
                let kind = entity_nbt::kind(&tag).unwrap_or_default();
                let is_mob = self.res.mob_types().contains_key(kind.as_str());
                drop_unleashable_leash(&mut tag, &kind, is_mob);
                let uuid = entity_nbt::uuid(&tag);
                if uuid.is_some_and(|u| self.restored_vehicle(u).is_some()) {
                    continue;
                }
                if (matches!(
                    kind.as_str(),
                    "minecraft:experience_orb"
                        | "minecraft:arrow"
                        | "minecraft:spectral_arrow"
                        | "minecraft:llama_spit"
                        | "minecraft:shulker_bullet"
                        | "minecraft:experience_bottle"
                        | "minecraft:fireball"
                        | "minecraft:small_fireball"
                        | "minecraft:wither_skull"
                        | "minecraft:wind_charge"
                        | "minecraft:breeze_wind_charge"
                        | "minecraft:snowball"
                        | "minecraft:egg"
                        | "minecraft:ender_pearl"
                        | "minecraft:splash_potion"
                        | "minecraft:lingering_potion"
                        | "minecraft:falling_block"
                        | "minecraft:firework_rocket"
                        | "minecraft:trident"
                        | "minecraft:end_crystal"
                        | "minecraft:ender_dragon"
                ) || horizon_client::projectiles::thrown_type(&kind).is_some())
                    && let Some(at) = entity_nbt::position(&tag)
                {
                    self.persist
                        .anon
                        .insert(anon_key(&kind, at), (at, tag.clone()));
                }
                // Kinds outside `entity_lists!` first, then the listed kinds
                // (`Entity::load_nbt`), then whatever else is a compound.
                let before_next = self.next_entity.get();
                if let Err(tag) = self.load_unlisted(key, &kind, uuid, tag)
                    && let Err(tag) = self.load_listed(&kind, uuid, player_uuid, tag)
                {
                    if !kind.is_empty() && entity_nbt::position(&tag).is_some() {
                        self.load_other(tag, &kind);
                    } else {
                        self.persist.unknown.entry(key).or_default().push(tag);
                    }
                }
                // A fresh add from `/summon` or a portal arrival records its
                // spawn reason (and the mobs/items it brought) in the tracker. An
                // End gateway's moved entity carries the marker too, for the new
                // id its arrival loads. An ordinary disk load has no fresh mark
                // and records no spawn.
                if super::server_mods::lifetime::should_record_fresh_load(
                    from_disk,
                    lifetime_marker.as_deref(),
                ) && let Some(marker) = &lifetime_marker
                {
                    super::server_mods::lifetime::on_fresh_entities_loaded(
                        self,
                        before_next,
                        marker,
                    );
                }
                // PersistentEntitySectionManager.addEntity: every kind that
                // just joined tells the mods; a moved one does not join.
                if moved {
                    self.native_joins_skip();
                } else {
                    self.native_joins_flush(from_disk, 0);
                }
            }
            self.native_entities_load(self.dim.id(), [key.0, key.1], count);
        }
        self.resolve_last_hurt_by_after_load();
    }
    /// The kinds `entity_lists!` does not hold: `Err` hands the compound back
    /// when `kind` is not one of them.
    fn load_unlisted(
        &mut self,
        key: ChunkKey,
        kind: &str,
        uuid: Option<[i32; 4]>,
        tag: Tag,
    ) -> std::result::Result<(), Tag> {
        match kind {
            "minecraft:area_effect_cloud" => {
                if let Some(id) = self.load_potion_cloud(&tag) {
                    self.remember(id, uuid, tag);
                }
            }
            "minecraft:evoker_fangs" => {
                if let Some(at) = entity_nbt::position(&tag) {
                    self.next_entity += 1;
                    let id = self.next_entity.get();
                    let delay = horizon_client::save::number(tag.get("Warmup")).unwrap_or(0) as i32;
                    let owner = self.loaded_fangs_owner(&tag);
                    self.insert_fangs(
                        id,
                        [at.x, at.y, at.z],
                        entity_nbt::rotation(&tag)[0],
                        delay,
                        owner,
                    );
                    self.remember(id, uuid, tag);
                }
            }
            "minecraft:ominous_item_spawner" => self.load_ominous_item_spawner(tag),
            "minecraft:ender_dragon" => self.load_dragon(tag, uuid),
            "minecraft:end_crystal" => self.load_crystal(tag, uuid),
            "minecraft:item_frame" | "minecraft:glow_item_frame" => self.load_item_frame(tag, uuid),
            "minecraft:cushion" => self.load_cushion(tag, uuid),
            "minecraft:painting" => self.load_painting(tag, uuid, key),
            "minecraft:eye_of_ender" => {
                if let Some((position, motion, _)) = entity_nbt::eye_of_ender_from_nbt(&tag) {
                    self.next_entity += 1;
                    let id = self.next_entity.get();
                    self.end
                        .eyes
                        .push(super::end::EyeOfEnder::loaded(id, position, motion));
                    self.remember(id, uuid, tag);
                }
            }
            _ => return Err(tag),
        }
        Ok(())
    }
    /// A saved dropped item.
    pub(super) fn load_item(&mut self, tag: Tag, uuid: Option<[i32; 4]>) {
        self.next_entity += 1;
        let bob = self.world.random.next_float() * std::f32::consts::PI * 2.0;
        if let Some(e) = entity_nbt::item_entity_from_nbt(&tag, self.next_entity.get(), bob) {
            self.remember(e.id, uuid, tag);
            self.dropped.push(e);
        }
    }

    /// A saved experience orb (or the orbs it stands for).
    pub(super) fn load_orb(&mut self, tag: Tag, uuid: Option<[i32; 4]>) {
        for (i, mut orb) in entity_nbt::orbs_from_nbt(&tag).into_iter().enumerate() {
            self.next_entity += 1;
            orb.id = self.next_entity.get();
            let id = orb.id;
            // Horizon splits a saved `count` into orbs: the first is the saved one.
            if i == 0 {
                self.remember_uuid(id, uuid, &tag);
            }
            // An orb that came through a portal keeps its cooldown.
            self.restore_portal_cooldown(id, &tag);
            self.orbs.push(orb);
            self.remember_tags(id, &tag);
        }
    }

    /// A saved arrow or spectral arrow.
    pub(super) fn load_arrow(
        &mut self,
        tag: Tag,
        uuid: Option<[i32; 4]>,
        player_uuid: Option<[i32; 4]>,
    ) {
        if let Some((mut p, in_block)) =
            entity_nbt::arrow_from_nbt(&tag, player_uuid, super::dispenser::tipped_effect)
        {
            if let Some(a) = p.arrow.as_mut() {
                a.last_state = in_block.and_then(|t| self.state_from_nbt(&t));
            }
            self.claim_owner(&mut p);
            // An arrow that came through a portal keeps its
            // cooldown: it does not go straight back through.
            self.next_entity += 1;
            p.id = self.next_entity.get();
            self.restore_portal_cooldown(p.id, &tag);
            self.remember_tags(p.id, &tag);
            self.remember_uuid(p.id, uuid, &tag);
            self.add_projectile(p);
        }
    }

    /// A saved llama spit or shulker bullet.
    pub(super) fn load_spit_or_bullet(
        &mut self,
        tag: Tag,
        uuid: Option<[i32; 4]>,
        player_uuid: Option<[i32; 4]>,
    ) {
        let guest_entity = |uuid: [i32; 4]| -> Option<u32> {
            let ints = horizon_client::lan::playerdata::uuid_ints;
            let host = self.lan.as_ref()?;
            host.hub
                .guests
                .iter()
                .find(|g| ints(g.uuid) == uuid)
                .map(|g| g.entity_id as u32)
        };
        if let Some(mut p) = entity_nbt::spit_or_bullet_from_nbt_with(&tag, player_uuid, |uuid| {
            guest_entity(uuid).or_else(|| self.mob_by_uuid(uuid))
        }) {
            self.claim_owner(&mut p);
            self.next_entity += 1;
            p.id = self.next_entity.get();
            self.restore_portal_cooldown(p.id, &tag);
            self.remember_uuid(p.id, uuid, &tag);
            self.add_projectile(p);
            self.remember_last_projectile_tags(&tag);
        }
    }
    /// A saved fireball or wind charge.
    pub(super) fn load_fireball(
        &mut self,
        tag: Tag,
        uuid: Option<[i32; 4]>,
        player_uuid: Option<[i32; 4]>,
    ) {
        if let Some(mut p) = entity_nbt::fireball_from_nbt(&tag, player_uuid) {
            self.claim_owner(&mut p);
            // A projectile that came through a portal keeps its cooldown.
            self.next_entity += 1;
            p.id = self.next_entity.get();
            self.restore_portal_cooldown(p.id, &tag);
            self.remember_uuid(p.id, uuid, &tag);
            self.add_projectile(p);
            self.remember_last_projectile_tags(&tag);
        }
    }

    /// A saved thrown item.
    pub(super) fn load_throwable(
        &mut self,
        tag: Tag,
        uuid: Option<[i32; 4]>,
        player_uuid: Option<[i32; 4]>,
    ) {
        if let Some(mut p) = entity_nbt::throwable_from_nbt(&tag, player_uuid) {
            self.claim_owner(&mut p);
            // A projectile that came through a portal keeps its cooldown.
            self.next_entity += 1;
            p.id = self.next_entity.get();
            self.restore_portal_cooldown(p.id, &tag);
            self.remember_uuid(p.id, uuid, &tag);
            self.add_projectile(p);
            self.remember_last_projectile_tags(&tag);
        }
    }

    /// A saved falling block.
    pub(super) fn load_falling(&mut self, tag: Tag, uuid: Option<[i32; 4]>) {
        let Some(nbt) = entity_nbt::falling_block_from_nbt_full(&tag) else {
            return;
        };
        let Some(state) = self.state_from_nbt(&nbt.state) else {
            return;
        };
        self.next_entity += 1;
        let id = self.next_entity.get();
        // A summoned one has no UUID yet: `Entity` makes a random one.
        self.remember_uuid(id, uuid, &tag);
        let uuid = self.uuid_for(id);
        let anvil = self.res.facts().get(state).name.ends_with("anvil");
        self.falling.push(FallingBlock {
            rotation: nbt.rotation,
            join: Default::default(),
            id,
            state,
            // DATA_START_POS is not persisted by vanilla.
            start_pos: horizon_core::position::BlockPos::default(),
            position: nbt.position,
            previous: nbt.position,
            velocity: nbt.motion,
            age: nbt.time,
            no_gravity: nbt.no_gravity,
            on_ground: nbt.on_ground,
            portal: horizon_client::nether_portal::PortalState {
                cooldown: horizon_client::save::number(tag.get("PortalCooldown")).unwrap_or(0)
                    as i32,
                process: None,
            },
            drop_item: nbt.drop_item,
            fall_distance: nbt.fall_distance,
            stuck: Vec3::ZERO,
            damage: horizon_client::falling_block::Damage::from_nbt(&tag, anvil),
            tile_entity_data: nbt.tile_entity_data,
            saved: Some(Box::new((uuid, tag.clone()))),
        });
    }

    /// A saved thrown trident.
    pub(super) fn load_trident(&mut self, tag: Tag, uuid: Option<[i32; 4]>) {
        if let Some(n) = entity_nbt::trident_from_nbt(&tag) {
            let mut t = super::trident::ThrownTrident::from_nbt(n);
            t.id = self.take_entity_id();
            // `Projectile.getOwner`: a guest's throw is theirs, this game's
            // player's is host-owned (`release_trident` keeps `owner` 0 for a
            // player), and a mob's is that mob.
            if let Some(owner) = t.owner_uuid {
                if let Some(conn) = self.guest_conn_by_uuid(owner) {
                    t.guest = Some(conn);
                } else if self.is_local_player_uuid(owner) {
                    t.guest = None;
                } else if let Some(mob) = self.mob_by_uuid(owner) {
                    t.owner = mob;
                    t.guest = None;
                }
            }
            // One that came through a portal keeps its cooldown.
            let id = t.id;
            self.tridents.push(t);
            self.remember(id, uuid, tag);
        }
    }

    /// A saved firework rocket.
    pub(super) fn load_rocket(
        &mut self,
        tag: Tag,
        uuid: Option<[i32; 4]>,
        player_uuid: Option<[i32; 4]>,
    ) {
        if let Some(r) = entity_nbt::firework_rocket_from_nbt(&tag, player_uuid) {
            let id = self.take_entity_id();
            let mut rocket = super::fireworks::Rocket::from_nbt(r);
            rocket.id = id;
            // `Projectile.getOwner`: a guest's rocket is theirs, this game's
            // player's is host-owned, and a mob's is that mob.
            if let Some(owner) = rocket.owner_uuid {
                if let Some(conn) = self.guest_conn_by_uuid(owner) {
                    rocket.owner = Some(Who::Player);
                    rocket.guest = Some(conn);
                } else if self.is_local_player_uuid(owner) {
                    rocket.owner = Some(Who::Player);
                    rocket.guest = None;
                } else if let Some(mob) = self.mob_by_uuid(owner) {
                    rocket.owner = Some(Who::Mob(mob));
                    rocket.guest = None;
                }
            }
            // One that came through a portal keeps its cooldown.
            self.restore_portal_cooldown(id, &tag);
            self.rockets.push(rocket);
            self.remember(id, uuid, tag);
        }
    }

    /// A saved primed TNT.
    // PrimedTnt.readAdditionalSaveData: its fuse (80 when absent) and motion.
    // Its Passengers ride it (EntityType.loadEntityRecursive forces them on).
    pub(super) fn load_tnt(&mut self, tag: Tag, uuid: Option<[i32; 4]>) {
        let mut tag = tag;
        let riders = self.take_mob_passengers(&mut tag);
        // `PrimedTnt.restoreFrom` and `PrimedTnt.teleport` marks from a portal
        // arrival (vanilla copies them onto the new entity, not through NBT).
        let (owner, guest, used_portal) = super::tnt::tnt_restore_from(&mut tag);
        if let Some(position) = entity_nbt::position(&tag) {
            self.next_entity += 1;
            let id = self.next_entity.get();
            let fuse = match tag.get("fuse") {
                Some(Tag::Short(f)) => i32::from(*f),
                _ => 80,
            };
            self.tnts.push(super::tnt::PrimedTnt {
                rotation: entity_nbt::rotation(&tag),
                join: Default::default(),
                no_gravity: entity_nbt::flag(&tag, "NoGravity"),
                id,
                position,
                previous: position,
                velocity: entity_nbt::motion(&tag),
                fuse,
                on_ground: matches!(tag.get("OnGround"), Some(Tag::Byte(1))),
                owner,
                guest,
                // PrimedTnt.readAdditionalSaveData: 4 by default,
                // kept to 0..128.
                power: entity_nbt::tnt_power(&tag),
                block_state: tag
                    .get("block_state")
                    .and_then(|v| entity_nbt::state_from_nbt(self.pack.assets.registry, v)),
                used_portal,
            });
            // `Entity.load`: the `PortalCooldown` of one that just came through.
            self.remember(id, uuid, tag);
            for rider in riders {
                self.load_mob(rider, Some(id));
            }
        }
    }

    /// A saved boat.
    pub(super) fn load_boat(&mut self, tag: Tag, uuid: Option<[i32; 4]>, k: &str) {
        if let Some((position, velocity, yaw)) = entity_nbt::boat_from_nbt(&tag) {
            let mut tag = tag;
            let riders = self.take_mob_passengers(&mut tag);
            self.next_entity += 1;
            let id = self.next_entity.get();
            let (wood, chest) = super::boats::any_boat_wood(k).unwrap_or(("oak", false));
            let mut b = super::boats::Boat::new(id, std::sync::Arc::from(wood), position, yaw);
            b.no_gravity = entity_nbt::flag(&tag, "NoGravity");
            b.pitch = entity_nbt::rotation(&tag)[1];
            if chest {
                b = b.with_chest();
                b.items =
                    horizon_client::save::decode_items(tag.get("Items"), super::boats::CHEST_SLOTS);
            }
            self.roll_boat_loot(&mut b, &tag);
            b.velocity = velocity;
            // AbstractBoat.readAdditionalSaveData: the lead's holder.
            b.leash_pending = horizon_client::mobs::leash::pending_from_nbt(tag.get("leash"));
            self.remember(id, uuid, tag);
            self.boats.push(b);
            for rider in riders {
                self.load_mob(rider, Some(id));
            }
        }
    }

    /// A saved minecart.
    pub(super) fn load_cart(&mut self, tag: Tag, uuid: Option<[i32; 4]>, k: &str) {
        let kind = super::minecarts::CartKind::from_id(k).unwrap();
        let mut tag = tag;
        let riders = self.take_mob_passengers(&mut tag);
        if let Some(mut c) =
            super::minecarts::Minecart::from_nbt(&tag, self.next_entity.get() + 1, kind)
        {
            let id = self.next_entity.alloc_one();
            c.id = id;
            super::minecarts::forget_unreadable_display(&mut c, |t| {
                self.state_from_nbt(t).is_some()
            });
            self.roll_cart_loot(&mut c, &tag);
            self.remember(id, uuid, tag);
            self.carts.push(c);
            for rider in riders {
                self.load_mob(rider, Some(id));
            }
        }
    }

    /// A saved armor stand.
    pub(super) fn load_armor_stand(&mut self, tag: Tag, uuid: Option<[i32; 4]>) {
        self.next_entity += 1;
        if let Some(a) = entity_nbt::armor_stand_from_nbt(&tag, self.next_entity.get()) {
            self.remember(a.id, uuid, tag);
            self.armor_stands.push(a);
        }
    }

    /// The saved ender dragon.
    pub(super) fn load_dragon(&mut self, tag: Tag, uuid: Option<[i32; 4]>) {
        let seed = self.world.random.next_long();
        if self.dragon.is_none()
            && let Some(mut d) = super::dragon::Dragon::from_nbt(&tag, seed)
        {
            // EnderDragon's constructor takes its id and its
            // parts' from the entity counter.
            d.id = horizon_client::entity_counter::alloc_first(&mut self.next_entity, 9);
            // Keep the whole loaded compound (not only the fields
            // `remember_tags` keeps) so a dragon that flies on still saves
            // its unmodelled data.
            self.remember(d.id, uuid, tag);
            self.dragon = Some(d);
        }
    }

    /// A saved end crystal.
    pub(super) fn load_crystal(&mut self, tag: Tag, uuid: Option<[i32; 4]>) {
        let time = self.world.random.next_int_bound(100_000).unwrap_or(0);
        if let Some(mut c) = super::dragon::Crystal::from_nbt(&tag, time) {
            // EndCrystal's constructor takes an id from the
            // entity counter.
            self.next_entity += 1;
            c.id = self.next_entity.get();
            self.remember_tags(c.id, &tag);
            self.remember_uuid(c.id, uuid, &tag);
            self.crystals.push(c);
        }
    }

    /// A saved item frame.
    pub(super) fn load_item_frame(&mut self, tag: Tag, uuid: Option<[i32; 4]>) {
        self.next_entity += 1;
        if let Some(f) = entity_nbt::item_frame_from_nbt(&tag, self.next_entity.get()) {
            self.remember(f.id, uuid, tag);
            self.item_frames.push(f);
        }
    }

    /// A saved cushion.
    pub(super) fn load_cushion(&mut self, tag: Tag, uuid: Option<[i32; 4]>) {
        self.next_entity += 1;
        if let Some(c) = entity_nbt::cushion_from_nbt(&tag, self.next_entity.get()) {
            self.remember(c.id, uuid, tag);
            self.cushions.push(c);
        }
    }

    /// A saved painting, or its compound when its variant is unknown.
    pub(super) fn load_painting(&mut self, tag: Tag, uuid: Option<[i32; 4]>, key: ChunkKey) {
        if let Some((pos, facing, variant)) = entity_nbt::painting_from_nbt(&tag)
            && let Some(v) = self.painting_variants.get(&variant).cloned()
        {
            self.next_entity += 1;
            let id = self.next_entity.get();
            self.remember(id, uuid, tag);
            self.paintings.push(horizon_client::entities::Painting {
                id,
                pos,
                facing,
                variant: v.id,
                width: v.width,
                height: v.height,
                check_interval: 0,
            });
        } else {
            self.persist.unknown.entry(key).or_default().push(tag);
        }
    }
    /// A saved mob and, under `Passengers`, the mobs riding it.
    pub(super) fn load_mob(&mut self, tag: Tag, mount: Option<u32>) -> Option<u32> {
        let uuid = entity_nbt::uuid(&tag);
        if let Some(id) = uuid.and_then(|u| self.restored_vehicle(u)) {
            return Some(id);
        }
        self.next_entity += 1;
        // Structure mobs that generation left to finish: saves from before
        // they were finalized at placement, or a placement that could not.
        let mut tag = tag;
        let mut finalize = false;
        if let Tag::Compound(c) = &mut tag {
            finalize = c.remove(&"horizon:finalize".into()).is_some();
        }
        let riders = self.take_mob_passengers(&mut tag);
        let mut m = entity_nbt::mob_from_nbt(
            &tag,
            self.res.mob_types(),
            self.next_entity.get(),
            Some(self.pack.assets.registry),
        )?;
        // `Entity.load`: the saved `PortalCooldown` applies before the mob
        // ticks (the remembered compound keeps it for later saves too).
        self.restore_portal_cooldown(m.id, &tag);
        // `Vex.restoreFrom`: the owner link copied through a dimension move;
        // the transient key comes off before the compound is remembered.
        horizon_client::mobs::vex::restore_from(&mut m, &mut tag);
        if horizon_client::mobs::camel::is_camel(m.species()) {
            horizon_client::mobs::camel::finish_load(&mut m, self.world.game_time);
        }
        // `NeutralMob.readPersistentAngerSaveData`: the anger runs until its
        // end time, and the mob is angry at the target again, through
        // `Mob.setTarget` -> `asValidTarget`: a player the golem cannot attack
        // (`IronGolem.canAttack`) comes back as no target.
        m.extra.anger = horizon_client::mobs::anger_left(m.extra.anger_end, self.world.game_time);
        self.resolve_mob_anger_after_load(&mut m);
        m.extra.mount = mount;
        m.extra.passenger = mount.is_some();
        if finalize {
            let facts = self.biome_facts(
                m.position.x.floor() as i32,
                m.position.y.floor() as i32,
                m.position.z.floor() as i32,
            );
            let at = [m.position.x, m.position.y, m.position.z];
            let difficulty = self.local_difficulty(at);
            let _ = horizon_client::mobs::spawning::finalize_with_randoms(
                &mut m,
                &facts,
                &difficulty,
                &mut self.world.random,
                horizon_client::mobs::finalize::Reason::Structure,
                None,
            );
            // Cat.finalizeSpawn: black in #cats_spawn_as_black.
            if m.species() == horizon_client::mobs::Species::Cat {
                let p = [
                    m.position.x.floor() as i32,
                    m.position.y.floor() as i32,
                    m.position.z.floor() as i32,
                ];
                let black = self.structure_tag("minecraft:cats_spawn_as_black");
                if self.structures_at(p).iter().any(|s| black.contains(s)) {
                    m.extra.variant = 10;
                    m.persistent = true;
                }
            }
        }
        let id = m.id;
        // `LivingEntity.readAdditionalSaveData`: the last player who hurt the
        // mob (a guest connection, or the local player) and its last mob
        // attacker, resolved from the saved UUIDs.
        if m.ai.last_hurt_by_player > 0
            && let Some(saved_uuid) = tag
                .get("last_hurt_by_player")
                .and_then(|t| uuid_from_tag(Some(t)))
        {
            let guest = self.lan.as_ref().and_then(|host| {
                let ints = horizon_client::lan::playerdata::uuid_ints;
                host.hub
                    .guests
                    .iter()
                    .find(|g| ints(g.uuid) == saved_uuid)
                    .map(|g| g.conn)
            });
            let entry = if let Some(conn) = guest {
                Some(Some(conn))
            } else {
                let local = self
                    .lan_acting_uuid
                    .map(horizon_client::lan::playerdata::uuid_ints)
                    == Some(saved_uuid)
                    || self.level.player_uuid == Some(saved_uuid)
                    || entity_nbt::player_uuid() == saved_uuid;
                local.then_some(None)
            };
            if let Some(entry) = entry {
                self.last_hurt_by_player.insert(id, entry);
            }
        }
        if matches!(m.ai.last_hurt_by, Some(Who::Mob(0)))
            && let Some(saved_uuid) = tag
                .get("last_hurt_by_mob")
                .and_then(|t| uuid_from_tag(Some(t)))
            && let Some(target) = self.live_id_by_uuid(saved_uuid)
        {
            m.ai.last_hurt_by = Some(Who::Mob(target));
        }
        // A body saved mid-death is already dead: `die()` ran when it was
        // killed, so only the death animation continues, with no second drop
        // (#14805).
        if !m.alive() {
            self.died.insert(id);
        }
        self.remember(id, uuid, tag);
        self.mobs.push(m);
        if finalize {
            self.enchant_spawn_equipment(id);
            self.halloween_spawn_head(id);
        }
        for rider in riders {
            if let Some(r) = self.load_mob(rider, Some(id))
                && let Some(v) = self.mobs.iter_mut().find(|m| m.id == id)
            {
                v.extra.rider = Some(r);
            }
        }
        Some(id)
    }
    /// The mobs under an entity's `Passengers`, taken out of it; the
    /// passengers Horizon doesn't simulate stay.
    fn take_mob_passengers(&self, tag: &mut Tag) -> Vec<Tag> {
        let mut riders = Vec::new();
        if let Tag::Compound(c) = tag
            && let Some(Tag::List(list)) = c.remove(&"Passengers".into())
        {
            let mut unknown = Vec::new();
            for p in list {
                let known =
                    entity_nbt::kind(&p).is_some_and(|k| self.res.mob_types().contains_key(&k));
                if known {
                    riders.push(p);
                } else {
                    unknown.push(p);
                }
            }
            if !unknown.is_empty() {
                c.insert("Passengers".into(), Tag::List(unknown));
            }
        }
        riders
    }
    /// The mobs riding entity `id` under `tag`'s `Passengers`, after the
    /// passengers it kept from loading.
    pub(super) fn put_mob_passengers(&mut self, tag: &mut Tag, id: u32) {
        self.put_mob_passengers_with(tag, id, false);
    }
    /// [`Self::put_mob_passengers`] for `Entity.teleportCrossDimension`:
    /// keeps a vex passenger's owner for `restoreFrom`.
    pub(super) fn put_mob_passengers_moving(&mut self, tag: &mut Tag, id: u32) {
        self.put_mob_passengers_with(tag, id, true);
    }
    /// [`Self::put_mob_passengers`], keeping a vex's owner for a dimension move.
    fn put_mob_passengers_with(&mut self, tag: &mut Tag, id: u32, restore: bool) {
        let riders: Vec<usize> = (0..self.mobs.len())
            .filter(|&j| self.mobs[j].extra.mount == Some(id) && self.mobs[j].alive())
            .collect();
        let riders: Vec<Tag> = riders
            .into_iter()
            .map(|j| self.mob_tree_nbt_inner(j, restore))
            .collect();
        add_passengers(tag, riders);
    }
    /// An entity of a type Horizon does not simulate, kept as its compound.
    fn load_other(&mut self, mut tag: Tag, kind: &str) -> Option<u32> {
        strip_finalize(&mut tag);
        let position = entity_nbt::position(&tag)?;
        let rotation = match tag.get("Rotation") {
            Some(Tag::List(l)) => {
                let f = |i: usize| match l.get(i) {
                    Some(Tag::Float(v)) => f32::from_bits(*v),
                    _ => 0.0,
                };
                [f(0), f(1)]
            }
            _ => [0.0, 0.0],
        };
        self.next_entity += 1;
        let id = self.next_entity.get();
        let uuid = entity_nbt::uuid(&tag);
        self.remember(id, uuid, tag);
        self.others.push(super::commands::OtherEntity {
            id,
            kind: kind.to_owned(),
            position,
            yaw: rotation[0],
            pitch: rotation[1],
        });
        Some(id)
    }
    /// The compound of an entity Horizon does not simulate, with its current
    /// position, rotation and UUID.
    pub(super) fn other_to_nbt(&self, o: &super::commands::OtherEntity, uuid: [i32; 4]) -> Tag {
        entity_nbt::other_entity_to_nbt(
            &o.kind,
            o.position,
            [o.yaw, o.pitch],
            uuid,
            self.persist.raw.get(&o.id),
        )
    }
    /// The root of a stack of riders (`Entity.getRootVehicle`).
    fn mob_root(&self, mut i: usize) -> usize {
        for _ in 0..8 {
            let Some(v) = self.mobs[i].extra.mount else {
                break;
            };
            let Some(j) = self.mobs.iter().position(|m| m.id == v) else {
                break;
            };
            i = j;
        }
        i
    }
    /// `Entity.getVehicle` of entity `id`: the mob, boat or minecart a mob
    /// rides (only a mob rides another entity here).
    fn vehicle_of(&self, id: u32) -> Option<u32> {
        let v = self.mobs.iter().find(|m| m.id == id)?.extra.mount?;
        let there = self.mobs.iter().any(|m| m.id == v)
            || self.boats.iter().any(|b| b.id == v)
            || self.carts.iter().any(|c| c.id == v);
        there.then_some(v)
    }
    /// The root vehicle `root` with its passengers (`Entity.save`).
    pub(super) fn vehicle_tree_nbt(&mut self, root: u32) -> Option<Tag> {
        self.vehicle_tree_nbt_with(root, false)
    }
    /// [`Self::vehicle_tree_nbt`] for `Entity.teleportCrossDimension`: every
    /// vex in the tree keeps its owner through `restoreFrom`.
    pub(super) fn vehicle_tree_nbt_moving(&mut self, root: u32) -> Option<Tag> {
        self.vehicle_tree_nbt_with(root, true)
    }
    fn vehicle_tree_nbt_with(&mut self, root: u32, restore: bool) -> Option<Tag> {
        if let Some(i) = self.mobs.iter().position(|m| m.id == root) {
            return Some(self.mob_tree_nbt_inner(i, restore));
        }
        if let Some(i) = self.boats.iter().position(|b| b.id == root) {
            let uuid = self.uuid_for(root);
            let mut tag = {
                let b = &self.boats[i];
                self.boat_save_tag(b, uuid)
            };
            self.put_mob_passengers_with(&mut tag, root, restore);
            self.write_boat_leash(&mut tag, i);
            self.stamp_portal_cooldown(&mut tag, root);
            return Some(tag);
        }
        if !self.carts.iter().any(|c| c.id == root) {
            return None;
        }
        let uuid = self.uuid_for(root);
        let c = self.carts.iter().find(|c| c.id == root)?;
        let raw = self.persist.raw.get(&root);
        let tag = c.to_nbt(uuid, raw);
        let mut tag = with_raw(tag, raw);
        stamp_no_gravity(&mut tag, c.no_gravity);
        self.put_mob_passengers_with(&mut tag, root, restore);
        self.stamp_portal_cooldown(&mut tag, root);
        Some(tag)
    }
    /// `ServerPlayer.saveParentVehicle`: a player riding `vehicle` saves
    /// RootVehicle {Attach: that mount's UUID, Entity: the root vehicle with
    /// its passengers}, only while it is the root's one player passenger
    /// (`Entity.hasExactlyOnePlayerPassenger`); `others` are the vehicles the
    /// other players in the level ride. With the root and the mount's UUID.
    pub(super) fn parent_vehicle_tag(
        &mut self,
        vehicle: Option<u32>,
        others: &[u32],
    ) -> Option<(Tag, u32, [i32; 4])> {
        let vehicle = vehicle?;
        let root = parent_vehicle_root(vehicle, others, |id| self.vehicle_of(id))?;
        let mut entity = self.vehicle_tree_nbt(root)?;
        write_attachments(&mut entity, &self.entity_attachments);
        let attach = self.uuid_for(vehicle);
        Some((root_vehicle_tag(attach, entity), root, attach))
    }
    /// `PlayerList.remove`: the root vehicle and its passengers leave the
    /// world with the player (`setRemoved(UNLOADED_WITH_PLAYER)`). The lifetime
    /// tracker records `reason` for every entity of the tree.
    pub(super) fn remove_vehicle_tree_reason(
        &mut self,
        root: u32,
        reason: horizon_server_mods::tis_lifetime::RemovalReason,
    ) {
        // The mobs `put_mob_passengers` saves under each vehicle of the tree.
        let mounts: Vec<(u32, Option<u32>)> = self
            .mobs
            .iter()
            .filter(|m| m.alive())
            .map(|m| (m.id, m.extra.mount))
            .collect();
        let gone = vehicle_tree(root, &mounts);
        let dim = self.dim.id();
        for &id in &gone {
            let pos = if let Some(m) = self.mobs.iter().find(|m| m.id == id) {
                Some([m.position.x, m.position.y, m.position.z])
            } else if let Some(b) = self.boats.iter().find(|b| b.id == id) {
                Some([b.position.x, b.position.y, b.position.z])
            } else if let Some(c) = self.carts.iter().find(|c| c.id == id) {
                Some([c.position.x, c.position.y, c.position.z])
            } else {
                None
            };
            super::server_mods::lifetime::on_remove(id, dim, reason.clone(), pos);
        }
        self.mobs.retain(|m| !gone.contains(&m.id));
        for &id in &gone {
            self.release_vehicle_container(id);
        }
        self.boats.retain(|b| !gone.contains(&b.id));
        self.carts.retain(|c| !gone.contains(&c.id));
        for g in gone {
            self.forget_entity(g);
        }
    }
    /// The vehicle with this UUID, among the ones in the world.
    pub(super) fn vehicle_by_uuid(&self, uuid: [i32; 4]) -> Option<u32> {
        let id = *self
            .persist
            .uuids
            .iter()
            .find(|(_, u)| **u == uuid)
            .map(|(id, _)| id)?;
        let there = self.mobs.iter().any(|m| m.id == id && m.alive())
            || self.boats.iter().any(|b| b.id == id)
            || self.carts.iter().any(|c| c.id == id);
        there.then_some(id)
    }
    /// A vehicle already in the world that was restored from the player's file
    /// during this load (not any entity whose UUID is remembered).
    fn restored_vehicle(&self, uuid: [i32; 4]) -> Option<u32> {
        if !self.persist.restored.contains(&uuid) {
            return None;
        }
        self.vehicle_by_uuid(uuid)
    }
    /// Vanilla stores the root entity in the player's file, outside chunk entities.
    /// Keep the raw wrapper until attachment succeeds, including unsupported trees.
    pub(super) fn restore_saved_vehicle(
        &mut self,
        uuid: [i32; 4],
        raw: Option<&Tag>,
    ) -> Option<u32> {
        if let Some(id) = self.vehicle_by_uuid(uuid) {
            return Some(id);
        }
        let tag = raw?.get("RootVehicle")?.get("Entity")?.clone();
        let root_uuid = entity_nbt::uuid(&tag)?;
        let kind = entity_nbt::kind(&tag)?;
        if !self.res.mob_types().contains_key(&kind)
            && super::boats::any_boat_wood(&kind).is_none()
            && super::minecarts::CartKind::from_id(&kind).is_none()
        {
            return None;
        }
        let mut spawned_at = None;
        if self.vehicle_by_uuid(root_uuid).is_none() {
            let at = entity_nbt::position(&tag)?;
            let key = (
                (at.x.floor() as i32).div_euclid(16),
                (at.z.floor() as i32).div_euclid(16),
            );
            self.persist.restored.insert(root_uuid);
            self.world.loaded_entities.push((key, vec![tag]));
            self.spawn_loaded_entities();
            spawned_at = Some(at);
        }
        if spawned_at.is_some()
            && let Some(id) = self.vehicle_by_uuid(root_uuid)
        {
            let dim = self.dim.id();
            // The root and every mob passenger loaded with it in its
            // RootVehicle tag spawn with the root's login reason.
            let mounts: Vec<_> = self.mobs.iter().map(|m| (m.id, m.extra.mount)).collect();
            for member in vehicle_tree(id, &mounts) {
                if let Some(m) = self.mobs.iter().find(|m| m.id == member) {
                    let pos = [m.position.x, m.position.y, m.position.z];
                    let name = super::server_mods::lifetime::mob_spawn_name(m);
                    super::server_mods::lifetime::on_mob_spawn(
                        member,
                        &m.kind.id,
                        dim,
                        horizon_server_mods::tis_lifetime::SpawnReason::PlayerLogin,
                        Some(pos),
                        m.persistent,
                        horizon_client::mobs::ai::requires_custom_persistence(m),
                        name.as_deref(),
                    );
                } else if let Some(b) = self.boats.iter().find(|b| b.id == member) {
                    let boat_kind = b.entity_type();
                    super::server_mods::lifetime::on_spawn(
                        member,
                        boat_kind.as_str(),
                        dim,
                        horizon_server_mods::tis_lifetime::SpawnReason::PlayerLogin,
                        Some([b.position.x, b.position.y, b.position.z]),
                    );
                } else if let Some(c) = self.carts.iter().find(|c| c.id == member) {
                    super::server_mods::lifetime::on_spawn(
                        member,
                        c.kind.id(),
                        dim,
                        horizon_server_mods::tis_lifetime::SpawnReason::PlayerLogin,
                        Some([c.position.x, c.position.y, c.position.z]),
                    );
                }
            }
        }
        self.persist.restored.insert(uuid);
        self.vehicle_by_uuid(uuid)
    }
    /// `ServerPlayer.loadAndSpawnParentVehicle`: the ride the player's file
    /// names, once the vehicle is in the world.
    pub(super) fn restore_root_vehicle(&mut self) {
        if self.serving.is_some()
            || self.options.dedicated.is_some()
            || self.riding.is_some()
            || self.player.is_none()
        {
            return;
        }
        let Some(uuid) = self.pending_vehicle else {
            return;
        };
        let raw = self.level.player_extra.clone();
        let Some(id) = self.restore_saved_vehicle(uuid, raw.as_ref()) else {
            return;
        };
        if let Some(Tag::Compound(p)) = &mut self.level.player_extra {
            p.remove(&"RootVehicle".into());
        }
        self.pending_vehicle = None;
        self.riding = Some(id);
    }
    /// A mob's entity tag with the mobs riding it under `Passengers`.
    pub(super) fn mob_tree_nbt(&mut self, i: usize) -> Tag {
        self.mob_tree_nbt_inner(i, false)
    }
    /// A mob's tag for `Entity.teleportCrossDimension`: `restoreFrom` copies
    /// the fields NBT leaves out (a vex's owner) alongside the saved data.
    pub(super) fn mob_tree_nbt_moving(&mut self, i: usize) -> Tag {
        self.mob_tree_nbt_inner(i, true)
    }
    fn mob_tree_nbt_inner(&mut self, i: usize, restore: bool) -> Tag {
        let id = self.mobs[i].id;
        let uuid = self.uuid_for(id);
        // `LivingEntity.addAdditionalSaveData` last-hurt-by fields need the
        // live targets' UUIDs and the mob's portal cooldown, which only the
        // world this game holds knows.
        let (last_hurt_by, last_hurt_by_time, last_hurt_by_player, age) = {
            let m = &self.mobs[i];
            (
                m.ai.last_hurt_by,
                m.ai.last_hurt_by_time,
                m.ai.last_hurt_by_player,
                m.age,
            )
        };
        let mob_hurt_uuid = match last_hurt_by {
            Some(Who::Mob(other)) if other != 0 => Some(self.target_entity_uuid(other)),
            _ => None,
        };
        let unresolved_mob_hurt = if matches!(last_hurt_by, Some(Who::Mob(0))) {
            self.persist
                .raw
                .get(&id)
                .and_then(|t| t.get("last_hurt_by_mob").cloned())
        } else {
            None
        };
        let saved_player_hurt = self
            .persist
            .raw
            .get(&id)
            .and_then(|t| t.get("last_hurt_by_player"))
            .and_then(|t| uuid_from_tag(Some(t)));
        let player_entry = self.last_hurt_by_player.get(&id).copied();
        let player_hurt_uuid =
            if last_hurt_by_player > 0 || matches!(last_hurt_by, Some(Who::Player)) {
                let resolved = match player_entry {
                    Some(conn) => {
                        let guest = conn.and_then(|conn| {
                            self.lan
                                .as_ref()
                                .and_then(|host| host.hub.guest(conn))
                                .map(|g| horizon_client::lan::playerdata::uuid_ints(g.uuid))
                        });
                        match guest {
                            Some(uuid) => uuid,
                            None => self.acting_player_uuid(),
                        }
                    }
                    None => match saved_player_hurt {
                        Some(uuid) => uuid,
                        None => self.acting_player_uuid(),
                    },
                };
                Some(resolved)
            } else {
                None
            };
        let hurt_ticks = (age as i32).saturating_sub(last_hurt_by_time).max(0);
        let cooldown = self.portal_cooldown(id);
        // `NeutralMob.addPersistentAngerSaveData`: the anger ends at an
        // absolute game time, so it goes on while the chunk is unloaded, and
        // the target is the entity the mob is angry at.
        let anger = self.mobs[i].extra.anger;
        self.mobs[i].extra.anger_end = if anger > 0 {
            self.world.game_time + i64::from(anger)
        } else {
            -1
        };
        self.mobs[i].extra.angry_at = if anger > 0 {
            // A wolf keeps its anger's target itself, also once the target
            // is gone (`tame::update_persistent_anger`).
            if self.mobs[i].species() == horizon_client::mobs::Species::Wolf {
                self.mobs[i].extra.angry_at
            } else {
                self.mobs[i].ai.target
            }
        } else {
            None
        };
        let mut tag = entity_nbt::mob_to_nbt(
            &self.mobs[i],
            uuid,
            self.persist.raw.get(&id),
            Some(self.pack.assets.registry),
        );
        if let Tag::Compound(map) = &mut tag {
            map.insert("PortalCooldown".into(), Tag::Int(cooldown));
            if let Some(other_uuid) = mob_hurt_uuid {
                map.insert(
                    "last_hurt_by_mob".into(),
                    Tag::IntArray(other_uuid.to_vec()),
                );
                map.insert("ticks_since_last_hurt_by_mob".into(), Tag::Int(hurt_ticks));
            } else if let Some(uuid) = unresolved_mob_hurt {
                map.insert("last_hurt_by_mob".into(), uuid);
                map.insert("ticks_since_last_hurt_by_mob".into(), Tag::Int(hurt_ticks));
            } else if let Some(player_uuid) = player_hurt_uuid {
                // A player is a LivingEntity: vanilla names them in
                // `last_hurt_by_mob` too, alongside `last_hurt_by_player`.
                map.insert(
                    "last_hurt_by_mob".into(),
                    Tag::IntArray(player_uuid.to_vec()),
                );
                map.insert("ticks_since_last_hurt_by_mob".into(), Tag::Int(hurt_ticks));
            }
            if let Some(player_uuid) = player_hurt_uuid {
                map.insert(
                    "last_hurt_by_player".into(),
                    Tag::IntArray(player_uuid.to_vec()),
                );
                map.insert(
                    "last_hurt_by_player_memory_time".into(),
                    Tag::Int(last_hurt_by_player),
                );
            }
        }
        if restore {
            horizon_client::mobs::vex::add_restore_owner(&self.mobs[i], &mut tag);
        }
        // Entity.saveWithoutId: a passenger's Pos takes its vehicle's X and Z
        // (its own Y stays), so `/data get` and saves show the mounted body
        // where vanilla does.
        if let Some(vehicle) = self.mobs[i].extra.mount {
            let vehicle_pos = self
                .mobs
                .iter()
                .find(|m| m.id == vehicle)
                .map(|m| m.position)
                .or_else(|| {
                    self.boats
                        .iter()
                        .find(|b| b.id == vehicle)
                        .map(|b| b.position)
                })
                .or_else(|| {
                    self.carts
                        .iter()
                        .find(|c| c.id == vehicle)
                        .map(|c| c.position)
                })
                .or_else(|| {
                    self.tnts
                        .iter()
                        .find(|t| t.id == vehicle)
                        .map(|t| t.position)
                });
            if let (Some(vehicle_pos), Tag::Compound(map)) = (vehicle_pos, &mut tag) {
                let y = self.mobs[i].position.y;
                map.insert(
                    "Pos".into(),
                    Tag::List(vec![
                        Tag::Double(vehicle_pos.x.to_bits()),
                        Tag::Double(y.to_bits()),
                        Tag::Double(vehicle_pos.z.to_bits()),
                    ]),
                );
            }
        }
        // `Warden.addAdditionalSaveData`: the listener (`mob_to_nbt`) and the
        // anger, whose suspects are saved by UUID.
        if self.mobs[i].species() == horizon_client::mobs::Species::Warden
            && let Some(anger) = self.mobs[i]
                .extra
                .warden
                .as_ref()
                .map(|st| st.anger.clone())
        {
            let suspect_ids: Vec<u32> = anger
                .suspects()
                .iter()
                .filter_map(|who| match who {
                    horizon_client::mobs::Who::Mob(id) => Some(*id),
                    _ => None,
                })
                .collect();
            for sid in suspect_ids {
                self.uuid_for(sid);
            }
            let bound_guest = self.lan.as_ref().and_then(|host| {
                let conn = host.mob_players.get(&id)?;
                host.hub.guest(*conn).map(|g| g.uuid)
            });
            let player_uuid = match bound_guest {
                Some(uuid) => horizon_client::lan::playerdata::uuid_ints(uuid),
                None => self.acting_player_uuid(),
            };
            let anger_tag = entity_nbt::warden_anger_to_nbt(&anger, |who| match who {
                horizon_client::mobs::Who::Player => Some(player_uuid),
                horizon_client::mobs::Who::Mob(id) => self.persist.uuids.get(&id).copied(),
            });
            if let Tag::Compound(map) = &mut tag {
                map.insert("anger".into(), anger_tag);
            }
        }
        // `NeutralMob.addPersistentAngerSaveData` names the guest a neutral
        // mob answers to (`mob_players`), not the level's single player.
        if self.mobs[i].extra.angry_at == Some(horizon_client::mobs::Who::Player)
            && self.mobs[i].ai.angry_at_ref.is_none()
        {
            let guest_uuid = self.lan.as_ref().and_then(|host| {
                let conn = host.mob_players.get(&id)?;
                host.hub.guest(*conn).map(|g| g.uuid)
            });
            if let Some(uuid) = guest_uuid {
                entity_nbt::set_angry_at_uuid(
                    &mut tag,
                    horizon_client::lan::playerdata::uuid_ints(uuid),
                );
            }
        }
        if horizon_client::mobs::camel::is_camel(self.mobs[i].species())
            && let Tag::Compound(c) = &mut tag
        {
            let tick =
                horizon_client::mobs::camel::synced_pose_tick(&self.mobs[i], self.world.game_time);
            c.insert("LastPoseTick".into(), Tag::Long(tick));
        }
        self.write_leash(&mut tag, i);
        self.put_mob_passengers_with(&mut tag, id, restore);
        tag
    }
    /// Forget an entity that left the world (its UUID and loaded compound).
    pub(super) fn forget_entity(&mut self, id: u32) {
        if let Some(uuid) = self.persist.uuids.remove(&id) {
            self.entity_attachments.remove(&uuid);
        }
        self.persist.raw.remove(&id);
        self.last_hurt_by_player.remove(&id);
    }
    /// Detach a travelling entity without discarding its in-memory attachments.
    pub(super) fn detach_entity(&mut self, id: u32) {
        self.persist.uuids.remove(&id);
        self.persist.raw.remove(&id);
        self.last_hurt_by_player.remove(&id);
    }
    /// The compound a crystal or the dragon was loaded with, found again by type
    /// and position.
    pub(super) fn persist_anon(&self, kind: &str, p: Vec3) -> Option<&Tag> {
        self.persist
            .anon
            .get(&anon_key(kind, p))
            .map(|(_, raw)| raw)
    }
    /// The compound an entity was loaded with (and commands have edited).
    pub(super) fn persist_raw(&self, id: u32) -> Option<&Tag> {
        self.persist.raw.get(&id)
    }
    /// A loaded chest minecart with a loot table: the table rolled now, as
    /// generated containers are (Horizon does not unpack on first open), and
    /// kept to save it again while unchanged. `ContainerEntity` ignores the
    /// saved `Items` when a `LootTable` is present.
    pub(in crate::game) fn roll_cart_loot(&self, cart: &mut super::minecarts::Minecart, tag: &Tag) {
        let Some(table) = horizon_client::save::text(tag.get("LootTable")) else {
            return;
        };
        for slot in &mut cart.items {
            *slot = None;
        }
        if cart.items.is_empty() {
            return;
        }
        let loot = horizon_client::structure_blocks::loot_data(
            &self.options.resources,
            &self.pack_files(),
        );
        let p = cart.position;
        let pos = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        let biome = self.biome_name_at(p).unwrap_or_default();
        let seed = horizon_client::structure_blocks::loot_seed(tag);
        cart.loot = Some(horizon_client::structure_blocks::roll_container(
            &mut cart.items,
            loot.as_deref(),
            table,
            seed,
            pos,
            &biome,
        ));
    }
    /// A loaded chest boat with a loot table: the table rolled now, as
    /// generated containers are (Horizon does not unpack on first open), and
    /// kept to save it again while unchanged. `ContainerEntity` ignores the
    /// saved `Items` when a `LootTable` is present.
    pub(in crate::game) fn roll_boat_loot(&self, boat: &mut super::boats::Boat, tag: &Tag) {
        if !boat.chest {
            return;
        }
        let Some(table) = horizon_client::save::text(tag.get("LootTable")) else {
            return;
        };
        for slot in &mut boat.items {
            *slot = None;
        }
        if boat.items.is_empty() {
            return;
        }
        let loot = horizon_client::structure_blocks::loot_data(
            &self.options.resources,
            &self.pack_files(),
        );
        let p = boat.position;
        let pos = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        let biome = self.biome_name_at(p).unwrap_or_default();
        let seed = horizon_client::structure_blocks::loot_seed(tag);
        boat.loot = Some(horizon_client::structure_blocks::roll_container(
            &mut boat.items,
            loot.as_deref(),
            table,
            seed,
            pos,
            &biome,
        ));
    }
    /// An entity Horizon keeps no compound for (orbs, projectiles, the
    /// crystals and the dragon) still keeps its `Tags`, by entity id, so
    /// `@e[tag=]`, `/tag` and `/data get` see them, and the `Item` a
    /// fireball or a thrown item projectile was loaded with.
    pub(super) fn remember_tags(&mut self, id: u32, tag: &Tag) {
        let mut map = horizon_world::nbt::Compound::new();
        if let Some(tags @ Tag::List(_)) = tag.get("Tags") {
            map.insert("Tags".into(), tags.clone());
        }
        if let Some(item @ Tag::Compound(_)) = tag.get("Item") {
            map.insert("Item".into(), item.clone());
        }
        // Entity.saveWithoutId's optional fields Horizon models nowhere for
        // these entities, kept as loaded (written only when set).
        for key in [
            "Silent",
            "Glowing",
            "Invulnerable",
            "CustomName",
            "CustomNameVisible",
        ] {
            if let Some(v) = tag.get(key) {
                map.insert(key.into(), v.clone());
            }
        }
        if !map.is_empty() {
            self.persist.raw.insert(id, Tag::Compound(map));
        }
    }
    /// The `Tags` of the projectile `add_projectile` just pushed.
    fn remember_last_projectile_tags(&mut self, tag: &Tag) {
        if let Some(id) = self.creatures.projectiles.last().map(|p| p.id) {
            self.remember_tags(id, tag);
        }
    }
    fn remember(&mut self, id: u32, uuid: Option<[i32; 4]>, mut tag: Tag) {
        self.restore_portal_cooldown(id, &tag);
        self.remember_uuid(id, uuid, &tag);
        // `Team` is read, never written: the team keeps its members itself.
        if let Tag::Compound(c) = &mut tag {
            c.remove(&"Team".into());
        }
        self.persist.raw.insert(id, tag);
    }
    /// The UUID entity `id` was loaded with, and the attachments `tag` saved under it.
    pub(super) fn remember_uuid(&mut self, id: u32, uuid: Option<[i32; 4]>, tag: &Tag) {
        if let Some(u) = uuid {
            self.persist.uuids.insert(id, u);
            read_attachments(tag, u, &mut self.entity_attachments);
        }
        self.join_saved_team(id, tag);
    }
    fn join_saved_team(&mut self, id: u32, tag: &Tag) {
        if tag.get("Team").is_some() {
            let name = uuid_text(self.uuid_for(id));
            join_saved_team(&mut self.score.board, &name, tag);
        }
    }
    /// The mob that was loaded or saved with a UUID.
    pub(super) fn mob_by_uuid(&self, uuid: [i32; 4]) -> Option<u32> {
        self.persist
            .uuids
            .iter()
            .find(|(id, u)| **u == uuid && self.mobs.iter().any(|m| m.id == **id))
            .map(|(id, _)| *id)
    }
    /// A mob's UUID, made up for new ones.
    pub(super) fn mob_uuid(&mut self, id: u32) -> [i32; 4] {
        self.uuid_for(id)
    }
    pub(super) fn uuid_for(&mut self, id: u32) -> [i32; 4] {
        *self.persist.uuids.entry(id).or_insert_with(random_uuid)
    }
    /// The UUID an entity target is saved with: a guest's entity id is that
    /// guest's UUID, anything else its saved UUID.
    fn target_entity_uuid(&mut self, id: u32) -> [i32; 4] {
        let guest = self.lan.as_ref().and_then(|host| {
            host.hub
                .guests
                .iter()
                .find(|g| g.entity_id as u32 == id)
                .map(|g| horizon_client::lan::playerdata::uuid_ints(g.uuid))
        });
        guest.unwrap_or_else(|| self.uuid_for(id))
    }
    /// The `Target` UUID a `ShulkerBullet` saves
    /// (`ShulkerBullet.addAdditionalSaveData`): the player's UUID for
    /// `Who::Player`, or the target entity's/guest's UUID for `Who::Mob`.
    pub(super) fn shulker_target_uuid(
        &mut self,
        target: Option<Who>,
        player_uuid: Option<[i32; 4]>,
    ) -> Option<[i32; 4]> {
        match target? {
            Who::Player => player_uuid,
            Who::Mob(id) => Some(self.target_entity_uuid(id)),
        }
    }
    /// `BlockState.CODEC`: a block name or `{id, properties}` (or legacy `{Name, Properties}`).
    pub(super) fn state_from_nbt(&self, tag: &Tag) -> Option<BlockStateId> {
        entity_nbt::state_from_nbt(self.pack.assets.registry, tag)
    }
    pub(in crate::game) fn state_to_nbt(&self, state: BlockStateId) -> Tag {
        entity_nbt::state_to_nbt(self.pack.assets.registry, state)
    }
    /// The live `PortalCooldown` an entity saves: its portal state's remaining
    /// delay, or 0 when it is not in a portal cooldown.
    pub(super) fn portal_cooldown(&self, id: u32) -> i32 {
        self.portals.entities.get(&id).map_or(0, |s| s.cooldown)
    }
    /// Overwrite `PortalCooldown` with the live value when the entity is on a
    /// portal cooldown (Base already writes 0 otherwise).
    pub(super) fn stamp_portal_cooldown(&self, tag: &mut Tag, id: u32) {
        let cooldown = self.portal_cooldown(id);
        if cooldown > 0
            && let Tag::Compound(map) = tag
        {
            map.insert("PortalCooldown".into(), Tag::Int(cooldown));
        }
    }
    /// The entity with this UUID when it is loaded in the level now.
    fn live_id_by_uuid(&self, uuid: [i32; 4]) -> Option<u32> {
        let id = *self
            .persist
            .uuids
            .iter()
            .find(|(_, u)| **u == uuid)
            .map(|(id, _)| id)?;
        self.live_entity_ids().contains(&id).then_some(id)
    }
    /// `LivingEntity.last_hurt_by_mob` loaded as an unresolved target
    /// (`Who::Mob(0)`): once every chunk entity is in, resolve the UUID its
    /// remembered compound names against the live entities.
    fn resolve_last_hurt_by_after_load(&mut self) {
        let live = self.live_entity_ids();
        let mut updates: Vec<(usize, u32)> = Vec::new();
        for (i, m) in self.mobs.iter().enumerate() {
            if !matches!(m.ai.last_hurt_by, Some(Who::Mob(0))) {
                continue;
            }
            let Some(uuid) = self
                .persist
                .raw
                .get(&m.id)
                .and_then(|t| t.get("last_hurt_by_mob"))
                .and_then(|t| uuid_from_tag(Some(t)))
            else {
                continue;
            };
            let target = self
                .persist
                .uuids
                .iter()
                .find(|(id, u)| **u == uuid && live.contains(*id))
                .map(|(id, _)| *id);
            if let Some(target) = target {
                updates.push((i, target));
            }
        }
        for (i, target) in updates {
            self.mobs[i].ai.last_hurt_by = Some(Who::Mob(target));
        }
    }
    /// The entity NBT of every simulated entity in `keys`, plus the unknown
    /// entities kept for them. With `remove`, the entities leave the world
    /// (their chunks unload).
    pub(super) fn entity_chunks(
        &mut self,
        keys: &HashSet<(i32, i32)>,
        remove: bool,
    ) -> Vec<((i32, i32), Vec<Tag>)> {
        let mut out: HashMap<(i32, i32), Vec<Tag>> =
            keys.iter().map(|k| (*k, Vec::new())).collect();
        // Every kind in `entity_lists!` saves itself (`Entity::save_nbt`).
        self.save_every_entity(keys, &mut out);
        if let Some(d) = &self.dragon
            && keys.contains(&chunk_of(d.position))
        {
            let raw = self
                .persist
                .raw
                .get(&d.id)
                .cloned()
                .or_else(|| anon_raw(&self.persist, "minecraft:ender_dragon", d.position));
            let uuid = saved_uuid(&self.persist, d.id);
            out.entry(chunk_of(d.position))
                .or_default()
                // The loaded compound (`remember` keeps it whole) once it has
                // flown from where it was loaded; `to_nbt` keeps the fields it
                // does not model and omits empty optional ones itself.
                .push(d.to_nbt(uuid, raw.as_ref()));
        }
        for c in &self.crystals {
            if keys.contains(&chunk_of(c.position)) {
                let raw = anon_raw(&self.persist, "minecraft:end_crystal", c.position);
                let uuid = saved_uuid(&self.persist, c.id);
                out.entry(chunk_of(c.position)).or_default().push(with_raw(
                    c.to_nbt(uuid, raw.as_ref()),
                    self.persist.raw.get(&c.id),
                ));
            }
        }
        // EyeOfEnder.addAdditionalSaveData: the base fields and the Item; its
        // target, life and survive flag are not saved in 1.21.5.
        for eye in &self.end.eyes {
            let at = Vec3::new(eye.position.x, eye.position.y, eye.position.z);
            if keys.contains(&chunk_of(at)) {
                let motion = Vec3::new(eye.velocity.x, eye.velocity.y, eye.velocity.z);
                let uuid = self
                    .persist
                    .uuids
                    .get(&eye.id)
                    .copied()
                    .unwrap_or_else(random_uuid);
                let tag = entity_nbt::eye_of_ender_to_nbt(
                    at,
                    motion,
                    [0.0, 0.0],
                    uuid,
                    self.persist.raw.get(&eye.id),
                );
                out.entry(chunk_of(at))
                    .or_default()
                    .push(with_raw(tag, self.persist.raw.get(&eye.id)));
            }
        }
        for s in &self.ominous_spawners {
            let at = Vec3::new(s.position[0], s.position[1], s.position[2]);
            if keys.contains(&chunk_of(at)) {
                let tag = entity_nbt::ominous_item_spawner_to_nbt(
                    &s.item,
                    at,
                    s.spawn_item_after,
                    self.persist.uuids.get(&s.id).copied().unwrap_or(s.uuid),
                    s.raw.as_deref(),
                );
                out.entry(chunk_of(at)).or_default().push(tag);
            }
        }
        for f in &self.item_frames {
            let (lo, hi) = f.bounds();
            let at = Vec3::new(
                (lo[0] + hi[0]) / 2.0,
                (lo[1] + hi[1]) / 2.0,
                (lo[2] + hi[2]) / 2.0,
            );
            if keys.contains(&chunk_of(at)) {
                let uuid = self
                    .persist
                    .uuids
                    .get(&f.id)
                    .copied()
                    .unwrap_or_else(random_uuid);
                let tag = entity_nbt::item_frame_to_nbt(f, uuid, self.persist.raw.get(&f.id));
                out.entry(chunk_of(at)).or_default().push(tag);
            }
        }
        for c in &self.cushions {
            if keys.contains(&chunk_of(c.position)) {
                let uuid = self
                    .persist
                    .uuids
                    .get(&c.id)
                    .copied()
                    .unwrap_or_else(random_uuid);
                let tag = entity_nbt::cushion_to_nbt(c, uuid, self.persist.raw.get(&c.id));
                out.entry(chunk_of(c.position)).or_default().push(tag);
            }
        }
        for p in &self.paintings {
            let at = painting_center(p);
            if keys.contains(&chunk_of(at)) {
                let uuid = self
                    .persist
                    .uuids
                    .get(&p.id)
                    .copied()
                    .unwrap_or_else(random_uuid);
                let tag = entity_nbt::painting_to_nbt(p, uuid, self.persist.raw.get(&p.id));
                out.entry(chunk_of(at)).or_default().push(tag);
            }
        }
        for f in &self.fangs.list {
            let at = Vec3::new(f.pos[0], f.pos[1], f.pos[2]);
            if keys.contains(&chunk_of(at)) {
                let uuid = self
                    .persist
                    .uuids
                    .get(&f.id)
                    .copied()
                    .unwrap_or_else(random_uuid);
                out.entry(chunk_of(at))
                    .or_default()
                    .push(self.fangs_to_nbt(f, uuid));
            }
        }
        // AreaEffectCloud.addAdditionalSaveData: dragon breath and lingering potion clouds.
        let clouds: Vec<(u32, Vec3)> = self
            .breath_clouds
            .iter()
            .map(|c| (c.id, Vec3::new(c.at[0], c.at[1], c.at[2])))
            .filter(|(_, at)| keys.contains(&chunk_of(*at)))
            .collect();
        for (id, at) in clouds {
            if let Some(mut tag) = self.entity_nbt(super::commands::Target::Cloud(id)) {
                if let (Tag::Compound(c), Some(cloud)) = (
                    &mut tag,
                    self.breath_clouds
                        .iter()
                        .find(|c| c.id == id)
                        .and_then(|c| c.potion.as_ref()),
                ) {
                    cloud.fill_save_data(c);
                }
                out.entry(chunk_of(at)).or_default().push(tag);
            }
        }
        for o in &self.others {
            if keys.contains(&chunk_of(o.position)) {
                let uuid = self
                    .persist
                    .uuids
                    .get(&o.id)
                    .copied()
                    .unwrap_or_else(random_uuid);
                let tag = self.other_to_nbt(o, uuid);
                out.entry(chunk_of(o.position)).or_default().push(tag);
            }
        }
        // `PersistentEntitySectionManager.storeChunkSections`: section by
        // section (stable, so each keeps the order its kinds joined in).
        for tags in out.values_mut() {
            tags.sort_by_cached_key(section_order);
        }
        for key in keys {
            let unknown = if remove {
                self.persist.unknown.remove(key)
            } else {
                self.persist.unknown.get(key).cloned()
            };
            if let Some(list) = unknown {
                out.entry(*key).or_default().extend(list);
            }
        }
        // Live portal cooldowns: every saved entity (passengers included) on a
        // portal cooldown writes it by UUID.
        let portal_cooldowns: HashMap<[i32; 4], i32> = self
            .persist
            .uuids
            .iter()
            .filter_map(|(&id, &uuid)| {
                self.portals
                    .entities
                    .get(&id)
                    .map(|s| s.cooldown)
                    .filter(|&c| c > 0)
                    .map(|c| (uuid, c))
            })
            .collect();
        for tags in out.values_mut() {
            for tag in tags {
                write_attachments(tag, &self.entity_attachments);
                if !portal_cooldowns.is_empty() {
                    stamp_portal_cooldown_tree(tag, &portal_cooldowns);
                }
            }
        }
        if remove {
            let gone = |p: Vec3| keys.contains(&chunk_of(p));
            let mut removed: Vec<u32> = Vec::new();
            let dim = self.dim.id();
            // TIS has no chunk-unload removal reason (its per-entity tracker state
            // is on the entity object and does not survive an unload either): use
            // Other so a tracked entity never leaks in the glue's tracked map.
            // A later reload from NBT starts untracked, as its track id is not saved.
            let record_removed = |id: u32, pos: Option<[f64; 3]>| {
                super::server_mods::lifetime::on_remove(
                    id,
                    dim,
                    horizon_server_mods::tis_lifetime::RemovalReason::Other,
                    pos,
                );
            };
            let riding = self.riding;
            self.boats.retain(|b| {
                let keep = !gone(b.position) || Some(b.id) == riding;
                if !keep {
                    record_removed(b.id, Some([b.position.x, b.position.y, b.position.z]));
                    removed.push(b.id);
                }
                keep
            });
            self.crystals.retain(|c| {
                let keep = !gone(c.position);
                if !keep {
                    record_removed(c.id, Some([c.position.x, c.position.y, c.position.z]));
                }
                keep
            });
            self.breath_clouds.retain(|c| {
                let keep = !gone(Vec3::new(c.at[0], c.at[1], c.at[2]));
                if !keep {
                    record_removed(c.id, Some(c.at));
                }
                keep
            });
            self.ominous_spawners.retain(|s| {
                let keep = !gone(Vec3::new(s.position[0], s.position[1], s.position[2]));
                if !keep {
                    record_removed(s.id, Some(s.position));
                }
                keep
            });
            if self.dragon.as_ref().is_some_and(|d| gone(d.position)) {
                if let Some(d) = &self.dragon {
                    record_removed(d.id, Some([d.position.x, d.position.y, d.position.z]));
                }
                self.dragon = None;
            }
            self.carts.retain(|c| {
                let keep = !gone(c.position) || Some(c.id) == riding;
                if !keep {
                    record_removed(c.id, Some([c.position.x, c.position.y, c.position.z]));
                    removed.push(c.id);
                }
                keep
            });
            self.fangs.list.retain(|f| {
                let keep = !gone(Vec3::new(f.pos[0], f.pos[1], f.pos[2]));
                if !keep {
                    record_removed(f.id, Some(f.pos));
                    removed.push(f.id);
                }
                keep
            });
            self.others.retain(|o| {
                let keep = !gone(o.position);
                if !keep {
                    record_removed(o.id, Some([o.position.x, o.position.y, o.position.z]));
                    removed.push(o.id);
                }
                keep
            });
            self.armor_stands.retain(|a| {
                let keep = !gone(a.position);
                if !keep {
                    record_removed(a.id, Some([a.position.x, a.position.y, a.position.z]));
                    removed.push(a.id);
                }
                keep
            });
            self.item_frames.retain(|f| {
                let (lo, hi) = f.bounds();
                let keep = !gone(Vec3::new(
                    (lo[0] + hi[0]) / 2.0,
                    (lo[1] + hi[1]) / 2.0,
                    (lo[2] + hi[2]) / 2.0,
                ));
                if !keep {
                    record_removed(
                        f.id,
                        Some([
                            (lo[0] + hi[0]) / 2.0,
                            (lo[1] + hi[1]) / 2.0,
                            (lo[2] + hi[2]) / 2.0,
                        ]),
                    );
                    removed.push(f.id);
                }
                keep
            });
            self.paintings.retain(|p| {
                let center = painting_center(p);
                let keep = !gone(center);
                if !keep {
                    record_removed(p.id, Some([center.x, center.y, center.z]));
                    removed.push(p.id);
                }
                keep
            });
            self.cushions.retain(|c| {
                let keep = !gone(c.position);
                if !keep {
                    record_removed(c.id, Some([c.position.x, c.position.y, c.position.z]));
                    removed.push(c.id);
                }
                keep
            });
            // Riders leave with their root vehicle, a boat's with the boat and
            // a primed TNT's with the TNT.
            let leaving: HashSet<u32> = (0..self.mobs.len())
                .filter(|&i| {
                    let r = self.mob_root(i);
                    match self.mobs[r].extra.mount {
                        Some(v) if removed.contains(&v) => true,
                        Some(v) if self.boats.iter().any(|b| b.id == v) => false,
                        Some(v) if self.tnts.iter().any(|t| t.id == v) => self
                            .tnts
                            .iter()
                            .find(|t| t.id == v)
                            .is_some_and(|t| gone(t.position)),
                        _ => gone(self.mobs[r].position),
                    }
                })
                .map(|i| self.mobs[i].id)
                .collect();
            self.mobs.retain(|m| {
                let keep = !leaving.contains(&m.id);
                if !keep {
                    record_removed(m.id, Some([m.position.x, m.position.y, m.position.z]));
                    removed.push(m.id);
                }
                keep
            });
            self.dropped.retain(|e| {
                let keep = !gone(e.position);
                if !keep {
                    record_removed(e.id, Some([e.position.x, e.position.y, e.position.z]));
                    removed.push(e.id);
                }
                keep
            });
            self.orbs.retain(|o| {
                let keep = !gone(o.position);
                if !keep {
                    record_removed(o.id, Some([o.position.x, o.position.y, o.position.z]));
                }
                keep
            });
            self.end.eyes.retain(|e| {
                let keep = !gone(Vec3::new(e.position.x, e.position.y, e.position.z));
                if !keep {
                    record_removed(e.id, Some([e.position.x, e.position.y, e.position.z]));
                    removed.push(e.id);
                }
                keep
            });
            // Unloaded with their chunk: PersistentEntitySectionManager.stopTracking.
            self.native_leaves_flush();
            // the ones saved with the chunk go with it (a trident too, unsaved).
            self.creatures.projectiles.retain(|p| {
                let leaves = entity_nbt::saved_with_chunk(p) || p.arrow.is_some();
                let keep = !leaves || !gone(p.position);
                if !keep {
                    super::server_mods::loggers::projectile_finish(p.id);
                    record_removed(p.id, Some([p.position.x, p.position.y, p.position.z]));
                }
                keep
            });
            self.falling.retain(|f| {
                let keep = !gone(f.position);
                if !keep {
                    super::server_mods::loggers::falling_finish(f.id);
                    record_removed(f.id, Some([f.position.x, f.position.y, f.position.z]));
                }
                keep
            });
            self.rockets.retain(|r| {
                let keep = !gone(r.position);
                if !keep {
                    record_removed(r.id, Some([r.position.x, r.position.y, r.position.z]));
                }
                keep
            });
            self.tridents.retain(|t| {
                let keep = !gone(t.position);
                if !keep {
                    super::server_mods::loggers::projectile_finish(t.id);
                    record_removed(t.id, Some([t.position.x, t.position.y, t.position.z]));
                }
                keep
            });
            self.tnts.retain(|t| {
                let keep = !gone(t.position);
                if !keep {
                    record_removed(t.id, Some([t.position.x, t.position.y, t.position.z]));
                }
                keep
            });
            self.persist
                .anon
                .retain(|_, (at, _)| !keys.contains(&chunk_of(*at)));
            for id in removed {
                self.forget_entity(id);
            }
        }
        out.into_iter().collect()
    }
    /// Write the entities of every resident chunk (an autosave or quit).
    /// Without `wait` (the autosave) they are written on the region writer
    /// meanwhile: `PersistentEntitySectionManager.autoSave` stores them
    /// without `saveAll`'s flush.
    pub(super) fn save_entities(&mut self, wait: bool) -> Result<()> {
        self.spawn_loaded_entities();
        let keys: HashSet<(i32, i32)> = self.world.chunks.keys().copied().collect();
        let chunks = self.entity_chunks(&keys, false);
        self.prune_entity_memory();
        if wait {
            self.save.save_entities(chunks)
        } else {
            self.save.save_entities_later(chunks)
        }
    }
    /// The ids of every entity in the level now.
    fn live_entity_ids(&self) -> HashSet<u32> {
        use super::entity::{Entity as _, entity_lists_of, for_each_entity};
        let mut alive: HashSet<u32> = self.entity_ids_off_walk().collect();
        for_each_entity!(entity_lists_of!(self), entity => {
            alive.insert(entity.id());
        });
        alive.extend(self.end.eyes.iter().map(|e| e.id));
        alive
    }
    /// `ServerLevel.EntityCallbacks.onDestroyed` → `Scoreboard.entityRemoved`
    /// for every kind of entity, not only the mobs `score_entity_removed`
    /// covers as they die: an item picked up or killed, an expired cloud, a
    /// discarded projectile leaves the board and its team. Unloaded and
    /// travelling entities leave `persist.uuids` first (`forget_entity`,
    /// `detach_entity`), so they keep their scores, as vanilla's do. Once a
    /// tick, so a command in the same tick still sees them; nothing to do
    /// while no entity holds a score or a team.
    pub(super) fn score_destroyed_entities(&mut self) {
        let board = &self.score.board;
        let held: HashSet<[i32; 4]> = board
            .scores
            .keys()
            .map(String::as_str)
            .chain(board.team_members())
            .filter(|holder| holder.len() == 36)
            .filter_map(uuid_from_text)
            .collect();
        if held.is_empty() {
            return;
        }
        let candidates: Vec<(u32, [i32; 4])> = self
            .persist
            .uuids
            .iter()
            .filter(|(_, uuid)| held.contains(*uuid))
            .map(|(&id, &uuid)| (id, uuid))
            .collect();
        if candidates.is_empty() {
            return;
        }
        let alive = self.live_entity_ids();
        for (id, uuid) in candidates {
            if !alive.contains(&id) {
                self.score.board.entity_removed(&uuid_text(uuid));
            }
        }
    }
    pub(super) fn prune_entity_memory(&mut self) {
        // Forget entities that no longer exist.
        let alive = self.live_entity_ids();
        for (id, uuid) in &self.persist.uuids {
            if !alive.contains(id) {
                self.entity_attachments.remove(uuid);
            }
        }
        self.persist.uuids.retain(|id, _| alive.contains(id));
        self.persist.raw.retain(|id, _| alive.contains(id));
    }
    /// The connection of the guest in this level whose UUID is `uuid`.
    pub(super) fn guest_conn_by_uuid(&self, uuid: [i32; 4]) -> Option<u32> {
        let ints = horizon_client::lan::playerdata::uuid_ints;
        self.lan
            .as_ref()?
            .hub
            .guests
            .iter()
            .find(|g| ints(g.uuid) == uuid)
            .map(|g| g.conn)
    }
    /// Whether `uuid` is this game's/acting player's own.
    pub(super) fn is_local_player_uuid(&self, uuid: [i32; 4]) -> bool {
        self.lan_acting_uuid
            .map(horizon_client::lan::playerdata::uuid_ints)
            == Some(uuid)
            || self.level.player_uuid == Some(uuid)
            || entity_nbt::player_uuid() == uuid
    }
    /// A loaded projectile's `Owner`: a connected guest, else a mob by UUID.
    pub(super) fn claim_owner(&self, p: &mut horizon_client::projectiles::Projectile) {
        let Some(uuid) = p.owner_uuid else {
            return;
        };
        let guest = self.lan.as_ref().and_then(|host| {
            let ints = horizon_client::lan::playerdata::uuid_ints;
            host.hub
                .guests
                .iter()
                .find(|g| ints(g.uuid) == uuid)
                .map(|g| g.conn)
        });
        if guest.is_some() {
            (p.owner, p.guest) = (Some(Who::Player), guest);
        } else if p.owner.is_none() {
            p.owner = self.mob_by_uuid(uuid).map(Who::Mob);
        }
    }
    /// Save and remove the entities of chunks that unloaded.
    pub(super) fn unload_entities(&mut self, unloaded: &[Arc<Chunk>]) {
        if unloaded.is_empty() {
            return;
        }
        self.spawn_loaded_entities();
        let keys: HashSet<(i32, i32)> = unloaded.iter().map(|c| (c.x, c.z)).collect();
        let chunks = self.entity_chunks(&keys, true);
        let counts: Vec<_> = chunks
            .iter()
            .map(|(key, entities)| (*key, entities.len()))
            .collect();
        if let Err(e) = self.save.save_entities_later(chunks) {
            log::warn!("Horizon: failed to save entities: {e}");
        }
        for (chunk, count) in counts {
            self.native_entities_unload(self.dim.id(), [chunk.0, chunk.1], count);
        }
    }
}
impl Game<'_> {
    /// `Entity::save_nbt` for a mob: a rider is saved inside its root vehicle,
    /// in the root's chunk; a boat's or cart's passengers inside the vehicle.
    pub(super) fn save_mob(
        &mut self,
        i: usize,
        keys: &HashSet<ChunkKey>,
    ) -> Option<(ChunkKey, Tag)> {
        let m = &self.mobs[i];
        let saves = self.mob_root(i) == i
            && m.extra.mount.is_none_or(|v| {
                self.boats.iter().all(|b| b.id != v)
                    && self.carts.iter().all(|c| c.id != v)
                    && self.tnts.iter().all(|t| t.id != v)
            })
            && keys.contains(&chunk_of(m.position))
            // `Entity.shouldBeSaved` never looks at health: a body in its
            // death animation is saved (#14805).
            && !m.removed;
        saves.then(|| (chunk_of(self.mobs[i].position), self.mob_tree_nbt(i)))
    }
    pub(super) fn save_item(
        &mut self,
        i: usize,
        keys: &HashSet<ChunkKey>,
    ) -> Option<(ChunkKey, Tag)> {
        let at = self.dropped[i].position;
        keys.contains(&chunk_of(at)).then(|| {
            let id = self.dropped[i].id;
            let uuid = self.uuid_for(id);
            let mut tag =
                entity_nbt::item_entity_to_nbt(&self.dropped[i], uuid, self.persist.raw.get(&id));
            self.stamp_portal_cooldown(&mut tag, id);
            (chunk_of(at), tag)
        })
    }
    pub(super) fn save_orb(
        &mut self,
        i: usize,
        keys: &HashSet<ChunkKey>,
    ) -> Option<(ChunkKey, Tag)> {
        let o = &self.orbs[i];
        keys.contains(&chunk_of(o.position)).then(|| {
            let raw = anon_raw(&self.persist, "minecraft:experience_orb", o.position);
            let uuid = saved_uuid(&self.persist, o.id);
            let mut tag = with_raw(
                with_raw(
                    entity_nbt::orb_to_nbt_loaded(o, uuid, raw.as_ref()),
                    raw.as_ref(),
                ),
                self.persist.raw.get(&o.id),
            );
            let id = o.id;
            self.stamp_portal_cooldown(&mut tag, id);
            (chunk_of(o.position), tag)
        })
    }
    pub(super) fn save_projectile(
        &mut self,
        i: usize,
        keys: &HashSet<ChunkKey>,
    ) -> Option<(ChunkKey, Tag)> {
        let bullet_target = match &self.creatures.projectiles[i].kind {
            horizon_client::projectiles::ProjectileKind::ShulkerBullet { target, .. } => *target,
            _ => None,
        };
        let player_uuid =
            (bullet_target == Some(Who::Player)).then(|| self.level.ensure_player_uuid());
        let target_uuid = self.shulker_target_uuid(bullet_target, player_uuid);
        let p = &self.creatures.projectiles[i];
        if !keys.contains(&chunk_of(p.position)) || !entity_nbt::saved_with_chunk(p) {
            return None;
        }
        let owner = p.owner_uuid;
        let stored_raw = self.persist.raw.get(&p.id).cloned();
        let raw = stored_raw.or_else(|| anon_raw(&self.persist, p.kind.id(), p.position));
        let uuid = saved_uuid(&self.persist, p.id);
        let in_block = p
            .arrow
            .as_ref()
            .and_then(|a| a.last_state)
            .map(|s| self.state_to_nbt(s));
        let tag = entity_nbt::arrow_to_nbt(p, uuid, owner, in_block, raw.as_ref())
            .or_else(|| entity_nbt::fireball_to_nbt(p, uuid, owner, raw.as_ref()))
            .or_else(|| entity_nbt::throwable_to_nbt(p, uuid, owner, raw.as_ref()))
            .or_else(|| {
                entity_nbt::spit_or_bullet_to_nbt(p, uuid, owner, target_uuid, raw.as_ref())
            })?;
        // HasBeenShot is modeled for these projectiles. The generic raw
        // overlay also serves entity types whose shot flag is still opaque.
        let shot = tag.get("HasBeenShot").cloned();
        let mut tag = with_raw(tag, self.persist.raw.get(&p.id));
        if let (Some(shot), Tag::Compound(map)) = (shot, &mut tag) {
            map.insert("HasBeenShot".into(), shot);
        }
        let id = p.id;
        self.stamp_portal_cooldown(&mut tag, id);
        Some((chunk_of(p.position), tag))
    }
    /// `FallingBlockEntity.addAdditionalSaveData` over the charged base keys
    /// and the live fields, including the loaded compound's unmodelled data.
    pub(super) fn falling_to_nbt(
        &self,
        f: &FallingBlock,
        uuid: [i32; 4],
        raw: Option<&Tag>,
    ) -> Tag {
        let state = self.state_to_nbt(f.state);
        let tag = entity_nbt::falling_block_to_nbt_full_loaded(
            &entity_nbt::FallingBlockSave {
                state,
                position: f.position,
                motion: f.velocity,
                rotation: f.rotation,
                on_ground: f.on_ground,
                time: f.age,
                drop_item: f.drop_item,
                damage: f.damage,
                fall_distance: f.fall_distance,
                tile_entity_data: f.tile_entity_data.as_ref(),
                uuid,
            },
            raw,
        );
        let mut tag = with_raw(tag, raw);
        if let Tag::Compound(fields) = &mut tag {
            fields.insert("PortalCooldown".into(), Tag::Int(f.portal.cooldown));
            if f.no_gravity {
                fields.insert("NoGravity".into(), Tag::Byte(1));
            } else {
                fields.remove(&"NoGravity".into());
            }
        }
        tag
    }
    pub(super) fn save_falling(
        &mut self,
        i: usize,
        keys: &HashSet<ChunkKey>,
    ) -> Option<(ChunkKey, Tag)> {
        let f = &self.falling[i];
        if !keys.contains(&chunk_of(f.position)) {
            return None;
        }
        let raw = match &f.saved {
            Some(saved) => Some(saved.1.clone()),
            None => anon_raw(&self.persist, "minecraft:falling_block", f.position),
        };
        let uuid = saved_uuid(&self.persist, f.id);
        let tag = self.falling_to_nbt(f, uuid, raw.as_ref());
        Some((chunk_of(f.position), tag))
    }
    pub(super) fn save_rocket(
        &mut self,
        i: usize,
        keys: &HashSet<ChunkKey>,
    ) -> Option<(ChunkKey, Tag)> {
        let (id, at) = (self.rockets[i].id, self.rockets[i].position);
        keys.contains(&chunk_of(at)).then(|| {
            let uuid = self.uuid_for(id);
            let mut tag =
                self.rockets[i].to_nbt(uuid, self.level.player_uuid, self.persist.raw.get(&id));
            self.stamp_portal_cooldown(&mut tag, id);
            (chunk_of(at), tag)
        })
    }
    pub(super) fn save_trident(
        &mut self,
        i: usize,
        keys: &HashSet<ChunkKey>,
    ) -> Option<(ChunkKey, Tag)> {
        let (id, at) = (self.tridents[i].id, self.tridents[i].position);
        keys.contains(&chunk_of(at)).then(|| {
            let uuid = self.uuid_for(id);
            let mut tag = self.tridents[i].to_nbt(uuid, self.persist.raw.get(&id));
            self.stamp_portal_cooldown(&mut tag, id);
            (chunk_of(at), tag)
        })
    }
    pub(super) fn save_tnt(
        &mut self,
        i: usize,
        keys: &HashSet<ChunkKey>,
    ) -> Option<(ChunkKey, Tag)> {
        let (id, at) = (self.tnts[i].id, self.tnts[i].position);
        keys.contains(&chunk_of(at)).then(|| {
            let uuid = self.uuid_for(id);
            let mut tag = {
                let t = &self.tnts[i];
                entity_nbt::tnt_to_nbt(
                    t.position,
                    t.velocity,
                    t.on_ground,
                    t.fuse,
                    t.power,
                    t.block_state_nbt(self.pack.assets.registry),
                    t.rotation,
                    uuid,
                    self.persist.raw.get(&id),
                )
            };
            self.put_mob_passengers(&mut tag, id);
            self.stamp_portal_cooldown(&mut tag, id);
            (chunk_of(at), tag)
        })
    }
    /// The save of a boat (base fields, chest items and the loot table when
    /// still unopened, live `NoGravity` and portal cooldown), before passengers
    /// and the lead are added.
    pub(super) fn boat_save_tag(&self, b: &super::boats::Boat, uuid: [i32; 4]) -> Tag {
        let raw = self.persist.raw.get(&b.id);
        let tag = entity_nbt::boat_to_nbt(
            &b.entity_type(),
            b.position,
            b.velocity,
            [b.yaw, b.pitch],
            uuid,
            raw,
            b.chest.then_some(&b.items[..]),
        );
        let mut tag = with_raw(tag, raw);
        stamp_no_gravity(&mut tag, b.no_gravity);
        if let Tag::Compound(map) = &mut tag {
            let restored = b.chest && b.loot.as_ref().is_some_and(|l| l.restore(map));
            if !restored {
                map.remove(&"LootTable".into());
                map.remove(&"LootTableSeed".into());
            }
            let cooldown = self.portal_cooldown(b.id);
            if cooldown > 0 {
                map.insert("PortalCooldown".into(), Tag::Int(cooldown));
            }
        }
        tag
    }
    pub(super) fn save_boat(
        &mut self,
        i: usize,
        keys: &HashSet<ChunkKey>,
    ) -> Option<(ChunkKey, Tag)> {
        let b = &self.boats[i];
        let (id, at) = (b.id, b.position);
        if !keys.contains(&chunk_of(at)) {
            return None;
        }
        let uuid = self.saved_uuid_or_random(id);
        let mut tag = self.boat_save_tag(b, uuid);
        self.put_mob_passengers(&mut tag, id);
        // AbstractBoat.addAdditionalSaveData: the lead's holder.
        self.write_boat_leash(&mut tag, i);
        self.stamp_portal_cooldown(&mut tag, id);
        Some((chunk_of(at), tag))
    }
    pub(super) fn save_cart(
        &mut self,
        i: usize,
        keys: &HashSet<ChunkKey>,
    ) -> Option<(ChunkKey, Tag)> {
        let (id, at) = (self.carts[i].id, self.carts[i].position);
        if !keys.contains(&chunk_of(at)) {
            return None;
        }
        let uuid = self.saved_uuid_or_random(id);
        let raw = self.persist.raw.get(&id);
        let tag = self.carts[i].to_nbt(uuid, raw);
        let mut tag = with_raw(tag, raw);
        stamp_no_gravity(&mut tag, self.carts[i].no_gravity);
        self.put_mob_passengers(&mut tag, id);
        self.stamp_portal_cooldown(&mut tag, id);
        Some((chunk_of(at), tag))
    }
    pub(super) fn save_armor_stand(
        &mut self,
        i: usize,
        keys: &HashSet<ChunkKey>,
    ) -> Option<(ChunkKey, Tag)> {
        let a = &self.armor_stands[i];
        keys.contains(&chunk_of(a.position)).then(|| {
            let uuid = self.saved_uuid_or_random(a.id);
            let mut tag = entity_nbt::armor_stand_to_nbt(a, uuid, self.persist.raw.get(&a.id));
            let id = a.id;
            self.stamp_portal_cooldown(&mut tag, id);
            (chunk_of(a.position), tag)
        })
    }
    /// The UUID kept for `id`, or a new one that is not remembered (what a
    /// saved vehicle or stand gets when it never had one).
    fn saved_uuid_or_random(&self, id: u32) -> [i32; 4] {
        self.persist
            .uuids
            .get(&id)
            .copied()
            .unwrap_or_else(random_uuid)
    }
}

/// A chunk's key, as `chunk_of` gives it.
pub(super) type ChunkKey = (i32, i32);

/// The raw compound kept for an entity loaded at `at`, found by kind and position.
fn anon_raw(persist: &EntityMemory, kind: &str, at: Vec3) -> Option<Tag> {
    persist
        .anon
        .get(&anon_key(kind, at))
        .map(|(_, raw)| raw.clone())
}
/// The UUID entity `id` was loaded with or given, else a new one for this save.
fn saved_uuid(persist: &EntityMemory, id: u32) -> [i32; 4] {
    persist.uuids.get(&id).copied().unwrap_or_else(random_uuid)
}

/// Only a mob is finalized; another entity drops the request.
fn strip_finalize(tag: &mut Tag) {
    if let Tag::Compound(c) = tag {
        c.remove(&"horizon:finalize".into());
    }
}
/// `riders` under `tag`'s `Passengers`, after the passengers it kept from
/// loading (`Entity.saveWithoutId`).
pub(super) fn add_passengers(tag: &mut Tag, riders: Vec<Tag>) {
    if let Tag::Compound(c) = tag {
        let mut list = match c.get(&"Passengers".into()) {
            Some(Tag::List(l)) => l.clone(),
            _ => Vec::new(),
        };
        list.extend(riders);
        if list.is_empty() {
            c.remove(&"Passengers".into());
        } else {
            c.insert("Passengers".into(), Tag::List(list));
        }
    }
}
/// `Entity.getRootVehicle`: up the vehicles `vehicle_of` gives, from `id`.
fn root_vehicle(id: u32, vehicle_of: impl Fn(u32) -> Option<u32>) -> u32 {
    let mut root = id;
    // A bound against a loop of mounts.
    for _ in 0..16 {
        match vehicle_of(root) {
            Some(v) if v != root => root = v,
            _ => break,
        }
    }
    root
}
/// `ServerPlayer.saveParentVehicle`'s root: that of `vehicle`, while no
/// other player rides its tree (`Entity.hasExactlyOnePlayerPassenger`);
/// `others` are the vehicles the other players ride.
fn parent_vehicle_root(
    vehicle: u32,
    others: &[u32],
    vehicle_of: impl Fn(u32) -> Option<u32>,
) -> Option<u32> {
    let root = root_vehicle(vehicle, &vehicle_of);
    let shared = others.iter().any(|&o| root_vehicle(o, &vehicle_of) == root);
    (!shared).then_some(root)
}
/// RootVehicle {Attach: the mount's UUID, Entity: the root's tree}.
fn root_vehicle_tag(attach: [i32; 4], entity: Tag) -> Tag {
    Tag::compound([
        ("Attach", Tag::IntArray(attach.to_vec())),
        ("Entity", entity),
    ])
}
/// `Entity.getPassengersAndSelf` of `root`, from each rider's mount.
pub(super) fn vehicle_tree(root: u32, mounts: &[(u32, Option<u32>)]) -> Vec<u32> {
    let mut tree = vec![root];
    let mut k = 0;
    while k < tree.len() {
        let v = tree[k];
        let riders: Vec<u32> = mounts
            .iter()
            .filter(|(id, m)| *m == Some(v) && !tree.contains(id))
            .map(|(id, _)| *id)
            .collect();
        tree.extend(riders);
        k += 1;
    }
    tree
}

/// Only a Mob or an AbstractBoat is Leashable: any other kind never reads
/// `leash`, so a summoned or loaded tag must not be kept and saved.
fn drop_unleashable_leash(tag: &mut Tag, kind: &str, is_mob: bool) {
    if !is_mob
        && super::boats::any_boat_wood(kind).is_none()
        && let Tag::Compound(c) = tag
    {
        c.remove(&"leash".into());
    }
}
/// `Entity.load`: a string `Team` adds the entity (`name`, its UUID) to that
/// team when the scoreboard has it; else vanilla only logs a warning.
fn join_saved_team(board: &mut Scoreboard, name: &str, tag: &Tag) -> bool {
    let Some(team) = text(tag.get("Team")) else {
        return false;
    };
    if board.team(&team).is_none() {
        log::warn!("Unable to add mob to team \"{team}\" (that team probably doesn't exist)");
        return false;
    }
    board.add_to_team(name, &team);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUNT: [i32; 4] = [1, 2, 3, 4];

    #[test]
    fn a_saved_team_is_joined_only_when_the_scoreboard_has_it() {
        let mut board = Scoreboard::default();
        board.add_team("red");
        let with_team = |team: &str| {
            let mut t = entity("minecraft:zombie");
            if let Tag::Compound(c) = &mut t {
                c.insert("Team".into(), Tag::String(team.into()));
            }
            t
        };
        let name = "00000001-0002-0003-0004-000000000005";
        assert!(join_saved_team(&mut board, name, &with_team("red")));
        assert_eq!(
            board.players_team(name).map(|t| t.name.as_str()),
            Some("red")
        );
        // A team the scoreboard doesn't have is ignored, and the entity
        // stays on its team.
        assert!(!join_saved_team(&mut board, name, &with_team("blue")));
        assert_eq!(
            board.players_team(name).map(|t| t.name.as_str()),
            Some("red")
        );
        assert!(!join_saved_team(
            &mut board,
            "other",
            &entity("minecraft:zombie")
        ));
        assert!(board.players_team("other").is_none());
    }

    #[test]
    fn only_mobs_and_boats_keep_a_leash_tag() {
        let with_leash = |kind: &str| {
            let mut t = entity(kind);
            if let Tag::Compound(c) = &mut t {
                c.insert("leash".into(), Tag::IntArray(vec![6, 100, 0]));
            }
            t
        };
        let has = |t: &Tag| t.get("leash").is_some();
        for kind in [
            "minecraft:armor_stand",
            "minecraft:minecart",
            "minecraft:tnt",
            "minecraft:item",
        ] {
            let mut t = with_leash(kind);
            drop_unleashable_leash(&mut t, kind, false);
            assert!(!has(&t), "{kind}");
        }
        let mut cow = with_leash("minecraft:cow");
        drop_unleashable_leash(&mut cow, "minecraft:cow", true);
        assert!(has(&cow));
        let mut boat = with_leash("minecraft:oak_boat");
        drop_unleashable_leash(&mut boat, "minecraft:oak_boat", false);
        assert!(has(&boat));
    }

    fn entity(kind: &str) -> Tag {
        Tag::compound([("id", Tag::String(kind.into()))])
    }
    fn passengers(tag: &Tag) -> Vec<String> {
        match tag.get("Passengers") {
            Some(Tag::List(l)) => l.iter().filter_map(entity_nbt::kind).collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn entity_attachment_boundary_includes_passengers() {
        use horizon_world::attachments::{
            AttachmentCodec, AttachmentError, AttachmentType, Attachments,
        };
        let key = AttachmentType {
            namespace: "test",
            name: "counter",
            default: || 0,
            codec: Some(AttachmentCodec {
                encode: |n: &i32| Ok([("count".into(), Tag::Int(*n))].into()),
                decode: |c| match c.get(&"count".into()) {
                    Some(Tag::Int(n)) => Ok(*n),
                    _ => Err(AttachmentError::Decode),
                },
            }),
            copy_on_death: false,
            sync: false,
        };
        let root_id = [1, 2, 3, 4];
        let child_id = [5, 6, 7, 8];
        let mut data = Attachments::default();
        data.set(&key, 29).unwrap();
        let maps = [(child_id, data)].into();
        let mut root = Tag::compound([
            ("UUID", Tag::IntArray(root_id.to_vec())),
            (
                "Passengers",
                Tag::List(vec![Tag::compound([(
                    "UUID",
                    Tag::IntArray(child_id.to_vec()),
                )])]),
            ),
        ]);
        write_attachments(&mut root, &maps);
        let Some(Tag::List(children)) = root.get("Passengers") else {
            panic!("passenger missing");
        };
        let mut loaded = HashMap::new();
        read_attachments(&children[0], child_id, &mut loaded);
        assert_eq!(loaded.get_mut(&child_id).unwrap().get(&key), Ok(29));
    }

    /// Entities as a save before every entity held attachments wrote them (a vanilla compound
    /// with its `UUID`, and `horizon:attachments` where the mod set one), loaded and saved again:
    /// each comes back on the entity with its UUID, and its attachments with it.
    #[test]
    #[ignore = "needs prepared resources in HORIZON_TEST_RESOURCES"]
    fn an_older_save_loads_its_entities_attachments_back_onto_them() {
        use super::super::{Audio, Game, Options, Progress, Settings, load_resources};
        let root = std::path::PathBuf::from(std::env::var_os("HORIZON_TEST_RESOURCES").unwrap());
        let settings = Settings::default();
        let loaded = load_resources(
            root.clone(),
            None,
            &root,
            &settings,
            std::time::Instant::now(),
            false,
            true,
            &Progress::new(),
            &mut |_, _| unreachable!("no menu handoff"),
        )
        .unwrap();
        let mut options = Options::parse(std::iter::empty()).unwrap().unwrap();
        options.resources = root.clone();
        options.execution_role = crate::game::execution_role::ExecutionRole::IntegratedServer;
        let mut game = Game::new(
            &loaded.resources,
            loaded.pack,
            loaded.gui.unwrap(),
            options,
            settings,
            Audio::silent(&root),
            None,
        )
        .unwrap();
        use horizon_world::attachments::{AttachmentCodec, AttachmentError, AttachmentType};
        static MARK: AttachmentType<i32> = AttachmentType {
            namespace: "holdproof",
            name: "mark",
            default: || 0,
            codec: Some(AttachmentCodec {
                encode: |n: &i32| Ok([("n".into(), Tag::Int(*n))].into()),
                decode: |c| match c.get(&"n".into()) {
                    Some(Tag::Int(n)) => Ok(*n),
                    _ => Err(AttachmentError::Decode),
                },
            }),
            copy_on_death: false,
            sync: false,
        };
        let mark = |n: i32| {
            Tag::compound([(
                "holdproof",
                Tag::compound([(
                    "mark",
                    Tag::compound([("value", Tag::compound([("n", Tag::Int(n))]))]),
                )]),
            )])
        };
        let pos = |x: f64| Tag::List([x, 70.0, 3.0].map(|v| Tag::Double(v.to_bits())).to_vec());
        let kinds = [
            ("minecraft:zombie", vec![]),
            ("minecraft:arrow", vec![("NoGravity", Tag::Byte(1))]),
            ("minecraft:experience_orb", vec![("Value", Tag::Short(7))]),
            (
                "minecraft:falling_block",
                vec![
                    (
                        "BlockState",
                        Tag::compound([("Name", Tag::String("minecraft:sand".into()))]),
                    ),
                    ("NoGravity", Tag::Byte(1)),
                    ("Time", Tag::Int(1)),
                ],
            ),
            ("minecraft:snowball", vec![("NoGravity", Tag::Byte(1))]),
        ];
        let mut tags = Vec::new();
        let mut uuids = Vec::new();
        for (i, (kind, extra)) in kinds.iter().enumerate() {
            let n = i as i32 + 1;
            let uuid = [n, 2 * n, 3 * n, 4 * n];
            uuids.push((*kind, uuid, 1000 + n));
            let mut fields: Vec<(&str, Tag)> = vec![
                ("id", Tag::String((*kind).into())),
                ("Pos", pos(1.0 + i as f64)),
                ("UUID", Tag::IntArray(uuid.to_vec())),
                (ATTACHMENTS_KEY, mark(1000 + n)),
            ];
            fields.extend(extra.iter().cloned());
            tags.push(Tag::compound(fields));
        }
        // The level is a server's, whose attachments a mod reaches.
        game.options.dedicated = Some(Vec::new());
        game.world.loaded_entities.push(((0, 0), tags));
        game.spawn_loaded_entities();
        let saved = game.entity_chunks(&HashSet::from([(0, 0)]), false);
        let saved: Vec<&Tag> = saved.iter().flat_map(|(_, tags)| tags).collect();
        for (kind, uuid, n) in uuids {
            let id = game
                .persist
                .uuids
                .iter()
                .find(|(_, u)| **u == uuid)
                .map(|(id, _)| *id);
            let id = id.unwrap_or_else(|| panic!("{kind}: loaded without its UUID"));
            let map = game.attachment_map_quiet(horizon_client::mod_api::Holder::Entity(id));
            let map = map.unwrap_or_else(|e| panic!("{kind}: not a holder: {e:?}"));
            assert_eq!(map.get(&MARK), Ok(n), "{kind}: attachments not loaded");
            let tag = saved.iter().find(|t| entity_nbt::uuid(t) == Some(uuid));
            let tag = tag.unwrap_or_else(|| panic!("{kind}: saved without its UUID"));
            assert_eq!(
                tag.get(ATTACHMENTS_KEY),
                Some(&mark(n)),
                "{kind}: attachments not saved back"
            );
            println!("{kind}: id {id}, UUID kept, attachments loaded and saved back");
        }
    }

    #[test]
    fn a_lone_rider_saves_the_horse() {
        let horse = 7;
        assert_eq!(parent_vehicle_root(horse, &[], |_| None), Some(horse));
        let tag = root_vehicle_tag(MOUNT, entity("minecraft:horse"));
        assert_eq!(tag.get("Attach"), Some(&Tag::IntArray(MOUNT.to_vec())));
        let saved = tag.get("Entity").and_then(entity_nbt::kind);
        assert_eq!(saved.as_deref(), Some("minecraft:horse"));
        assert_eq!(vehicle_tree(horse, &[]), vec![horse]);
    }

    #[test]
    fn two_players_on_one_boat_save_nothing() {
        let boat = 3;
        assert_eq!(parent_vehicle_root(boat, &[boat], |_| None), None);
        // A player on a mob in the same boat shares its tree too.
        let pig = 4;
        let of = |id| (id == pig).then_some(boat);
        assert_eq!(parent_vehicle_root(boat, &[pig], of), None);
        assert_eq!(parent_vehicle_root(boat, &[9], of), Some(boat));
    }

    #[test]
    fn a_mob_in_a_boat_rides_under_the_boat() {
        let (boat, pig) = (3, 4);
        let of = |id| (id == pig).then_some(boat);
        assert_eq!(parent_vehicle_root(pig, &[], of), Some(boat));
        assert_eq!(vehicle_tree(boat, &[(pig, Some(boat))]), vec![boat, pig]);
        let mut tag = entity("minecraft:oak_boat");
        add_passengers(&mut tag, vec![entity("minecraft:pig")]);
        assert_eq!(passengers(&tag), ["minecraft:pig"]);
    }

    #[test]
    fn a_cart_saves_and_takes_its_mob() {
        let (cart, zombie, chicken) = (5, 6, 8);
        // A chicken on a zombie in the cart: the cart is the root.
        let mounts = [(zombie, Some(cart)), (chicken, Some(zombie)), (9, None)];
        let of = |id| mounts.iter().find(|m| m.0 == id).and_then(|m| m.1);
        assert_eq!(parent_vehicle_root(chicken, &[], of), Some(cart));
        assert_eq!(vehicle_tree(cart, &mounts), vec![cart, zombie, chicken]);
        let mut tag = entity("minecraft:minecart");
        add_passengers(&mut tag, vec![entity("minecraft:zombie")]);
        assert_eq!(passengers(&tag), ["minecraft:zombie"]);
        // No rider leaves no empty list.
        let mut tag = entity("minecraft:minecart");
        add_passengers(&mut tag, Vec::new());
        assert!(tag.get("Passengers").is_none());
    }

    /// A portal arrival or a `/summon` is told as a fresh add, and the mark
    /// never reaches the entity's kept or saved compound.
    #[test]
    fn a_fresh_add_is_told_apart_from_a_load_and_unmarked() {
        let mut loaded = Tag::Compound(Default::default());
        assert!(!take_fresh(&mut loaded));
        let mut fresh = Tag::Compound(Default::default());
        mark_fresh(&mut fresh);
        assert!(take_fresh(&mut fresh));
        assert!(!take_fresh(&mut fresh));
        assert_eq!(fresh, Tag::Compound(Default::default()));
    }

    /// `EyeOfEnder.addAdditionalSaveData` / `readAdditionalSaveData`: a
    /// flying eye saves with its chunk and comes back with its position and
    /// motion; unloading removes it after saving.
    #[test]
    fn an_eye_of_ender_saves_and_loads_with_its_chunk() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut game = crate::game::native_machines::tests::server_game();
        let position = Vec3::new(0.5, 64.0, 0.5);
        let motion = Vec3::new(0.4, 0.1, -0.25);
        let tag = entity_nbt::eye_of_ender_to_nbt(position, motion, [0.0, 0.0], [1, 2, 3, 4], None);
        game.world.loaded_entities.push(((0, 0), vec![tag]));
        game.spawn_loaded_entities();
        assert_eq!(game.end.eyes.len(), 1);
        assert_eq!(game.end.eyes[0].position.x, 0.5);
        assert_eq!(game.end.eyes[0].velocity.z, -0.25);
        assert_eq!(game.end.eyes[0].life, 0);
        assert!(!game.end.eyes[0].survive);
        let saved = game.entity_chunks(&HashSet::from([(0, 0)]), false);
        let tags: Vec<&Tag> = saved.iter().flat_map(|(_, tags)| tags).collect();
        let eye = tags
            .iter()
            .find(|t| entity_nbt::kind(t).as_deref() == Some("minecraft:eye_of_ender"))
            .expect("the eye is saved with its chunk");
        let (p, m, _) = entity_nbt::eye_of_ender_from_nbt(eye).unwrap();
        assert_eq!((p, m), (position, motion));
        assert_eq!(entity_nbt::uuid(eye), Some([1, 2, 3, 4]));
        // Unloading the chunk removes the eye after saving it.
        game.entity_chunks(&HashSet::from([(0, 0)]), true);
        assert!(game.end.eyes.is_empty());
        game.world.loaded_entities.clear();
    }

    #[test]
    fn with_raw_clears_owned_keys_and_keeps_unmodeled_data() {
        let raw = Tag::compound([
            ("Fire", Tag::Short(100)),
            ("NoGravity", Tag::Byte(1)),
            ("Silent", Tag::Byte(1)),
            ("Glowing", Tag::Byte(1)),
            ("CustomName", Tag::String("Old".into())),
            ("Owner", Tag::IntArray(vec![1, 2, 3, 4])),
            ("beam_target", Tag::IntArray(vec![1, 2, 3])),
            ("sitting_damage_received", Tag::Float(1.0f32.to_bits())),
            (
                "TileEntityData",
                Tag::compound([("id", Tag::String("minecraft:chest".into()))]),
            ),
            ("Items", Tag::List(Vec::new())),
            (
                "LootTable",
                Tag::String("minecraft:chests/simple_dungeon".into()),
            ),
            ("Tags", Tag::List(vec![Tag::String("kept".into())])),
            ("mod:data", Tag::Int(7)),
        ]);
        let modelled = Tag::compound([
            ("id", Tag::String("minecraft:falling_block".into())),
            ("Fire", Tag::Short(0)),
            ("NoGravity", Tag::Byte(1)),
        ]);
        let out = with_raw(modelled, Some(&raw));
        assert_eq!(out.get("Fire"), Some(&Tag::Short(0)));
        assert_eq!(out.get("NoGravity"), Some(&Tag::Byte(1)));
        // Falling block: its carried TileEntityData is a live field.
        assert!(out.get("TileEntityData").is_none());
        // Optional keys the builder does not model stay loaded, as do raw
        // fields for other entity kinds and unmodelled data.
        assert_eq!(out.get("Silent"), Some(&Tag::Byte(1)));
        assert_eq!(out.get("Glowing"), Some(&Tag::Byte(1)));
        assert_eq!(out.get("CustomName"), Some(&Tag::String("Old".into())));
        assert_eq!(out.get("Owner"), Some(&Tag::IntArray(vec![1, 2, 3, 4])));
        assert!(out.get("beam_target").is_some());
        assert!(out.get("sitting_damage_received").is_some());
        assert!(out.get("Tags").is_some());
        assert_eq!(out.get("mod:data"), Some(&Tag::Int(7)));

        // Projectiles without a modelled Owner drop the stale one, and their
        // builders clear NoGravity when false while a modelled value stays.
        let arrow = Tag::compound([("id", Tag::String("minecraft:arrow".into()))]);
        let arrow = with_raw(arrow, Some(&raw));
        assert!(arrow.get("Owner").is_none());
        assert!(arrow.get("NoGravity").is_none());
        let arrow_gravity = Tag::compound([
            ("id", Tag::String("minecraft:arrow".into())),
            ("NoGravity", Tag::Byte(1)),
        ]);
        assert_eq!(
            with_raw(arrow_gravity, Some(&raw)).get("NoGravity"),
            Some(&Tag::Byte(1))
        );
        // Kind-specific stale keys clear only for their own kind.
        let crystal = Tag::compound([("id", Tag::String("minecraft:end_crystal".into()))]);
        assert!(with_raw(crystal, Some(&raw)).get("beam_target").is_none());
        let dragon = Tag::compound([("id", Tag::String("minecraft:ender_dragon".into()))]);
        assert!(
            with_raw(dragon, Some(&raw))
                .get("sitting_damage_received")
                .is_none()
        );
        let boat = Tag::compound([("id", Tag::String("minecraft:oak_boat".into()))]);
        let boat = with_raw(boat, Some(&raw));
        assert!(boat.get("Items").is_none());
        assert!(boat.get("LootTable").is_none());
        // Kinds that do not model the optional entity keys keep them loaded,
        // while their stale NoGravity (which the orb builder models) clears.
        let orb = Tag::compound([("id", Tag::String("minecraft:experience_orb".into()))]);
        let orb = with_raw(orb, Some(&raw));
        assert_eq!(orb.get("Silent"), Some(&Tag::Byte(1)));
        assert_eq!(orb.get("Glowing"), Some(&Tag::Byte(1)));
        assert_eq!(orb.get("CustomName"), Some(&Tag::String("Old".into())));
        assert!(orb.get("NoGravity").is_none());
    }

    /// `persist::with_raw` must not overwrite the loaded base keys the raw-aware
    /// orb/falling-block builders carry: V0 experience_orbs and falling blocks
    /// have `Invulnerable:1b`.
    #[test]
    fn loaded_orb_and_falling_block_keep_base_keys_through_with_raw() {
        use horizon_client::entities::ExperienceOrb;
        let orb = ExperienceOrb {
            rotation: [0.0, 0.0],
            join: Default::default(),
            no_gravity: false,
            id: 0,
            position: Vec3::new(1.0, 2.0, 3.0),
            previous: Vec3::ZERO,
            velocity: Vec3::ZERO,
            value: 1,
            age: 0,
            on_ground: false,
            count: 1,
            ticks: 0,
            health: 5,
        };
        let raw = Tag::compound([
            ("id", Tag::String("minecraft:experience_orb".into())),
            ("Fire", Tag::Short(5)),
            ("Air", Tag::Short(120)),
            ("Invulnerable", Tag::Byte(1)),
            ("PortalCooldown", Tag::Int(7)),
        ]);
        let tag = entity_nbt::orb_to_nbt_loaded(&orb, [1, 2, 3, 4], Some(&raw));
        let tag = with_raw(tag, Some(&raw));
        assert_eq!(tag.get("Fire"), Some(&Tag::Short(5)));
        assert_eq!(tag.get("Air"), Some(&Tag::Short(120)));
        assert_eq!(tag.get("Invulnerable"), Some(&Tag::Byte(1)));
        assert_eq!(tag.get("PortalCooldown"), Some(&Tag::Int(7)));

        let save = entity_nbt::FallingBlockSave {
            state: Tag::compound([("Name", Tag::String("minecraft:sand".into()))]),
            position: Vec3::new(1.5, 70.0, -2.5),
            motion: Vec3::new(0.0, -0.5, 0.0),
            rotation: [0.0, 0.0],
            on_ground: false,
            time: 12,
            drop_item: true,
            damage: horizon_client::falling_block::Damage::anvil(),
            fall_distance: 1.5,
            tile_entity_data: None,
            uuid: [1, 2, 3, 4],
        };
        let raw = Tag::compound([
            ("id", Tag::String("minecraft:falling_block".into())),
            ("Fire", Tag::Short(5)),
            ("Air", Tag::Short(120)),
            ("Invulnerable", Tag::Byte(1)),
            ("PortalCooldown", Tag::Int(7)),
        ]);
        let tag = entity_nbt::falling_block_to_nbt_full_loaded(&save, Some(&raw));
        let tag = with_raw(tag, Some(&raw));
        assert_eq!(tag.get("Fire"), Some(&Tag::Short(5)));
        assert_eq!(tag.get("Air"), Some(&Tag::Short(120)));
        assert_eq!(tag.get("Invulnerable"), Some(&Tag::Byte(1)));
        assert_eq!(tag.get("PortalCooldown"), Some(&Tag::Int(7)));
    }

    /// `ContainerEntity.readChestVehicleSaveData`: a loot table ignores the
    /// saved `Items` and clears the saved slots before rolling; a compound
    /// without one keeps its items.
    #[test]
    fn loot_table_vehicles_ignore_their_saved_items() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        use crate::game::boats::Boat;
        use crate::game::minecarts::{CartKind, Minecart};
        use horizon_client::items::ItemStack;

        let game = crate::game::native_machines::tests::server_game();
        let marker = ItemStack::new("minecraft:barrier", 1);
        let table = Tag::compound([(
            "LootTable",
            Tag::String("minecraft:chests/simple_dungeon".into()),
        )]);
        let no_table = Tag::Compound(Compound::new());
        let pos = Vec3::new(0.5, 64.0, 0.5);

        let mut cart = Minecart::new(1, CartKind::Chest, pos);
        cart.items[0] = Some(marker.clone());
        game.roll_cart_loot(&mut cart, &table);
        assert!(cart.loot.is_some());
        assert!(
            cart.items
                .iter()
                .flatten()
                .all(|s| &*s.item != "minecraft:barrier")
        );

        let mut cart = Minecart::new(2, CartKind::Chest, pos);
        cart.items[0] = Some(marker.clone());
        game.roll_cart_loot(&mut cart, &no_table);
        assert!(cart.loot.is_none());
        assert_eq!(
            cart.items[0].as_ref().map(|s| &*s.item),
            Some("minecraft:barrier")
        );

        let mut boat = Boat::new(3, Arc::from("oak"), pos, 0.0).with_chest();
        boat.items[0] = Some(marker.clone());
        game.roll_boat_loot(&mut boat, &table);
        assert!(boat.loot.is_some());
        assert!(
            boat.items
                .iter()
                .flatten()
                .all(|s| &*s.item != "minecraft:barrier")
        );

        let mut boat = Boat::new(4, Arc::from("oak"), pos, 0.0).with_chest();
        boat.items[0] = Some(marker);
        game.roll_boat_loot(&mut boat, &no_table);
        assert!(boat.loot.is_none());
        assert_eq!(
            boat.items[0].as_ref().map(|s| &*s.item),
            Some("minecraft:barrier")
        );
    }

    /// A player is a `LivingEntity`: `last_hurt_by_mob` names them too, and
    /// the player UUID of a loaded hit survives when no live entry names one.
    #[test]
    fn saved_player_hurt_writes_both_keys_and_keeps_its_loaded_uuid() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut game = crate::game::native_machines::tests::server_game();
        let player = [7, 8, 9, 10];
        let raw = Tag::compound([
            ("id", Tag::String("minecraft:pig".into())),
            (
                "Pos",
                Tag::List(
                    [0.5_f64, 64.0, 0.5]
                        .map(|v| Tag::Double(v.to_bits()))
                        .to_vec(),
                ),
            ),
            ("UUID", Tag::IntArray(vec![1, 2, 3, 4])),
            ("last_hurt_by_player", Tag::IntArray(player.to_vec())),
        ]);
        let id = game.load_mob(raw, None).expect("the pig loads");
        let i = game.mobs.iter().position(|m| m.id == id).unwrap();
        game.mobs[i].age = 40;
        game.mobs[i].ai.last_hurt_by = Some(Who::Player);
        game.mobs[i].ai.last_hurt_by_time = 30;
        game.mobs[i].ai.last_hurt_by_player = 25;
        let tag = game.mob_tree_nbt(i);
        assert_eq!(uuid_from_tag(tag.get("last_hurt_by_player")), Some(player));
        assert_eq!(uuid_from_tag(tag.get("last_hurt_by_mob")), Some(player));
        assert_eq!(
            horizon_client::save::number(tag.get("ticks_since_last_hurt_by_mob")),
            Some(10)
        );
        assert_eq!(
            horizon_client::save::number(tag.get("last_hurt_by_player_memory_time")),
            Some(25)
        );
    }
}

#[cfg(test)]
mod section_order_tests {
    use super::*;

    fn at(y: f64) -> Tag {
        let pos = [0.5, y, 0.5].map(|v| Tag::Double(v.to_bits())).to_vec();
        Tag::compound([("Pos", Tag::List(pos))])
    }

    /// `EntitySectionStorage.getExistingSectionsInChunk`: section 0 upward,
    /// then the negative sections (packed `SectionPos` order); a record with
    /// no position goes last, and the sort keeps the order within a section.
    #[test]
    fn a_chunks_entities_store_section_by_section() {
        let mut tags = [
            at(-5.0),
            at(70.0),
            Tag::compound([("id", Tag::String("minecraft:pig".into()))]),
            at(10.0),
            at(75.0),
            at(-20.0),
            at(12.0),
        ];
        tags.sort_by_cached_key(section_order);
        let ys: Vec<Option<i32>> = tags
            .iter()
            .map(|t| entity_nbt::position(t).map(|p| p.y as i32))
            .collect();
        assert_eq!(
            ys,
            [
                Some(10),
                Some(12),
                Some(70),
                Some(75),
                Some(-20),
                Some(-5),
                None
            ]
        );
    }
}
