//! `client_probe entity_canonical_check RESOURCES WORLD_DIR [subdir ...]`:
//! every entity a vanilla 1.21.5 server saved must be what loading it and
//! saving it again with Horizon (`entity_nbt`) gives over the original
//! compound (vanilla's `loadAdditionalSaveData` then `saveWithoutId`). Prints
//! the differences by entity type and key, with a first example of each, plus
//! the entity ids seen and skipped.
//!
//! RESOURCES is the prepared resource folder (`.local/horizon-client/1.21.5`)
//! and WORLD_DIR a vanilla 1.21.5-saved world directory, e.g.
//! `client_probe entity_canonical_check /path/.local/horizon-client/1.21.5 /path/world entities DIM-1/entities DIM1/entities`.
//! Subdirs default to the existing ones among `entities`, `DIM-1/entities`
//! and `DIM1/entities`; pass one pointing directly at a folder of `r.*.mca`
//! files to check another.
#![forbid(unsafe_code)]
use horizon_client::{
    Result,
    assets::Assets,
    entity_nbt,
    falling_block,
    items::ItemStack,
    mobs::{MobType, MobTypes},
    save,
};
use horizon_core::geometry::Vec3;
use horizon_world::{
    nbt::{Compound, JavaString, Limits, Tag},
    region::RegionFile,
    registry::{BlockRegistry, BlockStateId},
};
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::Arc,
};

/// What `with_raw` owns: keys the live entity builders model (or default) so
/// a loaded compound's stale value must not survive when the modelled tag
/// leaves the key out. Copied from `game/persist.rs`.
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

/// The loaded compound underneath the fields Horizon models: what the entity
/// was loaded with, with every key of `modelled` replacing its loaded value.
/// Keys the live builders own are cleared from the raw compound unless
/// `modelled` supplies them; other loaded fields (Tags, custom data) pass
/// through. Mirrors `game/persist.rs::with_raw`.
fn with_raw(modelled: Tag, raw: Option<&Tag>) -> Tag {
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

/// The live `PortalCooldown` a loaded entity keeps through a save
/// (`persist::remember`/`restore_portal_cooldown`, then the by-UUID stamp in
/// `entity_chunks`): builders write their default 0, so put a loaded positive
/// value back.
fn restore_portal_cooldown(canonical: &mut Tag, loaded: &Tag) {
    if let Tag::Compound(map) = canonical
        && let Some(cooldown) = save::number(loaded.get("PortalCooldown"))
        && cooldown > 0
    {
        map.insert("PortalCooldown".into(), Tag::Int(cooldown as i32));
    }
}

enum Checked {
    Canonical(Tag),
    LoadFailed,
    Skipped(&'static str),
}

/// Horizon's load-then-save result for one entity compound, or why the
/// checker could not compare it.
fn check_entity(
    id: &str,
    tag: &Tag,
    uuid: [i32; 4],
    types: &HashMap<String, Arc<MobType>>,
    registry: &BlockRegistry,
) -> Checked {
    let short = id.strip_prefix("minecraft:").unwrap_or(id);
    match short {
        "ender_dragon" => {
            return Checked::Skipped("dragon save lives in gameplay (game/dragon.rs)");
        }
        "end_crystal" => {
            return Checked::Skipped("end crystal save lives in gameplay (game/dragon.rs)");
        }
        "painting" => {
            return Checked::Skipped("painting variant dimensions registry unavailable");
        }
        _ => {}
    }
    if is_boat_or_cart(id) {
        return Checked::Skipped("boats/minecarts need container/game state");
    }
    if types.contains_key(id) {
        return match entity_nbt::mob_from_nbt(tag, types, 1, Some(registry)) {
            Some(m) => {
                Checked::Canonical(entity_nbt::mob_to_nbt(&m, uuid, Some(tag), Some(registry)))
            }
            None => Checked::LoadFailed,
        };
    }
    if entity_nbt::throwable_kind(id).is_some() {
        let Some(p) = entity_nbt::throwable_from_nbt(tag, None) else {
            return Checked::LoadFailed;
        };
        return match entity_nbt::throwable_to_nbt(&p, uuid, p.owner_uuid, Some(tag)) {
            Some(t) => Checked::Canonical(t),
            None => Checked::LoadFailed,
        };
    }
    match short {
        "item" => {
            let Some(e) = entity_nbt::item_entity_from_nbt(tag, 1, 0.0) else {
                return Checked::LoadFailed;
            };
            Checked::Canonical(entity_nbt::item_entity_to_nbt(&e, uuid, Some(tag)))
        }
        "experience_orb" => {
            let Some(o) = entity_nbt::orbs_from_nbt(tag).into_iter().next() else {
                return Checked::LoadFailed;
            };
            Checked::Canonical(with_raw(
                entity_nbt::orb_to_nbt_loaded(&o, uuid, Some(tag)),
                Some(tag),
            ))
        }
        "arrow" | "spectral_arrow" => {
            let Some((p, in_block)) = entity_nbt::arrow_from_nbt(tag, None, |_| None) else {
                return Checked::LoadFailed;
            };
            match entity_nbt::arrow_to_nbt(&p, uuid, p.owner_uuid, in_block, Some(tag)) {
                Some(t) => Checked::Canonical(t),
                None => Checked::LoadFailed,
            }
        }
        "fireball" | "small_fireball" | "wither_skull" | "wind_charge"
        | "breeze_wind_charge" => {
            let Some(p) = entity_nbt::fireball_from_nbt(tag, None) else {
                return Checked::LoadFailed;
            };
            match entity_nbt::fireball_to_nbt(&p, uuid, p.owner_uuid, Some(tag)) {
                Some(t) => Checked::Canonical(t),
                None => Checked::LoadFailed,
            }
        }
        "llama_spit" | "shulker_bullet" => {
            let Some(p) = entity_nbt::spit_or_bullet_from_nbt(tag, None) else {
                return Checked::LoadFailed;
            };
            let target = save::uuid_from_tag(tag.get("Target"));
            match entity_nbt::spit_or_bullet_to_nbt(&p, uuid, p.owner_uuid, target, Some(tag)) {
                Some(t) => Checked::Canonical(t),
                None => Checked::LoadFailed,
            }
        }
        "trident" => {
            let Some(n) = entity_nbt::trident_from_nbt(tag) else {
                return Checked::LoadFailed;
            };
            let entity_nbt::TridentNbt {
                position,
                motion,
                yaw,
                pitch,
                in_ground,
                life,
                shake,
                dealt_damage,
                pickup,
                no_gravity,
                fire_ticks,
                item,
                owner,
                damage,
                critical,
                pierce_level,
                weapon,
                sound_event,
                has_been_shot,
                left_owner,
            } = n;
            let save = entity_nbt::TridentSave {
                position,
                motion,
                yaw,
                pitch,
                in_ground,
                life,
                shake,
                dealt_damage,
                pickup,
                no_gravity,
                fire_ticks,
                item: &item,
            };
            let extra = entity_nbt::TridentSaveExtra {
                owner,
                damage,
                critical,
                pierce_level,
                weapon: weapon.as_ref(),
                sound_event: Some(sound_event.as_str()),
                has_been_shot,
                left_owner,
            };
            Checked::Canonical(entity_nbt::trident_to_nbt_full(
                &save,
                &extra,
                uuid,
                Some(tag),
            ))
        }
        "falling_block" => {
            let Some(n) = entity_nbt::falling_block_from_nbt_full(tag) else {
                return Checked::LoadFailed;
            };
            let anvil = entity_nbt::state_from_nbt(registry, &n.state)
                .and_then(|s| registry.state(s))
                .is_some_and(|s| s.name.ends_with("anvil"));
            let no_gravity = n.no_gravity;
            let portal_cooldown = save::number(tag.get("PortalCooldown")).unwrap_or(0) as i32;
            let save = entity_nbt::FallingBlockSave {
                state: n.state,
                position: n.position,
                motion: n.motion,
                rotation: n.rotation,
                on_ground: n.on_ground,
                time: n.time,
                drop_item: n.drop_item,
                damage: falling_block::Damage::from_nbt(tag, anvil),
                fall_distance: n.fall_distance,
                tile_entity_data: n.tile_entity_data.as_ref(),
                uuid,
            };
            let mut result = with_raw(
                entity_nbt::falling_block_to_nbt_full_loaded(&save, Some(tag)),
                Some(tag),
            );
            if let Tag::Compound(map) = &mut result {
                map.insert("PortalCooldown".into(), Tag::Int(portal_cooldown));
                if no_gravity {
                    map.insert("NoGravity".into(), Tag::Byte(1));
                } else {
                    map.remove(&"NoGravity".into());
                }
            }
            Checked::Canonical(result)
        }
        "tnt" => {
            let position = entity_nbt::position(tag).unwrap_or(Vec3::ZERO);
            let state = tag
                .get("block_state")
                .and_then(|v| entity_nbt::state_from_nbt(registry, v))
                .or_else(|| registry.default_state("minecraft:tnt"))
                .unwrap_or(BlockStateId(0));
            Checked::Canonical(entity_nbt::tnt_to_nbt(
                position,
                entity_nbt::motion(tag),
                matches!(tag.get("OnGround"), Some(Tag::Byte(1))),
                save::number(tag.get("fuse")).unwrap_or(80) as i32,
                entity_nbt::tnt_power(tag),
                entity_nbt::state_to_nbt(registry, state),
                entity_nbt::rotation(tag),
                uuid,
                Some(tag),
            ))
        }
        "item_frame" | "glow_item_frame" => {
            let Some(f) = entity_nbt::item_frame_from_nbt(tag, 1) else {
                return Checked::LoadFailed;
            };
            Checked::Canonical(entity_nbt::item_frame_to_nbt(&f, uuid, Some(tag)))
        }
        "armor_stand" => {
            let Some(a) = entity_nbt::armor_stand_from_nbt(tag, 1) else {
                return Checked::LoadFailed;
            };
            Checked::Canonical(entity_nbt::armor_stand_to_nbt(&a, uuid, Some(tag)))
        }
        "area_effect_cloud" => {
            let Some(c) = entity_nbt::area_effect_cloud_from_nbt(tag) else {
                return Checked::LoadFailed;
            };
            let save = entity_nbt::CloudSave {
                position: c.position,
                motion: c.motion,
                rotation: c.rotation,
                on_ground: c.on_ground,
                fall_distance: c.fall_distance,
                uuid,
                owner: c.owner,
                particle: c.particle.as_ref(),
                potion_contents: c.potion_contents.as_ref(),
            };
            Checked::Canonical(entity_nbt::area_effect_cloud_to_nbt(&save, Some(tag)))
        }
        "eye_of_ender" => {
            let Some((position, motion, rotation)) = entity_nbt::eye_of_ender_from_nbt(tag)
            else {
                return Checked::LoadFailed;
            };
            Checked::Canonical(entity_nbt::eye_of_ender_to_nbt(
                position,
                motion,
                rotation,
                uuid,
                Some(tag),
            ))
        }
        "ominous_item_spawner" => {
            let Some((item, position, after)) = entity_nbt::ominous_item_spawner_from_nbt(tag)
            else {
                return Checked::LoadFailed;
            };
            Checked::Canonical(entity_nbt::ominous_item_spawner_to_nbt(
                &item,
                position,
                after,
                uuid,
                Some(tag),
            ))
        }
        "cushion" => {
            let Some(c) = entity_nbt::cushion_from_nbt(tag, 1) else {
                return Checked::LoadFailed;
            };
            Checked::Canonical(entity_nbt::cushion_to_nbt(&c, uuid, Some(tag)))
        }
        "evoker_fangs" => {
            let Some(position) = entity_nbt::position(tag) else {
                return Checked::LoadFailed;
            };
            let yaw = entity_nbt::rotation(tag)[0];
            let warmup = save::number(tag.get("Warmup")).unwrap_or(0) as i32;
            let owner = save::uuid_from_tag(tag.get("Owner"));
            Checked::Canonical(entity_nbt::evoker_fangs_to_nbt(
                position,
                yaw,
                warmup,
                owner,
                uuid,
                Some(tag),
            ))
        }
        "firework_rocket" => {
            let Some(r) = entity_nbt::firework_rocket_from_nbt(tag, None) else {
                return Checked::LoadFailed;
            };
            let entity_nbt::RocketNbt {
                position,
                motion,
                rotation,
                life,
                lifetime,
                item,
                angled,
                owner: _,
                owner_uuid,
                left_owner,
                has_been_shot,
            } = r;
            // `Rocket::from_nbt`: a rocket without a saved item flies as the
            // plain firework rocket.
            let item = item.unwrap_or_else(|| ItemStack::new("minecraft:firework_rocket", 1));
            let save = entity_nbt::RocketSave {
                rotation,
                position,
                motion,
                life,
                lifetime,
                item: &item,
                angled,
                owner: owner_uuid,
                left_owner,
                has_been_shot,
            };
            Checked::Canonical(entity_nbt::firework_rocket_to_nbt(&save, uuid, Some(tag)))
        }
        _ => {
            let position = entity_nbt::position(tag).unwrap_or(Vec3::ZERO);
            Checked::Canonical(entity_nbt::other_entity_to_nbt(
                id,
                position,
                entity_nbt::rotation(tag),
                uuid,
                Some(tag),
            ))
        }
    }
}

fn compare(
    id: &str,
    vanilla: &Tag,
    canonical: &Tag,
    bad: &mut BTreeMap<(String, String), (u64, String)>,
) {
    let (Tag::Compound(a), Tag::Compound(b)) = (vanilla, canonical) else {
        let e = bad
            .entry((id.to_owned(), "<not a compound>".into()))
            .or_default();
        e.0 += 1;
        if e.1.is_empty() {
            e.1 = format!("vanilla {vanilla:?}\n      canonical {canonical:?}");
        }
        return;
    };
    let mut keys: Vec<_> = a.keys().chain(b.keys()).cloned().collect();
    keys.sort();
    keys.dedup();
    for k in keys {
        let (x, y) = (a.get(&k), b.get(&k));
        if x != y {
            let what = match (x, y) {
                (Some(_), None) => "vanilla has it, canonical drops",
                (None, Some(_)) => "canonical adds it",
                _ => "differs",
            };
            let e = bad
                .entry((id.to_owned(), format!("{} [{what}]", k.to_string_lossy())))
                .or_default();
            e.0 += 1;
            if e.1.is_empty() {
                e.1 = format!("vanilla {x:?}\n      canonical {y:?}");
            }
        }
    }
}

pub fn main() -> Result<()> {
    let args: Vec<String> = crate::args().skip(1).collect();
    if args.len() < 2 {
        return Err("usage: entity_canonical_check RESOURCES WORLD_DIR [subdir ...]".into());
    }
    let root = PathBuf::from(&args[0]);
    let world = PathBuf::from(&args[1]);
    let mut subs: Vec<String> = args[2..].to_vec();
    if subs.is_empty() {
        for sub in ["entities", "DIM-1/entities", "DIM1/entities"] {
            if world.join(sub).is_dir() {
                subs.push(sub.to_owned());
            }
        }
        if subs.is_empty() {
            // A world's root or a folder passed as the world holding the
            // entity region files directly.
            let direct = std::fs::read_dir(&world).ok().is_some_and(|entries| {
                entries
                    .flatten()
                    .any(|e| e.path().extension().is_some_and(|x| x == "mca"))
            });
            if direct {
                subs.push(".".to_owned());
            } else {
                return Err(format!(
                    "usage: entity_canonical_check RESOURCES WORLD_DIR [subdir ...]; {} has no entities folder",
                    world.display()
                )
                .into());
            }
        }
    }
    let assets = Assets::load(&root)?;
    let registry = assets.registry;
    let types = MobTypes::load_for_server(&root)?;
    let types_map: HashMap<String, Arc<MobType>> = types
        .types
        .iter()
        .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
        .collect();
    let mut seen: BTreeMap<String, u64> = BTreeMap::new();
    let mut skipped: BTreeMap<String, (u64, String)> = BTreeMap::new();
    let mut bad: BTreeMap<(String, String), (u64, String)> = BTreeMap::new();
    for sub in subs {
        let dir = world.join(&sub);
        if !dir.is_dir() {
            return Err(format!("{} is not a directory", dir.display()).into());
        }
        for entry in std::fs::read_dir(&dir)?.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "mca") {
                continue;
            }
            let Ok(mut region) = RegionFile::open(&path) else {
                continue;
            };
            let chunks: Vec<_> = region.chunks().map(|(p, _)| p).collect();
            for pos in chunks {
                let Ok(Some(record)) = region.read(pos) else {
                    continue;
                };
                let Ok(root) = record.nbt(Limits::default()) else {
                    continue;
                };
                let Some(Tag::List(entities)) = root.tag.get("Entities") else {
                    continue;
                };
                for entity in entities {
                    if !matches!(entity, Tag::Compound(_)) {
                        continue;
                    }
                    let id = entity_nbt::kind(entity).unwrap_or_else(|| "?".to_owned());
                    *seen.entry(id.clone()).or_default() += 1;
                    if id == "?" {
                        let s = skipped
                            .entry(id.clone())
                            .or_insert_with(|| (0, "missing entity id".into()));
                        s.0 += 1;
                        continue;
                    }
                    let uuid = entity_nbt::uuid(entity).unwrap_or([0; 4]);
                    let mut canonical = match check_entity(&id, entity, uuid, &types_map, registry)
                    {
                        Checked::Canonical(tag) => tag,
                        Checked::LoadFailed => {
                            let e = bad
                                .entry((id.clone(), "<load failed>".into()))
                                .or_default();
                            e.0 += 1;
                            if e.1.is_empty() {
                                e.1 = format!("{entity:?}");
                            }
                            continue;
                        }
                        Checked::Skipped(reason) => {
                            let s = skipped
                                .entry(id.clone())
                                .or_insert_with(|| (0, reason.to_owned()));
                            s.0 += 1;
                            continue;
                        }
                    };
                    restore_portal_cooldown(&mut canonical, entity);
                    compare(&id, entity, &canonical, &mut bad);
                }
            }
        }
    }
    println!("seen: {seen:?}");
    println!("skipped: {skipped:?}");
    for ((id, what), (n, example)) in bad {
        println!("{id} {what}: {n}\n    e.g. {example}");
    }
    Ok(())
}
