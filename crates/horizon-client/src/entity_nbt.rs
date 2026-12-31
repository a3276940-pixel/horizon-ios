//! Vanilla 26.3 entity NBT (`Entity.saveWithoutId` and the subclasses'
//! `addAdditionalSaveData`) for the entities Horizon simulates: mobs, item
//! entities, experience orbs, arrows and falling blocks. Encoding starts from
//! the compound the entity was loaded with, when there is one, so fields
//! Horizon does not model (variants, attributes, equipment, custom names)
//! survive a Horizon save.
use crate::{
    arrows::Pickup,
    entities::{ArmorStand, Cushion, ExperienceOrb, ItemEntity, ItemFrame, Painting},
    mobs::{Mob, MobType, Who},
    projectiles::{Projectile, ProjectileKind},
    save::{
        doubles, float, floats, item_from_nbt, item_to_nbt, number, put, read_doubles, text,
        uuid_from_tag,
    },
};
use horizon_core::geometry::Vec3;
use horizon_world::{
    chunk::BlockState,
    nbt::{Compound, Tag},
    registry::{BlockRegistry, BlockStateId},
};
use std::{collections::HashMap, sync::Arc};

fn string(s: &str) -> Tag {
    Tag::String(s.into())
}
/// Entity type ID (`id`).
pub fn kind(tag: &Tag) -> Option<String> {
    horizon_client_core::identifier::normalize_id(&text(tag.get("id"))?)
}
/// The clamp `Entity.load` applies to every saved position: ±3.0000512E7 on x
/// and z, ±2.0E7 on y.
pub fn clamp_loaded_position(p: [f64; 3]) -> [f64; 3] {
    [
        p[0].clamp(-30_000_512.0, 30_000_512.0),
        p[1].clamp(-20_000_000.0, 20_000_000.0),
        p[2].clamp(-30_000_512.0, 30_000_512.0),
    ]
}
/// `Entity.load`'s `Pos`: the saved coordinates, clamped to the world's limits.
pub fn position(tag: &Tag) -> Option<Vec3> {
    read_doubles::<3>(tag.get("Pos")).map(|p| {
        let p = clamp_loaded_position(p);
        Vec3::new(p[0], p[1], p[2])
    })
}
pub fn uuid(tag: &Tag) -> Option<[i32; 4]> {
    uuid_from_tag(tag.get("UUID"))
}
pub fn motion(tag: &Tag) -> Vec3 {
    read_doubles::<3>(tag.get("Motion")).map_or(Vec3::ZERO, |m| Vec3::new(m[0], m[1], m[2]))
}
pub fn rotation(tag: &Tag) -> [f32; 2] {
    read_doubles::<2>(tag.get("Rotation")).map_or([0.0; 2], |r| [r[0] as f32, r[1] as f32])
}
pub fn flag(tag: &Tag, key: &str) -> bool {
    number(tag.get(key)).unwrap_or(0) != 0
}
/// `Entity.saveWithoutId` fields every entity has, over the loaded compound.
struct Base<'a> {
    id: &'a str,
    uuid: [i32; 4],
    position: Vec3,
    motion: Vec3,
    rotation: [f32; 2],
    on_ground: bool,
    fall_distance: f64,
}
impl Base<'_> {
    fn tag(&self, raw: Option<&Tag>) -> Tag {
        let raw_compound = match raw {
            Some(t @ Tag::Compound(_)) => Some(t),
            _ => None,
        };
        let mut tag = match raw {
            Some(t @ Tag::Compound(_)) => t.clone(),
            _ => Tag::Compound(Compound::new()),
        };
        for (key, value) in [
            ("id", string(self.id)),
            ("UUID", Tag::IntArray(self.uuid.to_vec())),
            (
                "Pos",
                doubles(&[self.position.x, self.position.y, self.position.z]),
            ),
            (
                "Motion",
                doubles(&[self.motion.x, self.motion.y, self.motion.z]),
            ),
            ("Rotation", floats(&self.rotation)),
            ("OnGround", Tag::Byte(i8::from(self.on_ground))),
            ("fall_distance", Tag::Double(self.fall_distance.to_bits())),
        ] {
            put(&mut tag, key, value);
        }
        // `Entity.load` reads Fire, Air, Invulnerable and PortalCooldown from
        // the compound and `Entity.saveWithoutId` writes those loaded values
        // back: a loaded raw value passes through unchanged. Only an absent
        // key (or a fresh entity with no loaded compound) takes the default.
        // Callers with live gameplay state overwrite these afterwards.
        for (key, default) in [
            ("Fire", Tag::Short(0)),
            ("Air", Tag::Short(300)),
            ("Invulnerable", Tag::Byte(0)),
            ("PortalCooldown", Tag::Int(0)),
        ] {
            if raw_compound.is_none_or(|t| t.get(key).is_none()) {
                put(&mut tag, key, default);
            }
        }
        tag
    }
}
/// Writes an optional flag only when set, clearing a stale raw value otherwise.
fn put_flag(tag: &mut Tag, key: &str, on: bool) {
    if on {
        put(tag, key, Tag::Byte(1));
    } else if let Tag::Compound(map) = tag {
        map.remove(&horizon_world::nbt::JavaString::from(key));
    }
}

/// The mobs that save `Age` and `ForcedAge` in 1.21.5: every `AgeableMob`
/// subclass (including parrots and frogs), plus the tadpole's own `Age`.
fn saves_age(s: crate::mobs::Species) -> bool {
    use crate::mobs::{Species, finalize::ageable};
    s == Species::Tadpole || ageable(s)
}
/// `LivingEntity` + `Mob` (+ `AgeableMob`, creeper and skeleton specifics).
/// The mobs whose class extends vanilla's `Animal` (and so save `InLove`):
/// not allays, villagers, golems, dolphins or fish.
fn is_animal(id: &str) -> bool {
    matches!(
        id.strip_prefix("minecraft:").unwrap_or(id),
        "pig"
            | "cow"
            | "mooshroom"
            | "sheep"
            | "chicken"
            | "rabbit"
            | "horse"
            | "donkey"
            | "mule"
            | "zombie_horse"
            | "skeleton_horse"
            | "llama"
            | "trader_llama"
            | "goat"
            | "panda"
            | "polar_bear"
            | "fox"
            | "wolf"
            | "cat"
            | "ocelot"
            | "parrot"
            | "bee"
            | "turtle"
            | "armadillo"
            | "frog"
            | "axolotl"
            | "hoglin"
            | "strider"
            | "camel"
            | "camel_husk"
            | "sniffer"
            | "happy_ghast"
            | "nautilus"
            | "zombie_nautilus"
    )
}
/// The `NeutralMob`s whose anger is `Extra::anger`: they write and read
/// `anger_end_time` and `angry_at`. The bee keeps its own anger, and a
/// piglin's is a brain memory, not `NeutralMob`'s.
fn persistent_anger(s: crate::mobs::Species) -> bool {
    use crate::mobs::Species as S;
    matches!(
        s,
        S::Wolf | S::IronGolem | S::PolarBear | S::Enderman | S::ZombifiedPiglin
    )
}
/// The single player's UUID (`offline_uuid("Player")`): the entity the
/// neutral mobs are angry at.
pub fn player_uuid() -> [i32; 4] {
    let u = horizon_protocol::crypto::offline_uuid("Player");
    [
        (u >> 96) as u32 as i32,
        (u >> 64) as u32 as i32,
        (u >> 32) as u32 as i32,
        u as u32 as i32,
    ]
}
/// Name the player a mob's `angry_at` save names by `uuid`: the game writes
/// the guest a neutral mob answers to (`mob_players`), not the single player.
pub fn set_angry_at_uuid(tag: &mut Tag, uuid: [i32; 4]) {
    if let Tag::Compound(c) = tag
        && c.contains_key(&"angry_at".into())
    {
        c.insert("angry_at".into(), Tag::IntArray(uuid.to_vec()));
    }
}
/// `ResolvableProfile.CODEC`: the name, id and properties of a profile, then the
/// skin's texture ids and model (`PlayerSkin.Patch`: "texture", "cape", "elytra", "model").
fn profile_nbt(p: &horizon_protocol::entity_data::Profile) -> Tag {
    let mut entries: Vec<(&'static str, Tag)> = Vec::new();
    if let Some(name) = &p.name {
        entries.push(("name", string(name)));
    }
    if let Some(id) = p.uuid {
        entries.push((
            "id",
            Tag::IntArray(vec![
                (id >> 96) as i32,
                (id >> 64) as i32,
                (id >> 32) as i32,
                id as i32,
            ]),
        ));
    }
    if !p.properties.is_empty() {
        let properties = p
            .properties
            .iter()
            .map(|property| {
                let mut entries: Vec<(&'static str, Tag)> = vec![
                    ("name", string(&property.name)),
                    ("value", string(&property.value)),
                ];
                if let Some(signature) = &property.signature {
                    entries.push(("signature", string(signature)));
                }
                Tag::compound(entries)
            })
            .collect();
        entries.push(("properties", Tag::List(properties)));
    }
    for (key, texture) in [
        ("texture", &p.body),
        ("cape", &p.cape),
        ("elytra", &p.elytra),
    ] {
        if let Some(texture) = texture {
            entries.push((key, string(texture)));
        }
    }
    if let Some(slim) = p.slim {
        entries.push(("model", string(if slim { "slim" } else { "wide" })));
    }
    Tag::compound(entries)
}
/// `ResolvableProfile.CODEC` read back: the compound `profile_nbt` writes, or a
/// bare player name (`Codec.withAlternative(FULL_CODEC, PLAYER_NAME, ...)`).
fn profile_from_nbt(tag: &Tag) -> Option<horizon_protocol::entity_data::Profile> {
    if let Tag::String(name) = tag {
        return Some(horizon_protocol::entity_data::Profile {
            name: Some(name.to_string_lossy()),
            uuid: None,
            properties: Vec::new(),
            body: None,
            cape: None,
            elytra: None,
            slim: None,
        });
    }
    let property = |name: String, value: &Tag, signature: Option<String>| match value {
        Tag::String(v) => Some(horizon_protocol::packets::login::Property {
            name,
            value: v.to_string_lossy(),
            signature,
        }),
        _ => None,
    };
    let properties: Vec<horizon_protocol::packets::login::Property> = match tag.get("properties") {
        // `ExtraCodecs.PROPERTY_MAP`: a list of properties ...
        Some(Tag::List(list)) => list
            .iter()
            .filter_map(|p| {
                let name = match p.get("name")? {
                    Tag::String(s) => s.to_string_lossy(),
                    _ => return None,
                };
                let signature = match p.get("signature") {
                    Some(Tag::String(s)) => Some(s.to_string_lossy()),
                    _ => None,
                };
                property(name, p.get("value")?, signature)
            })
            .collect(),
        // ... or a map from a name to its values.
        Some(Tag::Compound(map)) => map
            .iter()
            .flat_map(|(name, values)| match values {
                Tag::List(values) => values
                    .iter()
                    .filter_map(|v| property(name.to_string_lossy(), v, None))
                    .collect::<Vec<_>>(),
                _ => Vec::new(),
            })
            .collect(),
        _ => Vec::new(),
    };
    let text = |key: &str| match tag.get(key) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    };
    Some(horizon_protocol::entity_data::Profile {
        name: text("name"),
        uuid: uuid_from_tag(tag.get("id")).map(|a| {
            a.iter()
                .fold(0u128, |u, &x| (u << 32) | u128::from(x as u32))
        }),
        properties,
        body: text("texture"),
        cape: text("cape"),
        elytra: text("elytra"),
        slim: text("model").map(|model| model == "slim"),
    })
}
/// `ConversionTracker.addAdditionalSaveData`: vanilla's conversion time, -1
/// while the mob is not converting. `counter2` is that time plus one while it
/// converts and 0 when it does not (see `mobs/undead.rs`).
fn conversion_time(m: &Mob) -> i32 {
    if m.extra.counter2 > 0 {
        m.extra.counter2 - 1
    } else {
        -1
    }
}
/// `BlockState.CODEC`: the block's name when the state is that block's
/// default, `{id, properties}` for any other state.
pub fn state_to_nbt(registry: &BlockRegistry, state: BlockStateId) -> Tag {
    match registry.state(state) {
        // 1.21.5's BlockState.CODEC is always a map: `{Name, Properties?}`.
        Some(s) => s.to_nbt(),
        None => Tag::compound([("Name", string("minecraft:air"))]),
    }
}
/// `BlockState.CODEC` read back: a block name or `{id, properties}` (or the
/// legacy `{Name, Properties}`). A name the registry knows only as a block
/// reads as its default state, and one it does not know at all as `None`.
pub fn state_from_nbt(registry: &BlockRegistry, tag: &Tag) -> Option<BlockStateId> {
    let state = match tag.get("Name") {
        Some(Tag::String(name)) => BlockState {
            name: name.to_string_lossy(),
            properties: match tag.get("Properties") {
                Some(Tag::Compound(p)) => p
                    .iter()
                    .filter_map(|(k, v)| match v {
                        Tag::String(v) => Some((k.to_string_lossy(), v.to_string_lossy())),
                        _ => None,
                    })
                    .collect(),
                _ => Default::default(),
            },
        },
        _ => BlockState::from_nbt(tag).ok()?,
    };
    registry
        .id(&state)
        .or_else(|| registry.default_state(&state.name))
}
/// `BlockState.isAir`: air, cave air and void air.
fn is_air(registry: &BlockRegistry, state: BlockStateId) -> bool {
    registry.state(state).is_some_and(|s| {
        matches!(
            s.name.as_str(),
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
        )
    })
}
/// `AngerManagement.codec` (write): the resolved suspects' UUID/anger pairs
/// and the unresolved UUID pairs as `{suspects: [{uuid, anger}]}`.
pub fn warden_anger_to_nbt(
    anger: &crate::mobs::warden::AngerManagement,
    uuid_of: impl FnMut(crate::mobs::Who) -> Option<[i32; 4]>,
) -> Tag {
    let suspects = anger
        .create_uuid_anger_pairs(uuid_of)
        .into_iter()
        .map(|(uuid, anger)| {
            Tag::compound([
                ("uuid", Tag::IntArray(uuid.to_vec())),
                ("anger", Tag::Int(anger)),
            ])
        })
        .collect();
    Tag::compound([("suspects", Tag::List(suspects))])
}
/// `AngerManagement.codec` (read): the saved UUID/anger pairs stay unresolved
/// (`angerByUuid`) until the entities are in the level. A malformed compound
/// fails the codec, as vanilla's `orElseGet(empty)` does.
pub fn warden_anger_from_nbt(tag: Option<&Tag>) -> crate::mobs::warden::AngerManagement {
    use crate::mobs::warden::AngerManagement;
    let Some(tag) = tag else {
        return AngerManagement::default();
    };
    let Some(Tag::List(suspects)) = tag.get("suspects") else {
        return AngerManagement::default();
    };
    let mut pairs = Vec::with_capacity(suspects.len());
    for e in suspects {
        let Some(uuid) = crate::save::uuid_from_tag(e.get("uuid")) else {
            return AngerManagement::default();
        };
        let Some(anger) = number(e.get("anger")) else {
            return AngerManagement::default();
        };
        let Ok(anger) = i32::try_from(anger) else {
            return AngerManagement::default();
        };
        if anger < 0 {
            return AngerManagement::default();
        }
        pairs.push((uuid, anger));
    }
    AngerManagement::from_uuid_pairs(pairs)
}
/// `LivingEntity.addAdditionalSaveData` / `readAdditionalSaveData`: the
/// 1.21.5 last-hurt-by bookkeeping (`HurtByTimestamp` plus `last_hurt_by_mob`,
/// `ticks_since_last_hurt_by_mob` and `last_hurt_by_player` /
/// `last_hurt_by_player_memory_time`). UUIDs the entity id cannot name are
/// filled by the world's save (persist) and read back as an unresolved target.
fn write_last_hurt_by(m: &Mob, map: &mut Compound, raw: Option<&Tag>) {
    use crate::mobs::Who;
    for key in [
        "last_hurt_by_mob",
        "ticks_since_last_hurt_by_mob",
        "last_hurt_by_player",
        "last_hurt_by_player_memory_time",
    ] {
        map.remove(&key.into());
    }
    if let Some(Who::Mob(_)) = m.ai.last_hurt_by {
        let ticks = (m.age as i32)
            .saturating_sub(m.ai.last_hurt_by_time)
            .max(0);
        let raw_ticks = raw.and_then(|t| number(t.get("ticks_since_last_hurt_by_mob")));
        if raw_ticks == Some(i64::from(ticks))
            && let Some(tag @ Tag::IntArray(_)) = raw.and_then(|t| t.get("last_hurt_by_mob"))
        {
            map.insert("last_hurt_by_mob".into(), tag.clone());
        }
        map.insert("ticks_since_last_hurt_by_mob".into(), Tag::Int(ticks));
    }
    if m.ai.last_hurt_by_player > 0 {
        let raw_player = raw.and_then(|t| t.get("last_hurt_by_player"));
        let uuid = match raw_player {
            Some(Tag::IntArray(a)) if a.len() == 4 => a.clone(),
            _ => player_uuid().to_vec(),
        };
        map.insert("last_hurt_by_player".into(), Tag::IntArray(uuid));
        map.insert(
            "last_hurt_by_player_memory_time".into(),
            Tag::Int(m.ai.last_hurt_by_player),
        );
    }
}
fn read_last_hurt_by(m: &mut Mob, tag: &Tag) {
    use crate::mobs::Who;
    m.ai.last_hurt_by_time = number(tag.get("HurtByTimestamp")).unwrap_or(0) as i32;
    let player = tag
        .get("last_hurt_by_player")
        .and_then(|t| uuid_from_tag(Some(t)));
    m.ai.last_hurt_by_player = if player.is_some() {
        number(tag.get("last_hurt_by_player_memory_time"))
            .unwrap_or(0)
            .max(0) as i32
    } else {
        0
    };
    m.ai.last_hurt_by = None;
    let ticks = number(tag.get("ticks_since_last_hurt_by_mob"));
    let has_mob = tag
        .get("last_hurt_by_mob")
        .and_then(|t| uuid_from_tag(Some(t)))
        .is_some();
    if has_mob || ticks.is_some() {
        if let Some(ticks) = ticks {
            m.ai.last_hurt_by_time = (m.age as i32).saturating_sub(ticks as i32);
        }
        m.ai.last_hurt_by = Some(Who::Mob(0));
    }
    if m.ai.last_hurt_by_player > 0 && player.is_some() {
        m.ai.last_hurt_by = Some(Who::Player);
    }
}
/// The mob's entity compound. `registry` is what writes a field holding a block
/// state (an enderman's `carriedBlockState`): without one, a caller that has no
/// resources (unit tests, structure templates) keeps whatever the loaded
/// compound had for it.
pub fn mob_to_nbt(
    m: &Mob,
    uuid: [i32; 4],
    raw: Option<&Tag>,
    registry: Option<&BlockRegistry>,
) -> Tag {
    use crate::mobs::Species as S;
    let base = Base {
        id: &m.kind.id,
        uuid,
        position: m.position,
        motion: m.velocity,
        rotation: [m.yaw, m.head_pitch],
        on_ground: m.on_ground,
        fall_distance: m.fall_distance,
    };
    let mut tag = base.tag(raw);
    for (key, value) in [
        (
            "Fire",
            Tag::Short(m.fire_ticks.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16),
        ),
        ("Air", Tag::Short(m.air as i16)),
        ("Health", Tag::Float(m.health.max(0.0).to_bits())),
        ("AbsorptionAmount", Tag::Float(m.absorption.to_bits())),
        (
            "HurtTime",
            Tag::Short(m.hurt_time.clamp(0, i32::from(i16::MAX)) as i16),
        ),
        (
            "DeathTime",
            Tag::Short(m.death_time.clamp(0, i32::from(i16::MAX)) as i16),
        ),
        ("HurtByTimestamp", Tag::Int(m.ai.last_hurt_by_time)),
        ("PersistenceRequired", Tag::Byte(i8::from(m.persistent))),
    ] {
        put(&mut tag, key, value);
    }
    // 1.21.5 `Mob.addAdditionalSaveData` persists neither `home_radius` nor
    // `home_pos` (runtime `restrictCenter`/`restrictRadius` are not saved).
    // The species that own `home_pos` (Turtle, Creaking) write it below; clear
    // stale raw keys for every other species first.
    let Tag::Compound(map) = &mut tag else {
        unreachable!()
    };
    write_last_hurt_by(m, map, raw);
    // LivingEntity.addAdditionalSaveData: `sleeping_pos` while asleep; cleared
    // otherwise so a stale raw position does not keep a mob in bed.
    match crate::mobs::villager::sleeping_pos(m) {
        Some(p) => {
            map.insert("sleeping_pos".into(), Tag::IntArray(p.to_vec()));
        }
        None => {
            map.remove(&"sleeping_pos".into());
        }
    }
    map.remove(&"home_radius".into());
    map.remove(&"home_pos".into());
    // AbstractFish/Axolotl.addAdditionalSaveData always write the flag.
    // Tadpole.fromBucket is always true, and its setter ignores loaded input.
    let from_bucket = match m.species() {
        S::Tadpole => Some(true),
        S::Cod | S::Salmon | S::Pufferfish | S::TropicalFish | S::Axolotl => {
            Some(m.extra.from_bucket)
        }
        _ => None,
    };
    if let Some(value) = from_bucket {
        put(&mut tag, "FromBucket", Tag::Byte(i8::from(value)));
    }
    // Mob.addAdditionalSaveData: the death loot table, and its seed when set;
    // both clear when unset so a stale raw value cannot come back.
    if let Some(table) = &m.extra.death_loot_table {
        put(&mut tag, "DeathLootTable", string(table));
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"DeathLootTable".into());
    }
    if m.extra.death_loot_seed != 0 {
        put(
            &mut tag,
            "DeathLootTableSeed",
            Tag::Long(m.extra.death_loot_seed),
        );
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"DeathLootTableSeed".into());
    }
    // `NeutralMob.addPersistentAngerSaveData`: only an angry mob saves its
    // anger. The end is an absolute game time and the target is the entity
    // the mob is angry at; a calm one leaves both keys out (1.21.5, and V0
    // passive wolves, iron golems and endermen had neither).
    if persistent_anger(m.species()) {
        let angry = m.extra.anger_end > 0
            || m.extra.anger > 0
            || m.extra.angry_at.is_some()
            || m.ai.angry_at_ref.is_some();
        if angry {
            put(
                &mut tag,
                "anger_end_time",
                Tag::Long(if m.extra.anger_end > 0 {
                    m.extra.anger_end
                } else {
                    -1
                }),
            );
            match m.extra.angry_at {
                Some(crate::mobs::Who::Player) => {
                    let uuid = m.ai.angry_at_ref.unwrap_or_else(player_uuid);
                    put(&mut tag, "angry_at", Tag::IntArray(uuid.to_vec()));
                }
                Some(crate::mobs::Who::Mob(_)) => match m.ai.angry_at_ref {
                    Some(uuid) => put(&mut tag, "angry_at", Tag::IntArray(uuid.to_vec())),
                    None => {
                        if let Tag::Compound(map) = &mut tag {
                            map.remove(&"angry_at".into());
                        }
                    }
                },
                None => {
                    // A loaded target UUID still unresolved (no target yet) stays
                    // named by the save while its anger runs (`mob_tree_nbt`
                    // stamps anger_end_time -1 once the anger is over).
                    if let Some(uuid) = m.ai.angry_at_ref.filter(|_| m.extra.anger_end > 0) {
                        put(&mut tag, "angry_at", Tag::IntArray(uuid.to_vec()));
                    } else if let Tag::Compound(map) = &mut tag {
                        map.remove(&"angry_at".into());
                    }
                }
            }
        } else if let Tag::Compound(map) = &mut tag {
            map.remove(&"anger_end_time".into());
            map.remove(&"angry_at".into());
        }
    }
    // `Mannequin.addAdditionalSaveData`: the profile whose skin it wears, whether it
    // is `immovable`, and its description (the default is not written; none is `hide_description`).
    if m.species() == crate::mobs::Species::Mannequin {
        if let Some(profile) = &m.profile {
            put(&mut tag, "profile", profile_nbt(profile));
        }
        put(
            &mut tag,
            "immovable",
            Tag::Byte(i8::from(m.extra.immovable)),
        );
        match &m.extra.description {
            crate::mobs::MannequinDescription::Default => {}
            crate::mobs::MannequinDescription::Hidden => {
                put(&mut tag, "hide_description", Tag::Byte(1));
            }
            crate::mobs::MannequinDescription::Custom(component) => {
                put(&mut tag, "description", component.clone());
            }
        }
    }
    // `Entity.saveWithoutId` writes the flag only when set.
    if m.name_visible {
        put(&mut tag, "CustomNameVisible", Tag::Byte(1));
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"CustomNameVisible".into());
    }
    // A styled name from the save stays unless the name changed; an unset name
    // clears a stale raw value.
    match &m.custom_name {
        Some(name) if custom_name(&tag).as_deref() != Some(name.as_str()) => {
            put(&mut tag, "CustomName", Tag::String(name.as_str().into()));
        }
        Some(_) => {}
        None => {
            if let Tag::Compound(map) = &mut tag {
                map.remove(&"CustomName".into());
            }
        }
    }
    let Tag::Compound(map) = &mut tag else {
        return tag;
    };
    for (key, on) in [
        ("NoAI", m.no_ai),
        ("Silent", m.silent),
        ("NoGravity", m.no_gravity),
        ("Glowing", m.glowing),
    ] {
        if on {
            map.insert(key.into(), Tag::Byte(1));
        } else {
            map.remove(&horizon_world::nbt::JavaString::from(key));
        }
    }
    // LivingEntity.addAdditionalSaveData: `active_effects` only when there are
    // any (MobEffectInstance.CODEC; a mob's effects are never ambient, and one
    // given with `hideParticles` shows neither particles nor its icon).
    if m.extra.effects.is_empty() {
        map.remove(&horizon_world::nbt::JavaString::from("active_effects"));
    } else {
        let effects = m
            .extra
            .effects
            .iter()
            .map(|&(effect, duration, amplifier)| {
                let shown = !m.extra.hidden_effects.contains(&effect);
                let ambient = m.extra.ambient_effects.contains(&effect);
                let mut e = vec![("id", string(crate::brewing::namespaced(effect)))];
                // MobEffectInstance.CODEC: an amplifier of 0 (its default) and
                // a duration of 0 (its default) are both omitted. The codec's
                // amplifier is a Byte clamped to 0..=255.
                let amplifier = amplifier.clamp(0, 255);
                if amplifier != 0 {
                    e.push(("amplifier", Tag::Byte(amplifier as u8 as i8)));
                }
                if duration != 0 {
                    e.push(("duration", Tag::Int(duration)));
                }
                if ambient {
                    e.push(("ambient", Tag::Byte(1)));
                }
                if !shown {
                    e.push(("show_particles", Tag::Byte(0)));
                }
                // show_icon is always written, at its default too.
                e.push(("show_icon", Tag::Byte(i8::from(shown))));
                Tag::compound(e)
            });
        map.insert("active_effects".into(), Tag::List(effects.collect()));
    }
    map.insert(
        "Invulnerable".into(),
        Tag::Byte(i8::from(m.invulnerable_flag)),
    );
    map.insert(
        "LeftHanded".into(),
        Tag::Byte(i8::from(m.extra.left_handed)),
    );
    // Keys of older formats that structure templates still carry.
    for key in [
        "HandItems",
        "ArmorItems",
        "HandDropChances",
        "ArmorDropChances",
        "Dimension",
        "Leashed",
        "SleepingX",
        "SleepingY",
        "SleepingZ",
    ] {
        map.remove(&horizon_world::nbt::JavaString::from(key));
    }
    if m.ticks_frozen > 0 {
        map.insert("TicksFrozen".into(), Tag::Int(m.ticks_frozen));
    } else {
        map.remove(&horizon_world::nbt::JavaString::from("TicksFrozen"));
    }
    map.insert("FallFlying".into(), Tag::Byte(i8::from(m.extra.fall_flying)));
    // Mob.addAdditionalSaveData writes the live pick-up flag, overwriting
    // whatever the raw compound carried.
    map.insert(
        "CanPickUpLoot".into(),
        Tag::Byte(i8::from(m.can_pick_up_loot())),
    );
    // 26.3-only fields: not part of the 1.21.5 schema.
    for key in ["current_impulse_context_reset_grace_time", "AgeLocked"] {
        map.remove(&horizon_world::nbt::JavaString::from(key));
    }
    map.entry("Brain".into())
        .or_insert_with(|| Tag::compound([("memories", Tag::Compound(Compound::new()))]));
    // What the mob's class saves: a content mod's living type saves as its
    // template does (the `id` written above stays its own).
    let id = m.kind.class_id();
    // AgeableMob.addAdditionalSaveData: every AgeableMob saves Age and
    // ForcedAge; a tadpole saves its own Age.
    let species = m.species();
    if saves_age(species) {
        map.insert("Age".into(), Tag::Int(m.extra.age));
        if species != crate::mobs::Species::Tadpole {
            map.insert("ForcedAge".into(), Tag::Int(m.extra.forced_age));
        }
    } else {
        // Not an AgeableMob: drop any Age/ForcedAge a raw input compound carried.
        for key in ["Age", "ForcedAge"] {
            map.remove(&key.into());
        }
    }
    // Animal.addAdditionalSaveData: the love ticks left, whatever the save had;
    // LoveCause is cleared when there is none.
    if is_animal(id) {
        map.insert("InLove".into(), Tag::Int(m.extra.in_love));
        // Animal.addAdditionalSaveData: the player who fed it.
        if let Some(cause) = m.extra.love_cause {
            map.insert("LoveCause".into(), Tag::IntArray(cause.to_vec()));
        } else {
            map.remove(&"LoveCause".into());
        }
    } else {
        map.remove(&"LoveCause".into());
    }
    let species = m.species();
    // `VariantUtils.writeVariant`: only the species that store the name. A
    // mooshroom saves `Type` (below), a fox `Type`, a horse and a llama a
    // packed `Variant` int, so those report the component but save no name.
    if crate::mobs::finalize::saves_variant_name(species)
        && let Some((_, variant)) =
            crate::mobs::finalize::species_variant_component(species, m.extra.variant)
    {
        map.insert("variant".into(), string(&variant));
    }
    if species == crate::mobs::Species::Chicken {
        map.insert("EggLayTime".into(), Tag::Int(m.extra.egg_time));
    }
    // `Wolf.addAdditionalSaveData` writes `sound_variant` unconditionally,
    // the default `minecraft:classic` included; `WolfSoundVariants` is the
    // only sound variant registry in 1.21.5. Every other species saves no
    // `sound_variant` (cats, chickens, cows and pigs got theirs in 26.3), so
    // a stale raw key is dropped.
    if species == crate::mobs::Species::Wolf {
        let sounds = crate::mobs::finalize::sound_variants(species);
        let sound = m
            .extra
            .sound_variant
            .and_then(|i| sounds.get(i as usize))
            .copied()
            .unwrap_or("classic");
        map.insert(
            "sound_variant".into(),
            string(&format!("minecraft:{sound}")),
        );
    } else {
        map.remove(&"sound_variant".into());
    }
    match id {
        // Fox.addAdditionalSaveData; Horizon models only the type, the
        // flags and no trusted players yet.
        "minecraft:fox" => {
            let kind = if m.extra.variant == 1 { "snow" } else { "red" };
            map.insert("Type".into(), string(kind));
            // The trusted UUIDs (`Fox.TRUSTED_LIST_CODEC`: a list of int arrays).
            map.insert(
                "Trusted".into(),
                Tag::List(
                    crate::mobs::fox::trusted_entities(m)
                        .map(|uuid| Tag::IntArray(uuid.to_vec()))
                        .collect(),
                ),
            );
            for (key, bit) in [
                ("Sleeping", crate::mobs::fox::SLEEPING),
                ("Sitting", crate::mobs::fox::SITTING),
                ("Crouching", crate::mobs::fox::CROUCHING),
            ] {
                map.insert(
                    key.into(),
                    Tag::Byte(i8::from(crate::mobs::fox::flag(m, bit))),
                );
            }
        }
        // MushroomCow.addAdditionalSaveData: the Variant codec's name and the
        // stew effects, written only while it holds any (storeNullable).
        "minecraft:mooshroom" => {
            let kind = if m.extra.variant == 1 { "brown" } else { "red" };
            map.insert("Type".into(), string(kind));
            match &m.extra.stew_effects {
                Some(effects) => {
                    let list = effects.iter().map(|(id, duration)| {
                        let mut entry = vec![("id", string(id))];
                        // SuspiciousStewEffects.Entry leaves out the default.
                        if *duration != 160 {
                            entry.push(("duration", Tag::Int(*duration)));
                        }
                        Tag::compound(entry)
                    });
                    map.insert("stew_effects".into(), Tag::List(list.collect()));
                }
                None => {
                    map.remove(&horizon_world::nbt::JavaString::from("stew_effects"));
                }
            }
        }
        // Rabbit.addAdditionalSaveData (the legacy id; 99 is the killer bunny).
        "minecraft:rabbit" => {
            map.insert("RabbitType".into(), Tag::Int(i32::from(m.extra.variant)));
            map.insert(
                "MoreCarrotTicks".into(),
                Tag::Int(m.extra.more_carrot_ticks),
            );
        }
        "minecraft:goat" => {
            map.insert(
                "IsScreamingGoat".into(),
                Tag::Byte(i8::from(m.extra.screaming)),
            );
            let [left, right] = m.extra.lost_horns;
            map.insert("HasLeftHorn".into(), Tag::Byte(i8::from(!left)));
            map.insert("HasRightHorn".into(), Tag::Byte(i8::from(!right)));
        }
        "minecraft:creeper" => {
            map.insert("Fuse".into(), Tag::Short(m.max_swell as i16));
            map.entry("ExplosionRadius".into()).or_insert(Tag::Byte(3));
            map.insert("powered".into(), Tag::Byte(i8::from(m.extra.charged)));
            map.insert("ignited".into(), Tag::Byte(i8::from(m.extra.flag)));
        }
        // `Ocelot.addAdditionalSaveData`.
        "minecraft:ocelot" => {
            map.insert("Trusting".into(), Tag::Byte(i8::from(m.extra.trusting)));
        }
        "minecraft:cat" => {
            if let Some(owner) = m.extra.owner {
                map.insert("Owner".into(), Tag::IntArray(owner.to_vec()));
            } else {
                map.remove(&"Owner".into());
            }
            map.insert("Sitting".into(), Tag::Byte(i8::from(m.extra.sitting)));
            map.insert("CollarColor".into(), Tag::Byte(m.extra.color as i8));
        }
        "minecraft:wolf" => {
            if let Some(owner) = m.extra.owner {
                map.insert("Owner".into(), Tag::IntArray(owner.to_vec()));
            } else {
                map.remove(&"Owner".into());
            }
            map.insert("Sitting".into(), Tag::Byte(i8::from(m.extra.sitting)));
            map.insert("CollarColor".into(), Tag::Byte(m.extra.color as i8));
        }
        "minecraft:panda" => {
            use crate::mobs::panda::GENES;
            for (key, gene) in [
                ("MainGene", m.extra.variant),
                ("HiddenGene", m.extra.variant2),
            ] {
                map.insert(
                    key.into(),
                    string(GENES[usize::from(gene).min(GENES.len() - 1)]),
                );
            }
        }
        "minecraft:piglin" | "minecraft:piglin_brute" | "minecraft:hoglin" => {
            // Only Piglin.addAdditionalSaveData writes CannotHunt.
            if id == "minecraft:piglin_brute" {
                map.remove(&"CannotHunt".into());
            }
            map.insert(
                "IsImmuneToZombification".into(),
                Tag::Byte(i8::from(m.extra.flag2)),
            );
            map.insert("TimeInOverworld".into(), Tag::Int(m.extra.counter2));
            if id == "minecraft:hoglin" {
                // Hoglin.addAdditionalSaveData always writes the flag, 0/1
                // (V0 hoglins saved CannotBeHunted:0b).
                map.insert(
                    "CannotBeHunted".into(),
                    Tag::Byte(i8::from(m.extra.cannot_be_hunted)),
                );
            }
            if id == "minecraft:piglin" {
                // InventoryCarrier.writeInventoryToTag.
                map.insert(
                    "Inventory".into(),
                    Tag::List(
                        m.extra
                            .inventory
                            .iter()
                            .map(crate::save::item_to_nbt)
                            .collect(),
                    ),
                );
            }
        }
        "minecraft:horse"
        | "minecraft:donkey"
        | "minecraft:mule"
        | "minecraft:skeleton_horse"
        | "minecraft:zombie_horse"
        | "minecraft:llama"
        | "minecraft:trader_llama" => {
            map.insert("Tame".into(), Tag::Byte(i8::from(m.extra.tame)));
            map.insert("Temper".into(), Tag::Int(i32::from(m.extra.variant3)));
            map.insert("Bred".into(), Tag::Byte(i8::from(m.extra.bred)));
            // AbstractHorse.addAdditionalSaveData; Horizon does not model the
            // eating haystack yet.
            map.entry("EatingHaystack".into()).or_insert(Tag::Byte(0));
            if let Some(owner) = m.extra.owner {
                map.insert("Owner".into(), Tag::IntArray(owner.to_vec()));
            }
            if id == "minecraft:horse" {
                let v = i32::from(m.extra.variant) | i32::from(m.extra.variant2) << 8;
                map.insert("Variant".into(), Tag::Int(v));
            }
            let llama = crate::mobs::llama::is_llama(m.species());
            if llama {
                crate::mobs::llama::to_nbt(m, map);
            }
            // Only llamas, donkeys and mules carry chests.
            if llama || matches!(id, "minecraft:donkey" | "minecraft:mule") {
                map.insert("ChestedHorse".into(), Tag::Byte(i8::from(m.extra.chested)));
            }
            if m.extra.chested && !m.extra.items.is_empty() {
                map.insert("Items".into(), crate::save::encode_items(&m.extra.items));
            } else {
                map.remove(&"Items".into());
            }
            let mut equipment = Vec::new();
            if let Some(saddle) = m.saddle_item() {
                equipment.push(("saddle", crate::save::item_to_nbt(&saddle)));
            }
            if let Some(armor) = &m.extra.body {
                equipment.push((
                    "body",
                    Tag::compound([("id", string(armor)), ("count", Tag::Int(1))]),
                ));
            }
            // A helmet given to the mount (say by `/item ... armor.head`)
            // keeps its own slot.
            if let Some(helmet) = &m.extra.head {
                equipment.push((
                    "head",
                    Tag::compound([("id", string(helmet)), ("count", Tag::Int(1))]),
                ));
            }
            if equipment.is_empty() {
                map.remove(&"equipment".into());
            } else {
                map.insert("equipment".into(), Tag::compound(equipment));
            }
            let modelled = [
                ("minecraft:max_health", f64::from(m.attrs.max_health)),
                ("minecraft:movement_speed", m.attrs.speed),
                ("minecraft:jump_strength", m.extra.vector[0]),
            ];
            // AttributeMap.pack writes the instances that exist: the ones the
            // entity was loaded with, or all three randomized by finalizeSpawn.
            let attributes = match map.get(&"attributes".into()) {
                Some(Tag::List(list)) => list
                    .iter()
                    .map(|a| {
                        let id = text(a.get("id"));
                        let value = modelled.iter().find(|(m, _)| Some(*m) == id.as_deref());
                        match (a, value) {
                            (Tag::Compound(c), Some((_, v))) => {
                                let mut c = c.clone();
                                c.insert("base".into(), Tag::Double(v.to_bits()));
                                Tag::Compound(c)
                            }
                            _ => a.clone(),
                        }
                    })
                    .collect(),
                _ => modelled
                    .iter()
                    .map(|(id, v)| {
                        Tag::compound([("id", string(id)), ("base", Tag::Double(v.to_bits()))])
                    })
                    .collect(),
            };
            map.insert("attributes".into(), Tag::List(attributes));
        }
        "minecraft:pig" | "minecraft:strider" => {
            let mut equipment = match map.get(&"equipment".into()) {
                Some(Tag::Compound(c)) => c.clone(),
                _ => Compound::new(),
            };
            if let Some(saddle) = m.saddle_item() {
                equipment.insert("saddle".into(), crate::save::item_to_nbt(&saddle));
            } else {
                equipment.remove(&"saddle".into());
            }
            map.insert("equipment".into(), Tag::Compound(equipment));
        }
        "minecraft:bat" => {
            map.insert("BatFlags".into(), Tag::Byte(i8::from(m.extra.flag)));
        }
        "minecraft:turtle" => {
            map.insert("has_egg".into(), Tag::Byte(i8::from(m.extra.flag)));
            // Turtle.addAdditionalSaveData always writes home_pos; a turtle
            // without one saved is at home where it stands.
            let home = m.extra.home.unwrap_or([
                m.position.x.floor() as i32,
                m.position.y.floor() as i32,
                m.position.z.floor() as i32,
            ]);
            map.insert("home_pos".into(), Tag::IntArray(home.to_vec()));
        }
        "minecraft:creaking" => {
            // home_pos: the heart it is bound to (storeNullable: absent when
            // it is not bound).
            if let Some(home) = m.extra.home {
                map.insert("home_pos".into(), Tag::IntArray(home.to_vec()));
            } else {
                map.remove(&"home_pos".into());
            }
        }
        "minecraft:zombie_villager" => {
            map.insert("VillagerData".into(), villager_data(m));
            let xp = m.extra.trade.as_deref().map_or(0, |t| t.xp);
            map.insert("Xp".into(), Tag::Int(xp));
            put_offers(map, m);
            crate::mobs::zombie_villager::write_nbt(m, map);
        }
        "minecraft:villager" => {
            map.insert("VillagerData".into(), villager_data(m));
            let t = m.extra.trade.as_deref().cloned().unwrap_or_default();
            map.insert("Xp".into(), Tag::Int(t.xp));
            map.insert("LastRestock".into(), Tag::Long(t.last_restock));
            map.insert("RestocksToday".into(), Tag::Int(t.restocks_today));
            put_offers(map, m);
            put_memories(map, m);
            crate::mobs::villager::write_nbt(m, map);
        }
        // Dolphin.addAdditionalSaveData: the fish it was fed, and how wet it is.
        "minecraft:dolphin" => {
            map.insert("GotFish".into(), Tag::Byte(i8::from(m.extra.flag)));
            map.insert("Moistness".into(), Tag::Int(m.extra.counter));
        }
        "minecraft:wandering_trader" => {
            put_offers(map, m);
            // WanderingTrader.addAdditionalSaveData: the visit's countdown and
            // the place it is walking to, a BlockPos codec (an int array).
            map.insert("DespawnDelay".into(), Tag::Int(m.extra.ints[5]));
            if let Some(p) = m.extra.point {
                // The trader keeps its target as a position; the tag is a
                // BlockPos, so only the block it is in is saved.
                map.insert(
                    "wander_target".into(),
                    Tag::IntArray(vec![
                        p[0].floor() as i32,
                        p[1].floor() as i32,
                        p[2].floor() as i32,
                    ]),
                );
            }
        }
        "minecraft:axolotl" => {
            write_axolotl_memories(m, map);
            map.insert(
                "Variant".into(),
                Tag::Int(i32::from(m.extra.variant.min(4))),
            );
        }
        "minecraft:parrot" => {
            map.insert(
                "Variant".into(),
                Tag::Int(i32::from(m.extra.variant.min(4))),
            );
            if let Some(owner) = m.extra.owner {
                map.insert("Owner".into(), Tag::IntArray(owner.to_vec()));
            } else {
                map.remove(&"Owner".into());
            }
            map.insert("Sitting".into(), Tag::Byte(i8::from(m.extra.sitting)));
        }
        "minecraft:salmon" => {
            let size = SALMON_SIZES[usize::from(m.extra.variant).min(2)];
            map.insert("type".into(), string(size));
        }
        // Pufferfish.addAdditionalSaveData: the puff state (0 small, 1 mid,
        // 2 full).
        "minecraft:pufferfish" => {
            map.insert("PuffState".into(), Tag::Int(m.extra.size));
        }
        // TropicalFish.addAdditionalSaveData: the packed variant.
        "minecraft:tropical_fish" => {
            let pattern = m.extra.variant.min(11);
            let packed = i32::from(pattern >= 6)
                | i32::from(pattern % 6) << 8
                | i32::from(m.extra.variant2 & 15) << 16
                | i32::from(m.extra.variant3 & 15) << 24;
            map.insert("Variant".into(), Tag::Int(packed));
        }
        "minecraft:allay" => {
            // InventoryCarrier: the fetched stack; the liked player memory.
            let inv = crate::mobs::allay::inventory(m)
                .map(item_to_nbt)
                .into_iter()
                .collect();
            map.insert("Inventory".into(), Tag::List(inv));
            if let Some(st) = &m.extra.allay {
                map.insert("listener".into(), st.vibration.to_nbt());
            }
            map.insert(
                "DuplicationCooldown".into(),
                Tag::Long(i64::from(m.extra.egg_time)),
            );
            let mut memories: Vec<(&str, Tag)> = Vec::new();
            if m.extra.tame {
                memories.push((
                    "minecraft:liked_player",
                    Tag::compound([(
                        "value",
                        Tag::IntArray(m.extra.owner.unwrap_or([0, 0, 0, 1]).to_vec()),
                    )]),
                ));
            }
            // GlobalPos.CODEC, and the cooldown while it runs.
            if let Some(liked) = m.extra.allay.as_ref().and_then(|st| st.noteblock) {
                memories.push((
                    "minecraft:liked_noteblock",
                    Tag::compound([(
                        "value",
                        Tag::compound([
                            ("dimension", string(liked.dimension)),
                            ("pos", Tag::IntArray(liked.pos.to_vec())),
                        ]),
                    )]),
                ));
            }
            if m.extra.ints[2] > 0 {
                memories.push((
                    "minecraft:liked_noteblock_cooldown_ticks",
                    Tag::compound([("value", Tag::Int(m.extra.ints[2]))]),
                ));
            }
            // Always written, so a forgotten note block does not come back
            // from the compound the allay was loaded with.
            map.insert(
                "Brain".into(),
                Tag::compound([("memories", Tag::compound(memories))]),
            );
        }
        "minecraft:camel" | "minecraft:camel_husk" => {
            // LastPoseTick: the pose change time, negative while sitting. The
            // game time is not known here; the world's save overwrites it
            // with the real one (`camel::synced_pose_tick`).
            map.insert(
                "LastPoseTick".into(),
                Tag::Long(crate::mobs::camel::synced_pose_tick(m, 0)),
            );
            if let Some(saddle) = m.saddle_item() {
                map.insert(
                    "equipment".into(),
                    Tag::compound([("saddle", crate::save::item_to_nbt(&saddle))]),
                );
            } else {
                map.remove(&"equipment".into());
            }
        }
        "minecraft:nautilus" | "minecraft:zombie_nautilus" => {
            crate::mobs::nautilus::to_nbt(m, map);
        }
        "minecraft:sulfur_cube" => crate::mobs::sulfur_cube::to_nbt(m, map),
        "minecraft:bee" => crate::mobs::bee::to_nbt(m, map),
        "minecraft:sniffer" => crate::mobs::sniffer::to_nbt(m, map),
        "minecraft:wither" => {
            map.insert("Invul".into(), Tag::Int(m.extra.counter));
        }
        // IronGolem.addAdditionalSaveData.
        "minecraft:iron_golem" => {
            map.insert(
                "PlayerCreated".into(),
                Tag::Byte(i8::from(m.extra.player_created)),
            );
        }
        "minecraft:vindicator" => {
            if m.extra.johnny {
                map.insert("Johnny".into(), Tag::Byte(1));
            } else {
                map.remove(&"Johnny".into());
            }
        }
        "minecraft:warden" => {
            if let Some(st) = &m.extra.warden {
                map.insert("listener".into(), st.vibration.to_nbt());
                // Resolved suspects have no UUIDs here; the game's save
                // (`persist::mob_tree_nbt`) rewrites this with them.
                map.insert(
                    "anger".into(),
                    warden_anger_to_nbt(&st.anger, |_| None),
                );
            }
        }
        // Armadillo.addAdditionalSaveData: the time left to the next scute.
        "minecraft:armadillo" => {
            map.insert("scute_time".into(), Tag::Int(m.extra.egg_time));
        }
        "minecraft:ravager" => {
            map.insert("AttackTick".into(), Tag::Int(m.extra.counter));
            map.insert("StunTick".into(), Tag::Int(m.extra.counter2));
            map.insert("RoarTick".into(), Tag::Int(m.extra.anim_ticks));
        }
        "minecraft:vex" => {
            if let Some(h) = m.extra.home {
                map.insert("bound_pos".into(), Tag::IntArray(h.to_vec()));
            }
            if m.extra.egg_time > 0 {
                map.insert("life_ticks".into(), Tag::Int(m.extra.egg_time));
            }
        }
        "minecraft:endermite" => {
            map.insert("Lifetime".into(), Tag::Int(m.extra.counter));
        }
        // Enderman.addAdditionalSaveData: the block it carries, saved only
        // while it carries one.
        "minecraft:enderman" => match (m.extra.carried, registry) {
            (Some(state), Some(registry)) => {
                map.insert("carriedBlockState".into(), state_to_nbt(registry, state));
            }
            // Nothing carries a block state out without the registry, and a
            // caller without one keeps what the loaded compound had, so the
            // key is only dropped when a registry could have written it.
            (Some(_), None) | (None, None) => {}
            (None, Some(_)) => {
                map.remove(&"carriedBlockState".into());
            }
        },
        "minecraft:shulker" => {
            map.insert("AttachFace".into(), Tag::Byte(m.extra.variant3 as i8));
            map.insert("Peek".into(), Tag::Byte(m.extra.counter as i8));
            map.insert("Color".into(), Tag::Byte(m.extra.color as i8));
        }
        // GlowSquid.addAdditionalSaveData.
        "minecraft:glow_squid" => {
            map.insert(
                "DarkTicksRemaining".into(),
                Tag::Int(crate::mobs::aquatic::dark_ticks(m)),
            );
        }
        // Phantom.addAdditionalSaveData.
        "minecraft:phantom" => {
            map.insert("size".into(), Tag::Int(m.extra.size));
        }
        "minecraft:slime" | "minecraft:magma_cube" => {
            map.insert("Size".into(), Tag::Int(m.extra.size.max(1) - 1));
            map.insert("wasOnGround".into(), Tag::Byte(i8::from(m.extra.flag2)));
        }
        // Skeletons are spawned holding a bow (finalizeSpawn); a mob loaded
        // from NBT keeps only its saved equipment.
        "minecraft:skeleton" | "minecraft:stray" | "minecraft:bogged"
            if raw.is_none() && m.extra.main_hand.as_deref() == Some("minecraft:bow") =>
        {
            map.entry("equipment".into()).or_insert_with(|| {
                Tag::compound([(
                    "mainhand",
                    Tag::compound([("id", string("minecraft:bow")), ("count", Tag::Int(1))]),
                )])
            });
        }
        // Zombie and Skeleton.addAdditionalSaveData (a husk keeps Zombie's):
        // `ConversionTracker`'s conversion and affliction times, -1 when it is
        // not converting or not afflicted.
        "minecraft:zombie" | "minecraft:husk" => {
            for (key, value) in [
                ("DrownedConversionTime", conversion_time(m)),
                ("InWaterTime", m.extra.counter),
            ] {
                map.entry(key.into()).or_insert(Tag::Int(value));
            }
        }
        "minecraft:skeleton" => {
            // 1.21.5 Skeleton saves only the ConversionTracker's
            // StrayConversionTime; FreezingTime (Parched) is a later key.
            map.remove(&"FreezingTime".into());
            map.entry("StrayConversionTime".into())
                .or_insert(Tag::Int(conversion_time(m)));
        }
        // Drowned.convertsInWater is false, so its tracker never ticks: vanilla
        // saves -1 for both.
        "minecraft:drowned" => {
            for (key, value) in [
                ("DrownedConversionTime", Tag::Int(-1)),
                ("InWaterTime", Tag::Int(-1)),
            ] {
                map.entry(key.into()).or_insert(value);
            }
        }
        // Sheep.addAdditionalSaveData: its wool as it is now.
        "minecraft:sheep" => {
            map.insert("Color".into(), Tag::Byte((m.extra.color & 15) as i8));
            map.insert("Sheared".into(), Tag::Byte(i8::from(m.extra.sheared)));
        }
        // CopperGolem.addAdditionalSaveData.
        "minecraft:copper_golem" => {
            map.insert(
                "next_weather_age".into(),
                Tag::Long(m.extra.vector[0] as i64),
            );
            map.insert(
                "weather_state".into(),
                string(crate::mobs::copper_golem::WEATHER[m.extra.variant.min(3) as usize]),
            );
        }
        // Ghast.addAdditionalSaveData; Horizon's ghast fires power 1 whatever
        // is saved, so a loaded value is kept as is.
        "minecraft:ghast" => {
            map.entry("ExplosionPower".into()).or_insert(Tag::Byte(1));
        }
        _ => {}
    }
    // Zombie.addAdditionalSaveData: CanBreakDoors.
    if crate::mobs::doors::is_zombie(m.species()) {
        map.insert(
            "CanBreakDoors".into(),
            Tag::Byte(i8::from(m.extra.can_break_doors)),
        );
        // ConversionTracker.addAdditionalSaveData reads isAfflicted at save
        // time. 1.21.5 Zombie.addAdditionalSaveData saves
        // `InWaterTime = isInWater() ? inWaterTime : -1`, where `isInWater()`
        // is the cached `wasTouchingWater` (`fluids.in_water`), not eye
        // immersion (`eye_in_water`).
        if !m.fluids.in_water {
            map.insert("InWaterTime".into(), Tag::Int(-1));
        }
    }
    if matches!(
        id,
        "minecraft:zombie"
            | "minecraft:husk"
            | "minecraft:drowned"
            | "minecraft:zombie_villager"
            | "minecraft:zombified_piglin"
            | "minecraft:piglin"
            | "minecraft:zoglin"
    ) {
        map.insert("IsBaby".into(), Tag::Byte(i8::from(m.is_baby())));
    }
    if let Some(a) = m.extra.attributes.as_deref() {
        put_attributes(map, m, a);
    }
    // The attribute their load makes, which AttributeMap.pack then saves:
    // Zombie and Piglin.setBaby (even for an adult) the speed, Rabbit.setVariant
    // the attack damage.
    use crate::mobs::finalize::Attr;
    // Every other living entity's first tick makes the movement_speed instance
    // (LivingEntity.removeFrost reads it through getAttribute).
    let made = if species == crate::mobs::Species::Rabbit {
        vec![Attr::MovementSpeed, Attr::AttackDamage]
    } else {
        vec![Attr::MovementSpeed]
    };
    for attr in made {
        let base = crate::mobs::finalize::base_value(m, attr);
        let mut list = match map.get(&"attributes".into()) {
            Some(Tag::List(l)) => l.clone(),
            _ => Vec::new(),
        };
        let attr_id = format!("minecraft:{}", attr.name());
        if !list
            .iter()
            .any(|t| text(t.get("id")).as_deref() == Some(attr_id.as_str()))
        {
            // `AttributeMap.pack`'s order for the instances construction
            // makes: in `Attr::ALL` order among the known attributes
            // (movement_speed before armor), not appended after them.
            let made = Attr::ALL
                .iter()
                .position(|a| *a == attr)
                .unwrap_or(usize::MAX);
            let at = list
                .iter()
                .position(|t| {
                    let name = text(t.get("id")).unwrap_or_default();
                    let name = name.strip_prefix("minecraft:").unwrap_or(&name);
                    Attr::ALL
                        .iter()
                        .position(|a| a.name() == name)
                        .is_some_and(|i| i > made)
                })
                .unwrap_or(list.len());
            list.insert(
                at,
                Tag::compound([
                    ("id", string(&attr_id)),
                    ("base", Tag::Double(base.to_bits())),
                ]),
            );
            map.insert("attributes".into(), Tag::List(list));
        }
    }
    // Mob.addAdditionalSaveData: the chances that are not the default.
    if let Some(chances) = &m.extra.drop_chances {
        let set: Vec<(&str, Tag)> = crate::mobs::drops::SLOTS
            .iter()
            .zip(chances.iter())
            .filter(|(_, c)| **c != crate::mobs::drops::DEFAULT_DROP_CHANCE)
            .map(|(slot, c)| (*slot, Tag::Float(c.to_bits())))
            .collect();
        if set.is_empty() {
            map.remove(&"drop_chances".into());
        } else {
            map.insert("drop_chances".into(), Tag::compound(set));
        }
    }
    crate::mobs::raider::write_nbt(m, map);
    crate::mobs::riders::write_nbt(m, map);
    // LivingEntity equipment: what the mob holds now.
    if !crate::mobs::equine::is_equine(m.species()) {
        let mut equipment = match map.get(&"equipment".into()) {
            Some(Tag::Compound(c)) => c.clone(),
            _ => horizon_world::nbt::Compound::new(),
        };
        for (index, (slot, item)) in [
            ("mainhand", &m.extra.main_hand),
            ("offhand", &m.extra.off_hand),
            ("head", &m.extra.head),
            ("chest", &m.extra.chest),
            ("legs", &m.extra.legs),
            ("feet", &m.extra.feet),
        ]
        .into_iter()
        .enumerate()
        {
            if slot == "mainhand"
                && let Some(stack) = m.extra.main_hand_stack()
            {
                let mut stack = stack.clone();
                if let Some(g) = crate::mobs::gear::gear(m) {
                    stack.data_mut().enchantments = g.slots[index].clone();
                    stack.data_mut().trim = g.trims[index].clone();
                }
                equipment.insert(slot.into(), crate::save::item_to_nbt(&stack));
                continue;
            }
            // A worn piece or held item that kept its damage, name or
            // components is saved with them.
            if slot != "mainhand"
                && item.is_some()
                && let Some(stack) = crate::mobs::finalize::stored_stack(
                    m,
                    [
                        crate::mobs::finalize::MAINHAND,
                        crate::mobs::finalize::OFFHAND,
                        crate::mobs::finalize::HEAD,
                        crate::mobs::finalize::CHEST,
                        crate::mobs::finalize::LEGS,
                        crate::mobs::finalize::FEET,
                    ][index],
                )
            {
                equipment.insert(slot.into(), crate::save::item_to_nbt(&stack));
                continue;
            }
            // Enchanted or trimmed gear is saved with its components.
            if let (Some(id), Some(g)) = (item, crate::mobs::gear::gear(m))
                && (!g.slots[index].is_empty() || g.trims[index].is_some())
            {
                let mut stack = crate::items::ItemStack::new(id, 1);
                stack.data_mut().enchantments = g.slots[index].clone();
                stack.data_mut().trim = g.trims[index].clone();
                equipment.insert(slot.into(), crate::save::item_to_nbt(&stack));
                continue;
            }
            match item {
                Some(id) => {
                    let keep = slot != "mainhand"
                        && matches!(
                            equipment.get(&slot.into()).and_then(|e| e.get("id")),
                            Some(Tag::String(s)) if s.to_string_lossy() == **id
                        );
                    if slot == "head"
                        && &**id == crate::mobs::raider::BANNER
                        && crate::mobs::raider::is_raider(m.species())
                    {
                        // The captain's ominous banner keeps its patterns.
                        let has_patterns = equipment
                            .get(&slot.into())
                            .and_then(|e| e.get("components"))
                            .is_some();
                        if !has_patterns {
                            equipment.insert(
                                slot.into(),
                                crate::save::item_to_nbt(&crate::mobs::raider::ominous_banner()),
                            );
                        }
                    } else if !keep {
                        equipment.insert(
                            slot.into(),
                            Tag::compound([
                                ("id", Tag::String(id.as_ref().into())),
                                ("count", Tag::Int(1)),
                            ]),
                        );
                    }
                }
                None => {
                    equipment.remove(&slot.into());
                }
            }
        }
        // A happy ghast wears its harness in the body slot (and a nautilus
        // its armour, a sulfur cube its swallowed block, a wolf its armor,
        // with the durability it lost).
        if crate::mobs::species::body_slot(m.species())
            && let Some(id) = &m.extra.body
        {
            let mut stack = crate::items::ItemStack::new(id, 1);
            if m.species() == crate::mobs::Species::Wolf {
                stack.damage = m.extra.body_damage.max(0) as u32;
                stack.extra = m.extra.body_extra.clone();
            }
            equipment.insert("body".into(), crate::save::item_to_nbt(&stack));
        }
        // Vanilla saves `equipment` only when something is equipped.
        if equipment.is_empty() {
            map.remove(&"equipment".into());
        } else {
            map.insert("equipment".into(), Tag::Compound(equipment));
        }
    }
    tag
}
/// `AttributeMap.pack` for the attributes with a base or permanent modifier
/// finalizeSpawn set, over the saved list.
fn put_attributes(map: &mut Compound, m: &Mob, a: &crate::mobs::finalize::Attributes) {
    use crate::mobs::finalize::{self, Attr, Op};
    let mut list = match map.get(&"attributes".into()) {
        Some(Tag::List(l)) => l.clone(),
        _ => Vec::new(),
    };
    for attr in Attr::ALL {
        let modifiers: Vec<Tag> = a
            .modifiers
            .iter()
            .filter(|x| x.attr == attr)
            .map(|x| {
                let op = match x.op {
                    Op::AddValue => "add_value",
                    Op::AddMultipliedBase => "add_multiplied_base",
                    Op::AddMultipliedTotal => "add_multiplied_total",
                };
                Tag::compound([
                    ("id", string(&x.id)),
                    ("amount", Tag::Double(x.amount.to_bits())),
                    ("operation", string(op)),
                ])
            })
            .collect();
        if modifiers.is_empty() && !a.bases.iter().any(|(b, _)| *b == attr) {
            continue;
        }
        let id = format!("minecraft:{}", attr.name());
        let mut entry = vec![
            ("id", string(&id)),
            ("base", Tag::Double(finalize::base_value(m, attr).to_bits())),
        ];
        if !modifiers.is_empty() {
            entry.push(("modifiers", Tag::List(modifiers)));
        }
        let entry = Tag::compound(entry);
        match list
            .iter_mut()
            .find(|t| text(t.get("id")).as_deref() == Some(id.as_str()))
        {
            Some(t) => *t = entry,
            None => list.push(entry),
        }
    }
    map.insert("attributes".into(), Tag::List(list));
}
/// `Brain.Packed`: the memories finalizeSpawn set, over the saved ones.
pub fn put_brain(map: &mut Compound, m: &Mob, dimension: &str) {
    if m.extra.memories.is_empty() {
        return;
    }
    let mut memories = match map.get(&"Brain".into()).and_then(|b| b.get("memories")) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    for &(name, value, ttl) in &m.extra.memories {
        let value = match name {
            "hunted_recently" => Tag::Byte(value as i8),
            // `Unit` memories save an empty compound.
            "is_pregnant" => Tag::Compound(Compound::new()),
            "home" => match m.extra.home {
                Some(p) => Tag::compound([
                    ("dimension", string(dimension)),
                    ("pos", Tag::IntArray(p.to_vec())),
                ]),
                None => continue,
            },
            _ => Tag::Int(value as i32),
        };
        let mut memory = vec![("value", value)];
        if ttl != i64::MAX {
            memory.push(("ttl", Tag::Long(ttl)));
        }
        memories.insert(
            format!("minecraft:{name}").as_str().into(),
            Tag::compound(memory),
        );
    }
    map.insert(
        "Brain".into(),
        Tag::compound([("memories", Tag::Compound(memories))]),
    );
}
/// `CustomName`: a text component saved as a string or a `{text: ..}` compound.
fn custom_name(tag: &Tag) -> Option<String> {
    match tag.get("CustomName")? {
        Tag::String(s) => Some(s.to_string_lossy()),
        t @ Tag::Compound(_) => match t.get("text") {
            Some(Tag::String(s)) => Some(s.to_string_lossy()),
            _ => None,
        },
        _ => None,
    }
}
pub use horizon_client_core::component::name_text;
/// Mob.finalizeSpawn's follow range bonus in the saved attributes.
pub(crate) fn spawn_bonus(tag: &Tag) -> Option<f64> {
    let Some(Tag::List(attrs)) = tag.get("attributes") else {
        return None;
    };
    let range = attrs
        .iter()
        .find(|a| text(a.get("id")).as_deref() == Some("minecraft:follow_range"))?;
    let Some(Tag::List(modifiers)) = range.get("modifiers") else {
        return None;
    };
    let bonus = modifiers
        .iter()
        .find(|x| text(x.get("id")).as_deref() == Some("minecraft:random_spawn_bonus"))?;
    float(bonus.get("amount"))
}
/// 1.21.5 `Mob.readAdditionalSaveData` reads neither `home_radius` nor
/// `home_pos`: `Mob.restrictCenter`/`restrictRadius` are runtime-only and are
/// not persisted. Turtle and Creaking keep their own `home_pos` reader in
/// [`mob_from_nbt`]. Kept as a no-op for the `/data` adapter, where loading a
/// merged compound leaves the live restriction untouched.
pub fn read_mob_home(_m: &mut Mob, _tag: &Tag) {}
/// `BlockPos.CODEC` through NbtOps.getIntStream: numeric collection entries
/// use Java Number's int conversion (floating entries truncate, unlike getIntOr above).
fn block_pos_codec(tag: Option<&Tag>) -> Option<[i32; 3]> {
    match tag? {
        Tag::IntArray(v) => v.as_slice().try_into().ok(),
        Tag::ByteArray(v) if v.len() == 3 => Some([
            i32::from(v[0] as i8),
            i32::from(v[1] as i8),
            i32::from(v[2] as i8),
        ]),
        Tag::LongArray(v) if v.len() == 3 => Some([v[0] as i32, v[1] as i32, v[2] as i32]),
        Tag::List(v) if v.len() == 3 => {
            let int = |t: &Tag| match t {
                Tag::Float(v) => Some(f32::from_bits(*v) as i32),
                Tag::Double(v) => Some(f64::from_bits(*v) as i32),
                other => number(Some(other)).map(|v| v as i32),
            };
            Some([int(&v[0])?, int(&v[1])?, int(&v[2])?])
        }
        _ => None,
    }
}
/// The mob a saved compound describes. `registry` is what reads a field holding
/// a block state (an enderman's `carriedBlockState`); without one, such a field
/// is left out, as it was before it was modelled.
pub fn mob_from_nbt(
    tag: &Tag,
    types: &HashMap<String, Arc<MobType>>,
    id: u32,
    registry: Option<&BlockRegistry>,
) -> Option<Mob> {
    let kind = types.get(&self::kind(tag)?)?.clone();
    let position = position(tag)?;
    let [yaw, pitch] = rotation(tag);
    let mut m = Mob::new(id, kind, position, yaw);
    m.velocity = motion(tag);
    m.head_pitch = pitch;
    m.on_ground = flag(tag, "OnGround");
    m.fall_distance = float(tag.get("fall_distance")).unwrap_or(0.0);
    // LivingEntity.readAdditionalSaveData: the saved attribute bases, then
    // the health, the max health when there is none.
    if let Some(Tag::List(attrs)) = tag.get("attributes") {
        for a in attrs {
            let (Some(id), Some(Tag::Double(bits))) = (text(a.get("id")), a.get("base")) else {
                continue;
            };
            let v = f64::from_bits(*bits);
            // A mount's rolled health and speed stay attribute bases, which
            // the server syncs (its hearts over the rider's hotbar).
            let equine = crate::mobs::equine::is_equine(m.species());
            match id.as_str() {
                "minecraft:max_health" if equine => crate::mobs::finalize::set_base(
                    &mut m,
                    crate::mobs::finalize::Attr::MaxHealth,
                    v,
                ),
                "minecraft:movement_speed" if equine => crate::mobs::finalize::set_base(
                    &mut m,
                    crate::mobs::finalize::Attr::MovementSpeed,
                    v,
                ),
                // A saved base other than the type's default is the
                // attribute's base, which `/attribute ... base get` reads.
                "minecraft:max_health"
                    if crate::mobs::finalize::default_value(
                        &m,
                        crate::mobs::finalize::Attr::MaxHealth,
                    ) != Some(v) =>
                {
                    crate::mobs::finalize::set_base(
                        &mut m,
                        crate::mobs::finalize::Attr::MaxHealth,
                        v,
                    )
                }
                "minecraft:max_health" => m.attrs.max_health = v as f32,
                "minecraft:movement_speed"
                    if crate::mobs::finalize::default_value(
                        &m,
                        crate::mobs::finalize::Attr::MovementSpeed,
                    ) != Some(v) =>
                {
                    crate::mobs::finalize::set_base(
                        &mut m,
                        crate::mobs::finalize::Attr::MovementSpeed,
                        v,
                    )
                }
                "minecraft:movement_speed" => m.attrs.speed = v,
                "minecraft:attack_damage"
                    if crate::mobs::finalize::default_value(
                        &m,
                        crate::mobs::finalize::Attr::AttackDamage,
                    ) != Some(v) =>
                {
                    crate::mobs::finalize::set_base(
                        &mut m,
                        crate::mobs::finalize::Attr::AttackDamage,
                        v,
                    )
                }
                "minecraft:attack_damage" => m.attrs.attack_damage = v as f32,
                "minecraft:attack_knockback" => m.attrs.attack_knockback = v,
                "minecraft:flying_speed"
                    if crate::mobs::finalize::default_value(
                        &m,
                        crate::mobs::finalize::Attr::FlyingSpeed,
                    ) != Some(v) =>
                {
                    crate::mobs::finalize::set_base(
                        &mut m,
                        crate::mobs::finalize::Attr::FlyingSpeed,
                        v,
                    )
                }
                _ => {}
            }
        }
    }
    if let Some(bonus) = spawn_bonus(tag) {
        use crate::mobs::finalize::{Attr, Op, add_modifier};
        let id = "minecraft:random_spawn_bonus";
        add_modifier(&mut m, Attr::FollowRange, id, bonus, Op::AddMultipliedBase);
    }
    m.health = float(tag.get("Health")).map_or(m.attrs.max_health, |h| h as f32);
    m.absorption = float(tag.get("AbsorptionAmount"))
        .map_or(0.0, |h| h as f32)
        .max(0.0);
    // LivingEntity.setHealth clamps to the max health: a horse or llama is made
    // with the type's and saved before it drops to the one it rolled. (Only
    // the base is read here, so the clamp would cut a leader zombie's bonus.)
    if crate::mobs::equine::is_equine(m.species()) {
        m.health = m.health.min(m.attrs.max_health);
    }
    m.hurt_time = number(tag.get("HurtTime")).unwrap_or(0) as i32;
    // What it holds (equipment.mainhand / offhand), when saved.
    if let Some(eq) = tag.get("equipment") {
        m.extra
            .set_main_hand_stack(eq.get("mainhand").and_then(crate::save::item_from_nbt));
        m.extra.off_hand = eq
            .get("offhand")
            .and_then(|i| text(i.get("id")))
            .map(Into::into);
        if !crate::mobs::equine::is_equine(m.species()) {
            let slot = |key| eq.get(key).and_then(|i| text(i.get("id"))).map(Into::into);
            m.extra.head = slot("head");
            // A happy ghast wears its harness in the body slot (and a
            // nautilus its armour, a sulfur cube its swallowed block).
            if crate::mobs::species::body_slot(m.species()) {
                m.extra.body = slot("body");
            }
            m.extra.chest = slot("chest");
            m.extra.legs = slot("legs");
            m.extra.feet = slot("feet");
        }
        // Their enchantments and trims.
        for (index, key) in crate::mobs::gear::KEYS.iter().enumerate() {
            if let Some(stack) = eq.get(key).and_then(crate::save::item_from_nbt) {
                crate::mobs::gear::set(&mut m, index, stack.enchantments().to_vec());
                let trim = stack.data().and_then(|d| d.trim.clone());
                crate::mobs::gear::set_trim(&mut m, index, trim);
                // The damage, name and components stay with the slot.
                if index != crate::mobs::gear::MAIN {
                    crate::mobs::gear::set_stack(&mut m, index, stack);
                }
            }
        }
    } else {
        // Registration hands out default weapons (finalizeSpawn does in
        // vanilla); a loaded mob holds only what its file lists.
        m.extra.set_main_hand(None);
    }
    m.death_time = number(tag.get("DeathTime")).unwrap_or(0) as i32;
    // Mob.readAdditionalSaveData overrides what the constructor set (copper
    // golems and elder guardians start persistent).
    m.persistent = flag(tag, "PersistenceRequired");
    m.extra.death_loot_table = text(tag.get("DeathLootTable"))
        .and_then(|t| horizon_client_core::identifier::normalize_id(&t));
    m.extra.death_loot_seed = number(tag.get("DeathLootTableSeed")).unwrap_or(0);
    // `NeutralMob.readPersistentAngerSaveData`: the anger end time and the
    // target come back with the mob.
    if persistent_anger(m.species()) {
        m.extra.anger_end = number(tag.get("anger_end_time")).unwrap_or(-1);
        // Anger at an entity other than the player is anger at a mob or guest
        // that may not be resolved yet (`EntityReference`): kept as its UUID
        // beside the `Who::Mob(0)` sentinel.
        let angry_at_uuid = tag.get("angry_at").and_then(|t| uuid_from_tag(Some(t)));
        m.ai.angry_at_ref = match angry_at_uuid {
            Some(uuid) if uuid != player_uuid() => Some(uuid),
            _ => None,
        };
        m.extra.angry_at = match angry_at_uuid {
            Some(uuid) if uuid == player_uuid() => Some(crate::mobs::Who::Player),
            Some(_) => Some(crate::mobs::Who::Mob(0)),
            None => None,
        };
    }
    // `Mannequin.readAdditionalSaveData`: the profile comes back with the skin, then
    // validated pose, `immovable`, `hide_description` and `description` (`updateDescription`).
    if m.species() == crate::mobs::Species::Mannequin {
        m.profile = tag.get("profile").and_then(profile_from_nbt);
        // Mannequin.POSE_CODEC accepts only these Avatar poses; an invalid
        // or absent value defaults to standing before the live dimensions read it.
        m.extra.avatar_pose = match text(tag.get("pose")).as_deref() {
            Some("crouching") => crate::pose::Pose::Crouching,
            Some("swimming") => crate::pose::Pose::Swimming,
            Some("fall_flying") => crate::pose::Pose::FallFlying,
            Some("sleeping") => crate::pose::Pose::Sleeping,
            _ => crate::pose::Pose::Standing,
        };
        m.extra.immovable = flag(tag, "immovable");
        m.extra.description = if flag(tag, "hide_description") {
            crate::mobs::MannequinDescription::Hidden
        } else {
            crate::mobs::MannequinDescription::from_component(Some(
                &tag.get("description")
                    .cloned()
                    .or_else(|| crate::mobs::MannequinDescription::Default.component())
                    .unwrap_or(Tag::End),
            ))
        };
    }
    m.extra.pick_up_loot = flag(tag, "CanPickUpLoot");
    read_last_hurt_by(&mut m, tag);
    m.custom_name = custom_name(tag);
    m.custom_name_text = tag.get("CustomName").map(name_text);
    m.extra.left_handed = flag(tag, "LeftHanded");
    if let Some(Tag::Compound(c)) = tag.get("drop_chances") {
        let mut chances = [crate::mobs::drops::DEFAULT_DROP_CHANCE; 8];
        for (chance, slot) in chances.iter_mut().zip(crate::mobs::drops::SLOTS) {
            if let Some(Tag::Float(v)) = c.get(&slot.into()) {
                *chance = f32::from_bits(*v);
            }
        }
        m.extra.drop_chances = Some(Box::new(chances));
    }
    if saves_age(m.species()) {
        m.extra.age = number(tag.get("Age")).unwrap_or(0) as i32;
        m.extra.forced_age = number(tag.get("ForcedAge")).unwrap_or(0) as i32;
    }
    if is_animal(&m.kind.id) {
        m.extra.in_love = number(tag.get("InLove")).unwrap_or(0) as i32;
        // Animal.readAdditionalSaveData: the player who fed it into love.
        m.extra.love_cause = crate::save::uuid_from_tag(tag.get("LoveCause"));
    }
    m.name_visible = flag(tag, "CustomNameVisible");
    m.no_ai = flag(tag, "NoAI");
    m.no_gravity = flag(tag, "NoGravity");
    m.glowing = flag(tag, "Glowing");
    m.extra.fall_flying = flag(tag, "FallFlying");
    m.ticks_frozen = number(tag.get("TicksFrozen")).unwrap_or(0) as i32;
    // LivingEntity.readAdditionalSaveData: the saved `active_effects`, the last
    // entry of an effect winning.
    if let Some(Tag::List(effects)) = tag.get("active_effects") {
        for e in effects {
            let Some(def) = text(e.get("id")).and_then(|id| crate::brewing::effect(&id)) else {
                continue;
            };
            let effect = crate::brewing::namespaced(def.id);
            // MobEffectInstance.CODEC: optional duration and amplifier default
            // to 0; the amplifier is a Byte, clamped to 0..=255 (so -1 is 255).
            let duration = number(e.get("duration")).unwrap_or(0) as i32;
            let amplifier = (number(e.get("amplifier")).unwrap_or(0) as i8 as u8) as i32;
            m.extra.effects.retain(|x| x.0 != effect);
            m.extra.effects.push((effect, duration, amplifier));
            // Details.CODEC: `show_particles` defaults to true and an absent
            // `show_icon` defaults to `show_particles`. The single hidden flag
            // models either being off; an explicit show_icon:0b with
            // show_particles:1b cannot keep particles visible without the icon.
            let show_particles = number(e.get("show_particles")).is_none_or(|v| v != 0);
            let show_icon = number(e.get("show_icon")).map_or(show_particles, |v| v != 0);
            m.extra.hidden_effects.retain(|h| *h != effect);
            if !show_particles || !show_icon {
                m.extra.hidden_effects.push(effect);
            }
            // Details.CODEC: `ambient` defaults to false.
            m.extra.ambient_effects.retain(|h| *h != effect);
            if number(e.get("ambient")).is_some_and(|a| a != 0) {
                m.extra.ambient_effects.push(effect);
            }
        }
    }
    m.silent = flag(tag, "Silent");
    m.invulnerable_flag = flag(tag, "Invulnerable");
    if m.species() == crate::mobs::Species::Bat {
        // Bat.readAdditionalSaveData: BatFlags bit 0, resting.
        m.extra.flag = number(tag.get("BatFlags")).unwrap_or(0) & 1 != 0;
    }
    if m.species() == crate::mobs::Species::Creeper {
        m.extra.charged = flag(tag, "powered");
        // Creeper.readAdditionalSaveData: `ignited` lights the fuse.
        m.extra.flag = flag(tag, "ignited");
        m.max_swell = number(tag.get("Fuse")).unwrap_or(30) as i16 as i32;
    }
    if matches!(
        m.species(),
        crate::mobs::Species::Piglin
            | crate::mobs::Species::PiglinBrute
            | crate::mobs::Species::Hoglin
    ) {
        m.extra.flag2 = flag(tag, "IsImmuneToZombification");
        m.extra.counter2 = number(tag.get("TimeInOverworld")).unwrap_or(0) as i32;
        if m.species() == crate::mobs::Species::Hoglin {
            m.extra.cannot_be_hunted = flag(tag, "CannotBeHunted");
        }
        if m.species() == crate::mobs::Species::Piglin
            && let Some(Tag::List(items)) = tag.get("Inventory")
        {
            // InventoryCarrier.readInventoryFromTag (eight slots).
            m.extra.inventory = items
                .iter()
                .filter_map(crate::save::item_from_nbt)
                .take(8)
                .collect();
        }
    }
    if matches!(
        m.species(),
        crate::mobs::Species::Pig | crate::mobs::Species::Strider
    ) {
        let saddle = tag
            .get("equipment")
            .and_then(|e| e.get("saddle"))
            .and_then(crate::save::item_from_nbt);
        if saddle.is_some() || flag(tag, "Saddle") {
            m.set_saddle(Some(saddle.unwrap_or_else(|| {
                crate::items::ItemStack::new("minecraft:saddle", 1)
            })));
        }
    }
    if crate::mobs::equine::is_equine(m.species()) {
        m.extra.tame = flag(tag, "Tame");
        m.extra.variant3 = number(tag.get("Temper")).unwrap_or(0).clamp(0, 100) as u8;
        m.extra.bred = flag(tag, "Bred");
        m.extra.owner = crate::save::uuid_from_tag(tag.get("Owner"));
        let v = number(tag.get("Variant")).unwrap_or(0) as i32;
        m.extra.variant = (v & 0xFF).clamp(0, 6) as u8;
        m.extra.variant2 = ((v >> 8) & 0xFF).clamp(0, 4) as u8;
        if crate::mobs::llama::is_llama(m.species()) {
            crate::mobs::llama::from_nbt(&mut m, tag);
        }
        m.extra.chested = flag(tag, "ChestedHorse");
        if m.extra.chested {
            m.extra.items = crate::save::decode_items(tag.get("Items"), 15);
        }
        let eq = tag.get("equipment");
        m.set_saddle(
            eq.and_then(|e| e.get("saddle"))
                .and_then(crate::save::item_from_nbt),
        );
        m.extra.body = eq
            .and_then(|e| e.get("body"))
            .and_then(|b| text(b.get("id")))
            .map(Into::into);
        m.extra.head = eq
            .and_then(|e| e.get("head"))
            .and_then(|b| text(b.get("id")))
            .map(Into::into);
        if let Some(Tag::List(attrs)) = tag.get("attributes") {
            for a in attrs {
                let (Some(id), Some(Tag::Double(bits))) = (text(a.get("id")), a.get("base")) else {
                    continue;
                };
                if id == "minecraft:jump_strength" {
                    m.extra.vector[0] = f64::from_bits(*bits);
                }
            }
        }
        if m.extra.vector[0] <= 0.0 {
            m.extra.vector[0] = 0.7;
        }
    }
    if crate::mobs::finalize::saves_variant_name(m.species())
        && let Some(v) = text(tag.get("variant"))
    {
        m.extra.variant = crate::mobs::finalize::variant_index(m.species(), &v);
    }
    if m.species() == crate::mobs::Species::Chicken
        && let Some(t) = number(tag.get("EggLayTime"))
    {
        m.extra.egg_time = t as i32;
    }
    // `Wolf.readAdditionalSaveData`: the wolf's `sound_variant`, defaulting to
    // `classic` when the key is absent, unknown or not a string. No other mob
    // saves one in 1.21.5, so a stray raw key on another species is ignored.
    if m.species() == crate::mobs::Species::Wolf
        && let Some(v) = text(tag.get("sound_variant"))
    {
        let v = v.trim_start_matches("minecraft:");
        let sounds = crate::mobs::finalize::sound_variants(m.species());
        m.extra.sound_variant = sounds.iter().position(|n| *n == v).map(|i| i as u8);
    }
    match m.species() {
        crate::mobs::Species::Fox => {
            m.extra.variant = u8::from(text(tag.get("Type")).as_deref() == Some("snow"));
            // Fox.readAdditionalSaveData: clearTrusted, then addTrustedEntity for
            // each of "Trusted".
            crate::mobs::fox::clear_trusted(&mut m);
            if let Some(Tag::List(trusted)) = tag.get("Trusted") {
                for uuid in trusted
                    .iter()
                    .filter_map(|t| crate::save::uuid_from_tag(Some(t)))
                {
                    crate::mobs::fox::add_trusted_entity(&mut m, uuid);
                }
            }
            // Fox.readAdditionalSaveData: the sleeping, sitting and crouching flags.
            for (key, bit) in [
                ("Sleeping", crate::mobs::fox::SLEEPING),
                ("Sitting", crate::mobs::fox::SITTING),
                ("Crouching", crate::mobs::fox::CROUCHING),
            ] {
                if flag(tag, key) {
                    m.extra.ints[0] |= bit;
                }
            }
        }
        // MushroomCow.readAdditionalSaveData: a missing or unknown name is
        // Variant.DEFAULT, red; stew_effects decodes like the component's list.
        crate::mobs::Species::Mooshroom => {
            m.extra.variant = u8::from(text(tag.get("Type")).as_deref() == Some("brown"));
            if let Some(Tag::List(list)) = tag.get("stew_effects") {
                m.extra.stew_effects = list
                    .iter()
                    .map(|entry| {
                        Some((
                            Arc::from(text(entry.get("id"))?.as_str()),
                            number(entry.get("duration")).unwrap_or(160) as i32,
                        ))
                    })
                    .collect();
            }
        }
        crate::mobs::Species::Rabbit => {
            // Rabbit.Variant.byId: an unknown id is brown.
            m.extra.variant = match number(tag.get("RabbitType")).unwrap_or(0) {
                v @ (0..=5 | 99) => v as u8,
                _ => 0,
            };
        }
        crate::mobs::Species::Goat => {
            m.extra.screaming = flag(tag, "IsScreamingGoat");
            let horn = |key| number(tag.get(key)).is_some_and(|v| v == 0);
            m.extra.lost_horns = [horn("HasLeftHorn"), horn("HasRightHorn")];
        }
        _ => {}
    }
    // `Rabbit.readAdditionalSaveData`.
    if m.species() == crate::mobs::Species::Rabbit {
        m.extra.more_carrot_ticks = number(tag.get("MoreCarrotTicks")).unwrap_or(0) as i32;
    }
    // `Ocelot.readAdditionalSaveData`.
    if m.species() == crate::mobs::Species::Ocelot {
        m.extra.trusting = flag(tag, "Trusting");
    }
    if m.species() == crate::mobs::Species::Cat {
        m.extra.owner = crate::save::uuid_from_tag(tag.get("Owner"));
        m.extra.tame = m.extra.owner.is_some();
        m.extra.sitting = flag(tag, "Sitting");
        m.extra.color =
            number(tag.get("CollarColor")).map_or(crate::mobs::tame::RED, |c| (c as u8) & 15);
    }
    if m.species() == crate::mobs::Species::Panda {
        let gene = |key| text(tag.get(key)).map_or(0, |n| crate::mobs::panda::gene_from_name(&n));
        m.extra.variant = gene("MainGene");
        m.extra.variant2 = gene("HiddenGene");
    }
    if m.species() == crate::mobs::Species::Parrot {
        m.extra.owner = crate::save::uuid_from_tag(tag.get("Owner"));
        m.extra.tame = m.extra.owner.is_some();
        m.extra.sitting = flag(tag, "Sitting");
    }
    if m.species() == crate::mobs::Species::Wolf {
        let health = m.health;
        m.extra.owner = crate::save::uuid_from_tag(tag.get("Owner"));
        let tame = m.extra.owner.is_some();
        crate::mobs::tame::set_tame(&mut m, tame);
        m.health = health;
        m.extra.sitting = flag(tag, "Sitting");
        let armor = tag
            .get("equipment")
            .and_then(|e| e.get("body"))
            .and_then(crate::save::item_from_nbt);
        m.extra.body_damage = armor.as_ref().map_or(0, |s| s.damage as i32);
        m.extra.body_extra = armor.and_then(|s| s.extra);
        m.extra.color =
            number(tag.get("CollarColor")).map_or(crate::mobs::tame::RED, |c| (c as u8) & 15);
    }
    if matches!(
        m.species(),
        crate::mobs::Species::Villager | crate::mobs::Species::WanderingTrader
    ) {
        read_villager(&mut m, tag);
    }
    if m.species() == crate::mobs::Species::WanderingTrader {
        // LivingEntity.readAdditionalSaveData: a saved `sleeping_pos` puts a
        // wandering trader back to sleep in its bed too.
        let sleeping_pos = match tag.get("sleeping_pos") {
            Some(Tag::IntArray(a)) if a.len() == 3 => Some([a[0], a[1], a[2]]),
            _ => None,
        };
        let asleep = sleeping_pos.is_some();
        crate::mobs::villager::ext_mut(&mut m).sleeping_pos = sleeping_pos;
        if asleep {
            m.extra.ints[1] = crate::mobs::villager::bed_facing_code(None);
        }
    }
    if m.species() == crate::mobs::Species::ZombieVillager {
        read_villager(&mut m, tag);
        let xp = number(tag.get("Xp")).unwrap_or(0) as i32;
        if xp != 0 {
            m.extra.trade.get_or_insert_with(Default::default).xp = xp;
        }
        crate::mobs::zombie_villager::read_nbt(&mut m, tag);
    }
    if m.species() == crate::mobs::Species::Dolphin {
        // Dolphin.readAdditionalSaveData: a save that names neither field is an
        // unfed dolphin at full moistness.
        m.extra.flag = flag(tag, "GotFish");
        m.extra.counter = number(tag.get("Moistness")).unwrap_or(2400) as i32;
    }
    if m.species() == crate::mobs::Species::Axolotl {
        restore_axolotl_memories(&mut m, tag);
    }
    read_variant(&mut m, tag);
    m.fire_ticks = number(tag.get("Fire")).unwrap_or(0) as i32;
    // Entity.load: `input.getIntOr("Air", getMaxAirSupply())`, 4800 for a dolphin.
    m.air = number(tag.get("Air")).map_or(m.max_air_supply(), |air| air as i32);
    if m.species() == crate::mobs::Species::Allay {
        if let Some(Tag::List(inv)) = tag.get("Inventory") {
            for stack in inv.iter().filter_map(item_from_nbt) {
                let max = m.kind.inventory_stack_limit(&stack);
                if let Some(st) = m.extra.allay.as_mut() {
                    st.add(stack, max);
                }
            }
        }
        m.extra.egg_time = number(tag.get("DuplicationCooldown")).unwrap_or(0) as i32;
        if let (Some(st), Some(listener)) = (m.extra.allay.as_mut(), tag.get("listener")) {
            st.vibration = crate::sculk::Data::from_nbt(listener);
        }
        let liked = tag
            .get("Brain")
            .and_then(|b| b.get("memories"))
            .and_then(|b| b.get("minecraft:liked_player"));
        m.extra.tame = liked.is_some();
        m.extra.owner = liked
            .and_then(|l| l.get("value"))
            .and_then(|v| crate::save::uuid_from_tag(Some(v)));
        let memory = |key: &str| {
            tag.get("Brain")
                .and_then(|b| b.get("memories"))
                .and_then(|b| b.get(key))
                .and_then(|l| l.get("value"))
        };
        m.extra.ints[2] =
            number(memory("minecraft:liked_noteblock_cooldown_ticks")).unwrap_or(0) as i32;
        if let Some(st) = m.extra.allay.as_mut()
            && let Some(noteblock) = memory("minecraft:liked_noteblock")
            && let Some(Tag::IntArray(p)) = noteblock.get("pos")
            && p.len() == 3
        {
            st.noteblock = Some(crate::mobs::allay::GlobalPos {
                dimension: crate::mobs::allay::dimension_id(
                    &text(noteblock.get("dimension")).unwrap_or_default(),
                ),
                pos: [p[0], p[1], p[2]],
            });
        }
    }
    if m.species() == crate::mobs::Species::Frog
        && tag
            .get("Brain")
            .and_then(|b| b.get("memories"))
            .and_then(|b| b.get("minecraft:is_pregnant"))
            .is_some()
    {
        crate::mobs::frog::set_pregnant(&mut m, true);
    }
    if crate::mobs::camel::is_camel(m.species()) {
        // The tick is a game time: `camel::finish_load` puts it on the mob's
        // clock once the world's time is known.
        let tick = match tag.get("LastPoseTick") {
            Some(Tag::Long(v)) => *v,
            _ => 0,
        };
        crate::mobs::camel::stand_up_instantly(&mut m);
        m.extra.pose_change_tick = tick;
        m.extra.camel_sitting = tick < 0;
        // Camels are always tame (`Camel.register` in Horizon).
        m.extra.tame = true;
    }
    if crate::mobs::nautilus::is_nautilus(m.species()) {
        crate::mobs::nautilus::from_nbt(&mut m, tag);
    }
    if m.species() == crate::mobs::Species::SulfurCube {
        crate::mobs::sulfur_cube::from_nbt(&mut m, tag);
    }
    if m.species() == crate::mobs::Species::Bee {
        crate::mobs::bee::from_nbt(&mut m, tag);
    }
    if m.species() == crate::mobs::Species::Creaking
        && let Some(Tag::IntArray(home)) = tag.get("home_pos")
        && home.len() == 3
    {
        crate::mobs::creaking::set_transient(&mut m, [home[0], home[1], home[2]]);
    }
    if m.species() == crate::mobs::Species::Turtle {
        // Turtle.readAdditionalSaveData: `home_pos` (else where it stands) and `has_egg`.
        m.extra.flag = flag(tag, "has_egg");
        m.extra.home = Some(match tag.get("home_pos") {
            Some(Tag::IntArray(home)) if home.len() == 3 => [home[0], home[1], home[2]],
            _ => [
                m.position.x.floor() as i32,
                m.position.y.floor() as i32,
                m.position.z.floor() as i32,
            ],
        });
    }
    if m.species() == crate::mobs::Species::Wither {
        m.extra.counter = number(tag.get("Invul")).unwrap_or(0) as i32;
    }
    if m.species() == crate::mobs::Species::Sniffer {
        crate::mobs::sniffer::from_nbt(&mut m, tag);
    }
    if m.species() == crate::mobs::Species::CopperGolem {
        // CopperGolem.readAdditionalSaveData: -1 (unset) when missing.
        m.extra.vector[0] = match tag.get("next_weather_age") {
            Some(Tag::Long(v)) => *v as f64,
            _ => -1.0,
        };
        let weather = match tag.get("weather_state") {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => String::new(),
        };
        m.extra.variant = crate::mobs::copper_golem::WEATHER
            .iter()
            .position(|w| *w == weather)
            .unwrap_or(0) as u8;
    }
    m.extra.leash_pending = crate::mobs::leash::pending_from_nbt(tag.get("leash"));
    if m.species() == crate::mobs::Species::Vindicator {
        // Vindicator.readAdditionalSaveData.
        m.extra.johnny = flag(tag, "Johnny");
    }
    if m.species() == crate::mobs::Species::Warden {
        // The brain starts afresh: a minute before it digs back down.
        crate::mobs::warden::finalize(&mut m, false, &mut Vec::new());
        if let Some(st) = m.extra.warden.as_mut() {
            if let Some(listener) = tag.get("listener") {
                st.vibration = crate::sculk::Data::from_nbt(listener);
            }
            // `Warden.readAdditionalSaveData`: anger and listener, then
            // `syncClientAngerLevel`.
            st.anger = warden_anger_from_nbt(tag.get("anger"));
            st.client_anger = st.anger.active_anger(None);
        }
    }
    // Armadillo.readAdditionalSaveData: keeps the constructor's time when absent.
    if m.species() == crate::mobs::Species::Armadillo
        && let Some(t) = number(tag.get("scute_time"))
    {
        m.extra.egg_time = t as i32;
    }
    if m.species() == crate::mobs::Species::Ravager {
        m.extra.counter = number(tag.get("AttackTick")).unwrap_or(0) as i32;
        m.extra.counter2 = number(tag.get("StunTick")).unwrap_or(0) as i32;
        m.extra.anim_ticks = number(tag.get("RoarTick")).unwrap_or(0) as i32;
    }
    if m.species() == crate::mobs::Species::Endermite {
        m.extra.counter = number(tag.get("Lifetime")).unwrap_or(0) as i32;
    }
    if m.species() == crate::mobs::Species::Vex {
        if let Some(Tag::IntArray(v)) = tag.get("bound_pos")
            && v.len() == 3
        {
            m.extra.home = Some([v[0], v[1], v[2]]);
        }
        m.extra.egg_time = number(tag.get("life_ticks")).map_or(-1, |v| v as i32);
    }
    // Sheep.readAdditionalSaveData: white and unsheared when absent.
    if m.species() == crate::mobs::Species::Sheep {
        m.extra.color = number(tag.get("Color")).map_or(0, |c| (c as u8) & 15);
        m.extra.sheared = flag(tag, "Sheared");
    }
    // GlowSquid.readAdditionalSaveData: not dimmed when absent.
    if m.species() == crate::mobs::Species::GlowSquid {
        crate::mobs::aquatic::set_dark_ticks(
            &mut m,
            number(tag.get("DarkTicksRemaining")).unwrap_or(0) as i32,
        );
    }
    // IronGolem.readAdditionalSaveData: not player created when absent.
    if m.species() == crate::mobs::Species::IronGolem {
        m.extra.player_created = flag(tag, "PlayerCreated");
    }
    // Pufferfish.readAdditionalSaveData: `getIntOr("PuffState", 0)`, at most 2.
    if m.species() == crate::mobs::Species::Pufferfish {
        m.extra.size = number(tag.get("PuffState")).unwrap_or(0).min(2) as i32;
    }
    // Enderman.readAdditionalSaveData: the block it carried; an air state
    // reads as no block at all.
    if m.species() == crate::mobs::Species::Enderman
        && let Some(registry) = registry
    {
        m.extra.carried = tag
            .get("carriedBlockState")
            .and_then(|t| state_from_nbt(registry, t))
            .filter(|&state| !is_air(registry, state));
    }
    if m.species() == crate::mobs::Species::Shulker {
        m.extra.variant3 = number(tag.get("AttachFace")).unwrap_or(0).clamp(0, 5) as u8;
        m.extra.counter = number(tag.get("Peek")).unwrap_or(0).clamp(0, 100) as i32;
        m.extra.color = number(tag.get("Color")).map_or(16, |c| c.clamp(0, 16) as u8);
        m.anim.v[0] = m.extra.counter as f32 * 0.01;
        m.anim.vo[0] = m.anim.v[0];
        // Shulker.setPos: square on its block.
        m.position = horizon_core::geometry::Vec3::new(
            m.position.x.floor() + 0.5,
            (m.position.y + 0.5).floor(),
            m.position.z.floor() + 0.5,
        );
        m.previous = m.position;
    }
    if matches!(
        m.species(),
        crate::mobs::Species::Slime | crate::mobs::Species::MagmaCube
    ) {
        // AbstractCubeMob.readAdditionalSaveData: the size's attributes, then
        // the saved health, the max health when there is none.
        crate::mobs::cube::set_size(&mut m, number(tag.get("Size")).unwrap_or(0) as i32 + 1);
        if let Some(h) = float(tag.get("Health")) {
            m.health = h as f32;
        }
        m.extra.flag2 = flag(tag, "wasOnGround");
    }
    if m.species() == crate::mobs::Species::Phantom {
        // Phantom.readAdditionalSaveData: setPhantomSize(size).
        crate::mobs::phantom::set_size(&mut m, number(tag.get("size")).unwrap_or(0) as i32);
    }
    // Zombie, Piglin and Zoglin.readAdditionalSaveData: IsBaby (the baby
    // zombies of trial spawners).
    if !crate::mobs::finalize::ageable(m.species()) && flag(tag, "IsBaby") {
        crate::mobs::finalize::set_baby(&mut m, true);
    }
    // Zombie.readAdditionalSaveData: setCanBreakDoors.
    if crate::mobs::doors::is_zombie(m.species()) {
        crate::mobs::doors::set_can_break_doors(&mut m, flag(tag, "CanBreakDoors"));
    }
    // Zombie and Skeleton.readAdditionalSaveData: `ConversionTracker` reads its
    // affliction time (0 when absent) and starts a conversion from a saved time
    // other than -1, -1 stopping one (`setConverting(false)`). 1.21.5 Skeleton
    // has only StrayConversionTime: FreezingTime is ignored.
    let tracker = match m.species() {
        crate::mobs::Species::Zombie | crate::mobs::Species::Husk => {
            Some((Some("InWaterTime"), "DrownedConversionTime"))
        }
        crate::mobs::Species::Skeleton => Some((None, "StrayConversionTime")),
        _ => None,
    };
    if let Some((affliction, conversion)) = tracker {
        if let Some(affliction) = affliction {
            m.extra.counter = number(tag.get(affliction)).unwrap_or(0) as i32;
        }
        let time = number(tag.get(conversion)).unwrap_or(-1) as i32;
        // Any other time starts a conversion (`startConversion`), a negative
        // one spent on the next tick.
        m.extra.counter2 = if time == -1 { 0 } else { time.max(0) + 1 };
    }
    crate::mobs::raider::read_nbt(&mut m, tag);
    crate::mobs::riders::read_nbt(&mut m, tag);
    // LivingEntity.readAdditionalSaveData: setHealth clamps a negative health
    // to 0; a dead mob keeps its body and tickDeath removes it (#13199).
    if m.health < 0.0 {
        m.health = 0.0;
    }
    // DeathTime only counts while dead.
    if m.health > 0.0 {
        m.death_time = 0;
    }
    Some(m)
}

/// `ItemEntity`: Health, Age, PickupDelay, Item, Thrower.
pub fn item_entity_to_nbt(e: &ItemEntity, uuid: [i32; 4], raw: Option<&Tag>) -> Tag {
    let base = Base {
        id: "minecraft:item",
        uuid,
        position: e.position,
        motion: e.velocity,
        rotation: e.rotation,
        on_ground: e.on_ground,
        fall_distance: 0.0,
    };
    let mut tag = base.tag(raw);
    for (key, value) in [
        ("Item", item_to_nbt(&e.stack)),
        ("Health", Tag::Short(e.health as i16)),
        ("Fire", Tag::Short(e.fire_ticks as i16)),
        (
            "Age",
            Tag::Short(e.age.clamp(i16::MIN as i32, i16::MAX as i32) as i16),
        ),
        (
            "PickupDelay",
            Tag::Short(
                e.pickup_delay
                    .clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16,
            ),
        ),
    ] {
        put(&mut tag, key, value);
    }
    if let Some(thrower) = e.thrower {
        put(&mut tag, "Thrower", Tag::IntArray(thrower.to_vec()));
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"Thrower".into());
    }
    if let Some(target) = e.target {
        put(&mut tag, "Owner", Tag::IntArray(target.to_vec()));
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"Owner".into());
    }
    put_flag(&mut tag, "NoGravity", e.no_gravity);
    tag
}
/// `PrimedTnt.readAdditionalSaveData`: `explosion_power`, 4 by default and
/// clamped to 0..128. The NBT codec accepts any numeric tag.
pub fn tnt_power(tag: &Tag) -> f32 {
    float(tag.get("explosion_power"))
        .map_or(4.0, |v| (v as f32).clamp(0.0, 128.0))
}

/// `PrimedTnt.addAdditionalSaveData`: its `fuse` and, when it is not the
/// default, its `explosion_power`, and the encoded live block state.
#[allow(clippy::too_many_arguments)]
pub fn tnt_to_nbt(
    position: Vec3,
    motion: Vec3,
    on_ground: bool,
    fuse: i32,
    power: f32,
    block_state: Tag,
    rotation: [f32; 2],
    uuid: [i32; 4],
    raw: Option<&Tag>,
) -> Tag {
    let mut tag = Base {
        id: "minecraft:tnt",
        uuid,
        position,
        motion,
        rotation,
        on_ground,
        fall_distance: 0.0,
    }
    .tag(raw);
    put(&mut tag, "fuse", Tag::Short(fuse as i16));
    let power = power.clamp(0.0, 128.0);
    if power != 4.0 {
        put(&mut tag, "explosion_power", Tag::Float(power.to_bits()));
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"explosion_power".into());
    }
    put(&mut tag, "block_state", block_state);
    tag
}
/// `EvokerFangs.addAdditionalSaveData`: always save the live warmup counter.
/// Known Owner UUIDs use `EntityReference.store` encoding; unresolved
/// loaded Owner data remains in the raw compound.
pub fn evoker_fangs_to_nbt(
    position: Vec3,
    yaw: f32,
    warmup: i32,
    owner: Option<[i32; 4]>,
    uuid: [i32; 4],
    raw: Option<&Tag>,
) -> Tag {
    let mut tag = Base {
        id: "minecraft:evoker_fangs",
        uuid,
        position,
        motion: raw.map(motion).unwrap_or(Vec3::ZERO),
        rotation: [yaw, raw.map(rotation).unwrap_or([0.0; 2])[1]],
        on_ground: raw.is_some_and(|t| flag(t, "OnGround")),
        fall_distance: 0.0,
    }
    .tag(raw);
    put(&mut tag, "Warmup", Tag::Int(warmup));
    if let Some(owner) = owner {
        put(&mut tag, "Owner", Tag::IntArray(owner.to_vec()));
    }
    tag
}

pub fn item_entity_from_nbt(tag: &Tag, id: u32, bob_offset: f32) -> Option<ItemEntity> {
    let stack = item_from_nbt(tag.get("Item")?)?;
    let position = position(tag)?;
    Some(ItemEntity {
        rotation: rotation(tag),
        join: Default::default(),
        no_gravity: flag(tag, "NoGravity"),
        health: number(tag.get("Health")).unwrap_or(5) as i32,
        fire_ticks: number(tag.get("Fire")).unwrap_or(0) as i32,
        id,
        stack,
        thrower: uuid_from_tag(tag.get("Thrower")),
        target: uuid_from_tag(tag.get("Owner")),
        position,
        previous: position,
        velocity: motion(tag),
        on_ground: flag(tag, "OnGround"),
        vertical_collision: false,
        horizontal_collision: false,
        age: number(tag.get("Age")).unwrap_or(0) as i32,
        pickup_delay: number(tag.get("PickupDelay")).unwrap_or(0),
        bob_offset,
        ticks: 0,
        needs_sync: false,
        stuck: Vec3::ZERO,
        was_touching_water: false,
    })
}

/// `OminousItemSpawner.addAdditionalSaveData`: its item (left out when
/// empty) and `spawn_item_after_ticks`. Its tick count is the entity's
/// `tickCount`, which isn't saved: a reloaded spawner counts from 0 again.
pub fn ominous_item_spawner_to_nbt(
    item: &crate::items::ItemStack,
    position: Vec3,
    spawn_item_after: i64,
    uuid: [i32; 4],
    raw: Option<&Tag>,
) -> Tag {
    let base = Base {
        id: "minecraft:ominous_item_spawner",
        uuid,
        position,
        motion: Vec3::ZERO,
        rotation: [0.0, 0.0],
        on_ground: false,
        fall_distance: 0.0,
    };
    let mut tag = base.tag(raw);
    // `ItemStack.CODEC` can't encode `ItemStack.EMPTY`, so an empty item
    // writes no key.
    if let Tag::Compound(map) = &mut tag {
        map.remove(&"item".into());
    }
    if &*item.item != "minecraft:air" {
        put(&mut tag, "item", item_to_nbt(item));
    }
    put(
        &mut tag,
        "spawn_item_after_ticks",
        Tag::Long(spawn_item_after),
    );
    tag
}
/// `OminousItemSpawner.readAdditionalSaveData`: the item, where it floats
/// and `spawn_item_after_ticks` (0 when absent). None without an item:
/// such a spawner would spawn nothing.
pub fn ominous_item_spawner_from_nbt(tag: &Tag) -> Option<(crate::items::ItemStack, Vec3, i64)> {
    // `readAdditionalSaveData`: `ItemStack.EMPTY` when it has none.
    let item = tag
        .get("item")
        .and_then(item_from_nbt)
        .unwrap_or_else(|| crate::items::ItemStack::new("minecraft:air", 1));
    let after = number(tag.get("spawn_item_after_ticks")).unwrap_or(0);
    Some((item, position(tag)?, after))
}

/// `ExperienceOrb`: Health, Age, Value, Count. `raw` is the compound the orb
/// was loaded with: `Base` keeps its loaded `Fire`, `Air`, `Invulnerable` and
/// `PortalCooldown` and defaults only the absent ones.
pub fn orb_to_nbt_loaded(o: &ExperienceOrb, uuid: [i32; 4], raw: Option<&Tag>) -> Tag {
    let base = Base {
        id: "minecraft:experience_orb",
        uuid,
        position: o.position,
        motion: o.velocity,
        rotation: o.rotation,
        on_ground: o.on_ground,
        fall_distance: 0.0,
    };
    let mut tag = base.tag(raw);
    for (key, value) in [
        ("Health", Tag::Short(o.health as i16)),
        ("Age", Tag::Short(o.age.min(i16::MAX as u32) as i16)),
        ("Value", Tag::Short(o.value.min(i16::MAX as u32) as i16)),
        ("Count", Tag::Int(o.count.min(i32::MAX as u32) as i32)),
    ] {
        put(&mut tag, key, value);
    }
    // Entity.saveWithoutId writes NoGravity only when set; a stale raw one is
    // cleared when the live orb has gravity.
    put_flag(&mut tag, "NoGravity", o.no_gravity);
    tag
}
/// `ExperienceOrb` with no loaded compound.
pub fn orb_to_nbt(o: &ExperienceOrb, uuid: [i32; 4]) -> Tag {
    orb_to_nbt_loaded(o, uuid, None)
}
/// One orb with its merged `Count`.
pub fn orbs_from_nbt(tag: &Tag) -> Vec<ExperienceOrb> {
    let Some(position) = position(tag) else {
        return Vec::new();
    };
    let count = number(tag.get("Count")).unwrap_or(1).max(1) as u32;
    let orb = ExperienceOrb {
        rotation: rotation(tag),
        join: Default::default(),
        no_gravity: flag(tag, "NoGravity"),
        id: 0,
        position,
        previous: position,
        velocity: motion(tag),
        value: number(tag.get("Value")).unwrap_or(1).max(1) as u32,
        age: number(tag.get("Age")).unwrap_or(0).max(0) as u32,
        on_ground: flag(tag, "OnGround"),
        count,
        ticks: 0,
        health: number(tag.get("Health")).unwrap_or(5) as i32,
    };
    vec![orb]
}

/// `MobEffectInstance.CODEC` for one effect: its namespaced id, `amplifier`
/// (Byte, omitted at 0, clamped to 0..=255), `duration` (Int, omitted at 0)
/// and `show_icon` (always written).
pub fn mob_effect_tag(effect: &str, duration: i32, amplifier: i32) -> Tag {
    let id = match crate::brewing::effect(effect) {
        Some(def) => crate::brewing::namespaced(def.id).to_owned(),
        None if effect.contains(':') => effect.to_owned(),
        None => format!("minecraft:{effect}"),
    };
    let mut entries = vec![("id", string(&id))];
    let amplifier = amplifier.clamp(0, 255);
    if amplifier != 0 {
        entries.push(("amplifier", Tag::Byte(amplifier as u8 as i8)));
    }
    if duration != 0 {
        entries.push(("duration", Tag::Int(duration)));
    }
    entries.push(("show_icon", Tag::Byte(1)));
    Tag::compound(entries)
}
/// The full `PotionContents` form of one custom effect:
/// `{custom_effects:[{id, duration?, show_icon:1b}]}`.
pub fn custom_effect_potion_contents(effect: &str, duration: i32) -> Tag {
    Tag::compound([(
        "custom_effects",
        Tag::List(vec![mob_effect_tag(effect, duration, 0)]),
    )])
}
/// Whether a stack carries a non-empty `minecraft:potion_contents` (a potion
/// id or non-empty custom effects), in its modelled components or as a raw
/// unmodelled component.
pub fn item_has_potion_effect(stack: &crate::items::ItemStack) -> bool {
    if stack.potion().is_some() || !stack.custom_potion_effects().is_empty() {
        return true;
    }
    match stack
        .data()
        .and_then(|d| d.other("minecraft:potion_contents"))
    {
        Some(Tag::Compound(map)) => {
            map.get(&"potion".into()).is_some()
                || matches!(map.get(&"custom_effects".into()), Some(Tag::List(list)) if !list.is_empty())
        }
        Some(Tag::String(_)) => true,
        _ => false,
    }
}
/// Put `effect` for `duration` into a stack's `minecraft:potion_contents`
/// `custom_effects`, preserving its other components.
pub fn set_item_custom_effect(stack: &mut crate::items::ItemStack, effect: &str, duration: i32) {
    let data = stack.data_mut();
    // Fold a raw unmodelled component into the modelled potion fields.
    if let Some(pos) = data
        .other
        .iter()
        .position(|(k, _)| k == "minecraft:potion_contents")
    {
        let (_, raw) = data.other.remove(pos);
        match raw {
            Tag::String(s) => {
                if data.potion.is_none() {
                    data.potion = Some(Arc::from(s.to_string_lossy().as_str()));
                }
            }
            Tag::Compound(map) => {
                for (k, v) in map {
                    let key = k.to_string_lossy();
                    if key == "potion" {
                        if data.potion.is_none()
                            && let Tag::String(s) = v
                        {
                            data.potion = Some(Arc::from(s.to_string_lossy().as_str()));
                        }
                    } else if !data
                        .potion_extra
                        .iter()
                        .any(|(existing, _)| existing.as_str() == key.as_str())
                    {
                        data.potion_extra.push((key, v));
                    }
                }
            }
            _ => {}
        }
    }
    data.potion_extra.retain(|(k, _)| k != "custom_effects");
    data.potion_extra.push((
        "custom_effects".to_owned(),
        Tag::List(vec![mob_effect_tag(effect, duration, 0)]),
    ));
    data.potion_extra.sort_by(|a, b| a.0.cmp(&b.0));
}
/// The effects of a stack's `minecraft:potion_contents`: modelled custom
/// effects, then a raw unmodelled component, then the potion's own table.
fn item_potion_effects(stack: &crate::items::ItemStack) -> Vec<(String, i32, i32)> {
    let custom = stack.custom_potion_effects();
    if !custom.is_empty() {
        return custom;
    }
    if let Some(Tag::Compound(map)) = stack
        .data()
        .and_then(|d| d.other("minecraft:potion_contents"))
    {
        if let Some(Tag::List(list)) = map.get(&"custom_effects".into()) {
            let effects: Vec<_> = list
                .iter()
                .filter_map(|e| {
                    Some((
                        text(e.get("id"))?,
                        number(e.get("duration")).unwrap_or(0) as i32,
                        (number(e.get("amplifier")).unwrap_or(0) as i8 as u8) as i32,
                    ))
                })
                .collect();
            if !effects.is_empty() {
                return effects;
            }
        }
        if let Some(potion) = map.get(&"potion".into()).and_then(|t| text(Some(t)))
            && let Some(def) = crate::brewing::potion(&potion)
        {
            return def
                .effects
                .iter()
                .map(|&(id, duration, amplifier)| (id.to_owned(), duration, amplifier))
                .collect();
        }
    }
    stack
        .potion()
        .and_then(crate::brewing::potion)
        .map(|def| {
            def.effects
                .iter()
                .map(|&(id, duration, amplifier)| (id.to_owned(), duration, amplifier))
                .collect()
        })
        .unwrap_or_default()
}
/// `PotionContents.getColorOptional` of a stack: the stack's `custom_color`
/// or the amplifier-weighted mix of its effects; None when the stack has no
/// potion id and no custom effects (an empty `PotionContents`).
pub fn item_potion_color(stack: &crate::items::ItemStack) -> Option<u32> {
    let custom_color = stack
        .data()
        .and_then(|d| {
            d.potion_extra
                .iter()
                .find(|(k, _)| k == "custom_color")
                .and_then(|(_, t)| crate::save::number(Some(t)))
                .or_else(|| match d.other("minecraft:potion_contents") {
                    Some(Tag::Compound(map)) => map
                        .get(&"custom_color".into())
                        .and_then(|t| crate::save::number(Some(t))),
                    _ => None,
                })
        })
        .map(|c| (c as u32) & 0x00FF_FFFF);
    if stack.potion().is_none()
        && stack.custom_potion_effects().is_empty()
        && custom_color.is_none()
        && !item_has_potion_effect(stack)
    {
        return None;
    }
    if let Some(color) = custom_color {
        return Some(color);
    }
    // PotionContents.getAllEffects: the potion's effects then custom_effects.
    let contents = crate::brewing::contents_effects(stack);
    if contents.is_empty() {
        let effects = item_potion_effects(stack);
        return Some(horizon_client_core::potions::effects_color(
            effects
                .iter()
                .map(|(id, _, amplifier)| (id.as_str(), *amplifier)),
        ));
    }
    Some(horizon_client_core::potions::effects_color(
        contents.iter().map(|(id, _, amplifier)| (*id, *amplifier)),
    ))
}
/// The first non-instant effect in a stack's `minecraft:potion_contents`,
/// with `ItemStack.potion_duration_scale()` applied (0.125 for a tipped arrow,
/// 1 for a plain arrow, or the stack's component): (namespaced id, duration).
/// Custom effects take precedence over the potion's effect table.
pub fn item_arrow_effect(stack: &crate::items::ItemStack) -> Option<(&'static str, i32)> {
    let (id, duration, _) = item_potion_effects(stack)
        .into_iter()
        .find(|(id, _, _)| !crate::brewing::effect(id).is_some_and(|e| e.instant))?;
    let def = crate::brewing::effect(&id)?;
    let scale = stack.potion_duration_scale();
    let scaled = (duration as f32 * scale).floor() as i32;
    Some((crate::brewing::namespaced(def.id), scaled.max(1)))
}

/// `Projectile` + `AbstractArrow.addAdditionalSaveData` of a live arrow (or
/// `ThrownTrident` of a mob with `ProjectileKind::Trident`);
/// `in_block` is its `inBlockState`, `raw` the compound it was loaded with.
pub fn arrow_to_nbt(
    p: &Projectile,
    uuid: [i32; 4],
    owner: Option<[i32; 4]>,
    in_block: Option<Tag>,
    raw: Option<&Tag>,
) -> Option<Tag> {
    let a = p.arrow.as_deref()?;
    let trident = matches!(p.kind, ProjectileKind::Trident);
    let (base_damage, critical, effect) = match &p.kind {
        ProjectileKind::Arrow {
            base_damage,
            critical,
            effect,
        } => (*base_damage, *critical, *effect),
        ProjectileKind::Trident => (2.0, false, None),
        _ => return None,
    };
    let spectral = !trident
        && (a.spectral || &*a.pickup_item.item == "minecraft:spectral_arrow");
    // 1.21.5 carries an arrow's lasting effect in its pickup item's
    // `minecraft:potion_contents` (`custom_effects`); write it there when the
    // live arrow has an effect and the item does not already carry one.
    let mut item = a.pickup_item.clone();
    if !spectral
        && let Some((id, duration)) = effect
        && !item_has_potion_effect(&item)
    {
        set_item_custom_effect(&mut item, id, duration);
    }
    let base = Base {
        // A spectral arrow is its own entity type.
        id: if trident {
            "minecraft:trident"
        } else if spectral {
            "minecraft:spectral_arrow"
        } else {
            "minecraft:arrow"
        },
        uuid,
        position: p.position,
        motion: p.velocity,
        rotation: [p.yaw, p.pitch],
        on_ground: false,
        fall_distance: a.fall_distance,
    };
    let mut tag = base.tag(raw);
    for (key, value) in [
        ("Fire", Tag::Short(a.fire_ticks as i16)),
        ("life", Tag::Short(a.life as i16)),
        ("shake", Tag::Byte(a.shake as i8)),
        ("inGround", Tag::Byte(i8::from(a.in_ground))),
        ("pickup", Tag::Byte(a.pickup.byte())),
        ("damage", Tag::Double(base_damage.to_bits())),
        ("crit", Tag::Byte(i8::from(critical))),
        ("PierceLevel", Tag::Byte(a.pierce as i8)),
        ("HasBeenShot", Tag::Byte(i8::from(a.has_been_shot))),
        ("item", item_to_nbt(&item)),
    ] {
        put(&mut tag, key, value);
    }
    if let Tag::Compound(map) = &mut tag {
        map.entry("SoundEvent".into()).or_insert_with(|| {
            string(if trident {
                "minecraft:item.trident.hit_ground"
            } else {
                "minecraft:entity.arrow.hit"
            })
        });
        // Projectile: LeftOwner only when set; Owner as the UUID.
        map.remove(&"LeftOwner".into());
        map.remove(&"inBlockState".into());
        map.remove(&"weapon".into());
        if !trident {
            map.remove(&"DealtDamage".into());
        }
    }
    if trident {
        // ThrownTrident.addAdditionalSaveData always writes DealtDamage.
        put(&mut tag, "DealtDamage", Tag::Byte(i8::from(a.dealt_damage)));
    }
    // SpectralArrow.addAdditionalSaveData: `Duration`, the live field (200 when
    // freshly made); a normal arrow and a trident never save it.
    if spectral {
        put(&mut tag, "Duration", Tag::Int(a.duration));
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"Duration".into());
    }
    if let Some(weapon) = &a.fired_from_weapon {
        put(&mut tag, "weapon", item_to_nbt(weapon));
    }
    put_flag(&mut tag, "LeftOwner", p.left_owner);
    if let Some(state) = in_block {
        put(&mut tag, "inBlockState", state);
    }
    put_flag(&mut tag, "NoGravity", p.no_gravity);
    if let Some(owner) = owner {
        put(&mut tag, "Owner", Tag::IntArray(owner.to_vec()));
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"Owner".into());
    }
    Some(tag)
}
/// A saved arrow as a live one (`readAdditionalSaveData`), with its
/// `inBlockState` compound for the caller to resolve. `effect` is the tipped
/// arrow's lasting effect from its item; when the closure returns None the
/// stack's own `minecraft:potion_contents` (potion or custom_effects) is read
/// instead; a spectral arrow ignores it and always glows for its saved
/// `Duration`.
pub fn arrow_from_nbt(
    tag: &Tag,
    player: Option<[i32; 4]>,
    effect: impl FnOnce(&crate::items::ItemStack) -> Option<(&'static str, i32)>,
) -> Option<(Projectile, Option<Tag>)> {
    let position = position(tag)?;
    let owner = uuid_from_tag(tag.get("Owner"));
    let from_player = player.is_some() && owner == player;
    // `getDefaultPickupItem`: a `SpectralArrow` is picked up as its own item.
    let spectral = kind(tag).as_deref() == Some("minecraft:spectral_arrow");
    // `SpectralArrow.addAdditionalSaveData`: `Duration`, 200 when absent.
    let duration = if spectral {
        number(tag.get("Duration")).unwrap_or(200) as i32
    } else {
        200
    };
    let default_item = if spectral {
        "minecraft:spectral_arrow"
    } else {
        "minecraft:arrow"
    };
    let item = tag
        .get("item")
        .and_then(item_from_nbt)
        .unwrap_or_else(|| crate::items::ItemStack::new(default_item, 1));
    let loaded_effect = if spectral {
        // `SpectralArrow.doPostHurtEffects`: always Glowing for its `duration`.
        Some(("minecraft:glowing", duration))
    } else {
        effect(&item).or_else(|| item_arrow_effect(&item))
    };
    let kind = ProjectileKind::Arrow {
        base_damage: float(tag.get("damage")).unwrap_or(2.0),
        critical: flag(tag, "crit"),
        effect: loaded_effect,
    };
    let mut p = Projectile::new(kind, position, from_player.then_some(Who::Player));
    p.velocity = motion(tag);
    [p.yaw, p.pitch] = rotation(tag);
    p.left_owner = flag(tag, "LeftOwner");
    p.owner_uuid = owner;
    p.no_gravity = flag(tag, "NoGravity");
    let a = p.arrow.as_mut()?;
    a.life = number(tag.get("life")).unwrap_or(0) as i16 as i32;
    a.shake = (number(tag.get("shake")).unwrap_or(0) as i8 as u8).into();
    a.in_ground = flag(tag, "inGround");
    a.pickup = Pickup::from_byte(number(tag.get("pickup")).unwrap_or(0));
    a.pierce = number(tag.get("PierceLevel")).unwrap_or(0) as u8;
    a.has_been_shot = flag(tag, "HasBeenShot");
    a.fire_ticks = number(tag.get("Fire")).unwrap_or(0) as i16 as i32;
    a.fall_distance = float(tag.get("fall_distance")).unwrap_or(0.0);
    a.spectral = spectral;
    a.duration = duration;
    a.pickup_item = item;
    a.fired_from_weapon = tag.get("weapon").and_then(item_from_nbt);
    a.dealt_damage = flag(tag, "DealtDamage");
    p.stuck = a.in_ground;
    Some((p, tag.get("inBlockState").cloned()))
}

/// `LargeFireball`, `SmallFireball` and `WitherSkull`:
/// `AbstractHurtingProjectile`'s `acceleration_power`, `Projectile`'s owner and
/// flags, and the kind's own save keys (`ExplosionPower` for a large fireball,
/// `Item` for a `Fireball`, `dangerous` for a wither skull).
pub fn fireball_to_nbt(
    p: &Projectile,
    uuid: [i32; 4],
    owner: Option<[i32; 4]>,
    raw: Option<&Tag>,
) -> Option<Tag> {
    let power = match p.kind {
        ProjectileKind::LargeFireball { power } => Some(power),
        ProjectileKind::SmallFireball
        | ProjectileKind::WindCharge
        | ProjectileKind::BreezeWindCharge
        | ProjectileKind::WitherSkull { .. } => None,
        _ => return None,
    };
    let base = Base {
        id: p.kind.id(),
        uuid,
        position: p.position,
        motion: p.velocity,
        rotation: [p.yaw, p.pitch],
        on_ground: false,
        fall_distance: 0.0,
    };
    let mut tag = base.tag(raw);
    put(
        &mut tag,
        "acceleration_power",
        Tag::Double(p.acceleration.to_bits()),
    );
    put_projectile(&mut tag, p, owner);
    // AbstractHurtingProjectile.tick: shouldBurn is true for the fireballs
    // and the wither skull, so once ticked they igniteForSeconds(1) every
    // tick. Wind charges are no hurting projectile and do not burn.
    if p.age > 0 && !p.kind.ignores_blast() {
        let fire = number(tag.get("Fire")).unwrap_or(0).max(20);
        put(&mut tag, "Fire", Tag::Short(fire as i16));
    }
    if let Some(power) = power {
        put(&mut tag, "ExplosionPower", Tag::Byte(power as i8));
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"ExplosionPower".into());
    }
    match p.kind {
        ProjectileKind::WitherSkull { dangerous } => {
            put(&mut tag, "dangerous", Tag::Byte(i8::from(dangerous)));
        }
        _ => {
            if let Tag::Compound(map) = &mut tag {
                map.remove(&"dangerous".into());
            }
        }
    }
    // Fireball.addAdditionalSaveData: the item `getItem` returns, a fire
    // charge unless `setItem` was given another (kept as a single one).
    if let Some(item) = &p.item {
        put(&mut tag, "Item", item_to_nbt(item));
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"Item".into());
    }
    Some(tag)
}

/// `Projectile.addAdditionalSaveData`: Owner, LeftOwner only when set, and
/// the explicit HasBeenShot flag.
fn put_projectile(tag: &mut Tag, p: &Projectile, owner: Option<[i32; 4]>) {
    put_flag(tag, "LeftOwner", p.left_owner);
    put_flag(tag, "NoGravity", p.no_gravity);
    put(tag, "HasBeenShot", Tag::Byte(i8::from(p.has_been_shot)));
    if let Some(owner) = owner {
        put(tag, "Owner", Tag::IntArray(owner.to_vec()));
    } else if let Tag::Compound(map) = tag {
        map.remove(&"Owner".into());
    }
}

/// The thrown item projectiles Horizon saves: each entity type's id is also
/// the item it saves when none was loaded (`getDefaultItem`).
const THROWABLE_ITEMS: [&str; 6] = [
    "minecraft:snowball",
    "minecraft:egg",
    "minecraft:ender_pearl",
    "minecraft:splash_potion",
    "minecraft:lingering_potion",
    "minecraft:experience_bottle",
];
/// The item a throwable flies as: its stack (a potion's), the mod type's
/// item, or the item its entity type is named after.
fn throwable_item(kind: &ProjectileKind) -> Option<&str> {
    match kind {
        ProjectileKind::Thrown(t) => Some(t.item),
        ProjectileKind::Potion(stack, _) => Some(&stack.item),
        _ => THROWABLE_ITEMS.iter().find(|id| **id == kind.id()).copied(),
    }
}

/// The thrown kind an entity id names: vanilla's, or a content mod's type.
/// A potion flies as the item its entity type names, which is the item a
/// summoned one has when it names none (`getDefaultItem`).
pub fn throwable_kind(id: &str) -> Option<ProjectileKind> {
    if !THROWABLE_ITEMS.contains(&id) {
        return crate::projectiles::thrown_type(id).map(ProjectileKind::Thrown);
    }
    match id {
        "minecraft:snowball" => Some(ProjectileKind::Snowball),
        "minecraft:egg" => Some(ProjectileKind::Egg),
        "minecraft:ender_pearl" => Some(ProjectileKind::EnderPearl),
        // The entity type is the id; the `Item` read later may be another potion.
        "minecraft:experience_bottle" => Some(ProjectileKind::ExperienceBottle),
        _ => Some(ProjectileKind::Potion(
            Box::new(crate::items::ItemStack::new(id, 1)),
            id == "minecraft:lingering_potion",
        )),
    }
}

/// Whether its chunk saves it: the kinds `arrow_to_nbt`, `fireball_to_nbt`
/// and [`throwable_to_nbt`] write.
pub fn saved_with_chunk(p: &Projectile) -> bool {
    // No wildcard: a kind added to `ProjectileKind` must say here whether its
    // chunk saves it (`Entity.shouldBeSaved` is true for every projectile in
    // vanilla), and a `true` needs a writer in `entity_chunks`.
    match &p.kind {
        ProjectileKind::LargeFireball { .. }
        | ProjectileKind::SmallFireball
        | ProjectileKind::WindCharge
        | ProjectileKind::BreezeWindCharge
        | ProjectileKind::WitherSkull { .. }
        | ProjectileKind::Snowball
        | ProjectileKind::Egg
        | ProjectileKind::EnderPearl
        | ProjectileKind::Potion(..)
        | ProjectileKind::ExperienceBottle
        | ProjectileKind::LlamaSpit
        | ProjectileKind::ShulkerBullet { .. }
        | ProjectileKind::Thrown(_) => true,
        // Arrows and a mob's thrown trident share `arrow_to_nbt`; both need
        // their live `ArrowState`.
        ProjectileKind::Arrow { .. } | ProjectileKind::Trident => p.arrow.is_some(),
    }
}

/// `ThrowableItemProjectile.addAdditionalSaveData`: `Projectile`'s keys and
/// the `Item` it flies as.
pub fn throwable_to_nbt(
    p: &Projectile,
    uuid: [i32; 4],
    owner: Option<[i32; 4]>,
    raw: Option<&Tag>,
) -> Option<Tag> {
    let item = throwable_item(&p.kind)?;
    let base = Base {
        id: p.kind.id(),
        uuid,
        position: p.position,
        motion: p.velocity,
        rotation: [p.yaw, p.pitch],
        on_ground: false,
        fall_distance: 0.0,
    };
    let mut tag = base.tag(raw);
    put_projectile(&mut tag, p, owner);
    // ThrowableItemProjectile.addAdditionalSaveData writes the `Item` it flies
    // as: a potion's live stack, or the loaded custom stack a kind without its
    // own item field keeps, else `getItem`'s default. It always replaces the
    // raw value so a changed stack is written.
    let stack = match &p.kind {
        ProjectileKind::Potion(stack, _) => (**stack).clone(),
        _ => raw
            .and_then(|t| t.get("Item"))
            .and_then(item_from_nbt)
            .unwrap_or_else(|| crate::items::ItemStack::new(item, 1)),
    };
    put(&mut tag, "Item", item_to_nbt(&stack));
    Some(tag)
}

/// `ThrowableItemProjectile.readAdditionalSaveData` for the kinds
/// [`throwable_to_nbt`] writes; the owner is the player when it is theirs.
pub fn throwable_from_nbt(tag: &Tag, player: Option<[i32; 4]>) -> Option<Projectile> {
    let mut kind = throwable_kind(&kind(tag)?)?;
    // `readAdditionalSaveData` sets the `Item` it flies as, potion effects
    // and all; a tag without one keeps `getItem`'s default.
    if let ProjectileKind::Potion(stack, _) = &mut kind
        && let Some(item) = tag.get("Item").and_then(item_from_nbt)
    {
        **stack = item;
    }
    let owner = owner_uuid(tag);
    let from_player = player.is_some() && owner == player;
    let mut p = Projectile::new(kind, position(tag)?, from_player.then_some(Who::Player));
    p.velocity = motion(tag);
    [p.yaw, p.pitch] = rotation(tag);
    p.left_owner = flag(tag, "LeftOwner");
    p.has_been_shot = flag(tag, "HasBeenShot");
    p.owner_uuid = owner;
    p.no_gravity = flag(tag, "NoGravity");
    Some(p)
}

/// `LlamaSpit` and `ShulkerBullet` as `/summon` or a chunk loads them:
/// `Projectile`'s `Owner`, `LeftOwner`, `NoGravity` and the motion, and for a
/// bullet `Target`, `Dir`, `Steps`, `TXD`, `TYD` and `TZD`
/// (`ShulkerBullet.readAdditionalSaveData`). A `Target` that is not the
/// player is resolved through `resolve_mob`; one that resolves to nothing
/// has no target, so the bullet falls (`ShulkerBullet.tick`). The bullet's
/// move direction is read with `Direction.LEGACY_ID_CODEC`
/// (`Direction.from3DDataValue`: the 3D data value modulo 6).
pub fn spit_or_bullet_from_nbt_with(
    tag: &Tag,
    player: Option<[i32; 4]>,
    resolve_mob: impl FnOnce([i32; 4]) -> Option<u32>,
) -> Option<Projectile> {
    let target_uuid = uuid_from_tag(tag.get("Target"));
    let kind = match kind(tag)?.as_str() {
        "minecraft:llama_spit" => ProjectileKind::LlamaSpit,
        "minecraft:shulker_bullet" => {
            let dir = match tag.get("Dir") {
                None => None,
                Some(t) => number(Some(t)).map(|v| {
                    // `Direction.LEGACY_ID_CODEC`: Codec.BYTE, then
                    // `from3DDataValue` wraps by `abs(value % 6)`.
                    let b = v as i8 as i32;
                    (b % 6).abs() as u8
                }),
            };
            let target = match target_uuid {
                Some(uuid) if player == Some(uuid) => Some(Who::Player),
                Some(uuid) => resolve_mob(uuid).map(Who::Mob),
                None => None,
            };
            ProjectileKind::ShulkerBullet {
                target,
                dir,
                steps: number(tag.get("Steps")).unwrap_or(0) as i32,
                delta: [
                    float(tag.get("TXD")).unwrap_or(0.0),
                    float(tag.get("TYD")).unwrap_or(0.0),
                    float(tag.get("TZD")).unwrap_or(0.0),
                ],
                seed: 0,
            }
        }
        _ => return None,
    };
    let owner = owner_uuid(tag);
    let from_player = player.is_some() && owner == player;
    let mut p = Projectile::new(kind, position(tag)?, from_player.then_some(Who::Player));
    p.velocity = motion(tag);
    [p.yaw, p.pitch] = rotation(tag);
    p.left_owner = flag(tag, "LeftOwner");
    p.has_been_shot = flag(tag, "HasBeenShot");
    p.owner_uuid = owner;
    p.no_gravity = flag(tag, "NoGravity");
    Some(p)
}
/// [`spit_or_bullet_from_nbt_with`] with no mob table: a bullet's `Target`
/// resolves only when it is the player.
pub fn spit_or_bullet_from_nbt(tag: &Tag, player: Option<[i32; 4]>) -> Option<Projectile> {
    spit_or_bullet_from_nbt_with(tag, player, |_| None)
}

/// The save of [`spit_or_bullet_from_nbt`]'s kinds: `Projectile`'s keys, and
/// `ShulkerBullet.addAdditionalSaveData`'s `Target` (uuid), `Dir`, `Steps`,
/// `TXD`, `TYD` and `TZD`.
pub fn spit_or_bullet_to_nbt(
    p: &Projectile,
    uuid: [i32; 4],
    owner: Option<[i32; 4]>,
    target: Option<[i32; 4]>,
    raw: Option<&Tag>,
) -> Option<Tag> {
    if !matches!(
        p.kind,
        ProjectileKind::LlamaSpit | ProjectileKind::ShulkerBullet { .. }
    ) {
        return None;
    }
    let base = Base {
        id: p.kind.id(),
        uuid,
        position: p.position,
        motion: p.velocity,
        rotation: [p.yaw, p.pitch],
        on_ground: false,
        fall_distance: 0.0,
    };
    let mut tag = base.tag(raw);
    put_projectile(&mut tag, p, owner);
    if let ProjectileKind::ShulkerBullet {
        dir,
        steps,
        delta,
        ..
    } = &p.kind
    {
        if let Tag::Compound(map) = &mut tag {
            map.remove(&"Target".into());
            map.remove(&"Dir".into());
        }
        if let Some(target) = target {
            put(&mut tag, "Target", Tag::IntArray(target.to_vec()));
        }
        if let Some(dir) = dir {
            put(&mut tag, "Dir", Tag::Byte(*dir as i8));
        }
        put(&mut tag, "Steps", Tag::Int(*steps));
        put(&mut tag, "TXD", Tag::Double(delta[0].to_bits()));
        put(&mut tag, "TYD", Tag::Double(delta[1].to_bits()));
        put(&mut tag, "TZD", Tag::Double(delta[2].to_bits()));
    }
    Some(tag)
}

/// `Projectile`'s `Owner`.
pub fn owner_uuid(tag: &Tag) -> Option<[i32; 4]> {
    uuid_from_tag(tag.get("Owner"))
}

/// `Fireball.readAdditionalSaveData` (and, around it, `Projectile`'s Owner and
/// LeftOwner and `AbstractHurtingProjectile`'s acceleration power): a fireball
/// also reads the item it is drawn as through `setItem`, whose default is the
/// fire charge; a wind charge is no `Fireball` and has none, and a wither skull
/// reads its `dangerous` flag instead.
pub fn fireball_from_nbt(tag: &Tag, player: Option<[i32; 4]>) -> Option<Projectile> {
    let kind = match kind(tag)?.as_str() {
        "minecraft:fireball" => ProjectileKind::LargeFireball {
            power: number(tag.get("ExplosionPower")).unwrap_or(1) as i32,
        },
        "minecraft:small_fireball" => ProjectileKind::SmallFireball,
        "minecraft:wind_charge" => ProjectileKind::WindCharge,
        "minecraft:breeze_wind_charge" => ProjectileKind::BreezeWindCharge,
        "minecraft:wither_skull" => ProjectileKind::WitherSkull {
            dangerous: flag(tag, "dangerous"),
        },
        _ => return None,
    };
    let owner = uuid_from_tag(tag.get("Owner"));
    let from_player = player.is_some() && owner == player;
    let mut p = Projectile::new(kind, position(tag)?, from_player.then_some(Who::Player));
    p.velocity = motion(tag);
    [p.yaw, p.pitch] = rotation(tag);
    p.left_owner = flag(tag, "LeftOwner");
    p.has_been_shot = flag(tag, "HasBeenShot");
    p.owner_uuid = owner;
    p.no_gravity = flag(tag, "NoGravity");
    p.acceleration = float(tag.get("acceleration_power")).unwrap_or(0.1);
    if let Some(item) = tag.get("Item").and_then(item_from_nbt) {
        p.set_item(item);
    }
    Some(p)
}

/// `FireworkRocketEntity.readAdditionalSaveData`: Life, LifeTime (0 when
/// absent: a bare `/summon` explodes at once), FireworksItem and
/// ShotAtAngle, with `Projectile`'s Owner and LeftOwner.
pub struct RocketNbt {
    pub position: Vec3,
    pub motion: Vec3,
    pub rotation: [f32; 2],
    pub life: i32,
    pub lifetime: i32,
    pub item: Option<crate::items::ItemStack>,
    pub angled: bool,
    pub owner: Option<Who>,
    /// `Projectile.ownerUUID`: any owner, including a mob or a guest.
    pub owner_uuid: Option<[i32; 4]>,
    pub left_owner: bool,
    pub has_been_shot: bool,
}
pub fn firework_rocket_from_nbt(tag: &Tag, player: Option<[i32; 4]>) -> Option<RocketNbt> {
    let owner = uuid_from_tag(tag.get("Owner"));
    Some(RocketNbt {
        position: position(tag)?,
        motion: motion(tag),
        rotation: rotation(tag),
        life: number(tag.get("Life")).unwrap_or(0) as i32,
        lifetime: number(tag.get("LifeTime")).unwrap_or(0) as i32,
        item: tag.get("FireworksItem").and_then(item_from_nbt),
        angled: flag(tag, "ShotAtAngle"),
        owner: (player.is_some() && owner == player).then_some(Who::Player),
        owner_uuid: owner,
        left_owner: flag(tag, "LeftOwner"),
        has_been_shot: flag(tag, "HasBeenShot"),
    })
}

/// What `FireworkRocketEntity.addAdditionalSaveData` writes, over `Projectile`'s
/// Owner and LeftOwner.
pub struct RocketSave<'a> {
    pub rotation: [f32; 2],
    pub position: Vec3,
    pub motion: Vec3,
    pub life: i32,
    pub lifetime: i32,
    pub item: &'a crate::items::ItemStack,
    pub angled: bool,
    pub owner: Option<[i32; 4]>,
    pub left_owner: bool,
    /// `Projectile.hasBeenShot`: true once it has flown.
    pub has_been_shot: bool,
}
pub fn firework_rocket_to_nbt(r: &RocketSave, uuid: [i32; 4], raw: Option<&Tag>) -> Tag {
    let mut tag = Base {
        id: "minecraft:firework_rocket",
        uuid,
        position: r.position,
        motion: r.motion,
        rotation: r.rotation,
        on_ground: false,
        fall_distance: 0.0,
    }
    .tag(raw);
    for (key, value) in [
        ("Life", Tag::Int(r.life)),
        ("LifeTime", Tag::Int(r.lifetime)),
        ("FireworksItem", item_to_nbt(r.item)),
        ("ShotAtAngle", Tag::Byte(i8::from(r.angled))),
        // Projectile.hasBeenShot: false before the first tick, true once it has flown.
        ("HasBeenShot", Tag::Byte(i8::from(r.has_been_shot))),
    ] {
        put(&mut tag, key, value);
    }
    if let Tag::Compound(map) = &mut tag {
        // 26.3-only key: 1.21.5 stores the owner as Projectile's `Owner`.
        map.remove(&"AttachedToEntity".into());
        map.remove(&"Owner".into());
    }
    put_flag(&mut tag, "LeftOwner", r.left_owner);
    if let Some(owner) = r.owner {
        put(&mut tag, "Owner", Tag::IntArray(owner.to_vec()));
    }
    tag
}

/// A thrown trident as `AbstractArrow` + `ThrownTrident` save it.
pub struct TridentSave<'a> {
    pub position: Vec3,
    pub motion: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub in_ground: bool,
    pub life: i32,
    pub shake: u32,
    pub dealt_damage: bool,
    /// `AbstractArrow.pickup`: 0 disallowed (a mob's), 1 allowed, 2 creative only.
    pub pickup: Pickup,
    pub no_gravity: bool,
    pub fire_ticks: i32,
    pub item: &'a crate::items::ItemStack,
}
/// The remaining 1.21.5 `ThrownTrident` / `AbstractArrow` / `Projectile`
/// fields a caller with live state can supply; the default is a freshly
/// summoned trident (no owner, 2 damage, no crit, pierce 0, default sound,
/// not yet shot, owner not left).
pub struct TridentSaveExtra<'a> {
    pub owner: Option<[i32; 4]>,
    pub damage: f64,
    pub critical: bool,
    pub pierce_level: u8,
    pub weapon: Option<&'a crate::items::ItemStack>,
    pub sound_event: Option<&'a str>,
    pub has_been_shot: bool,
    pub left_owner: bool,
}
impl Default for TridentSaveExtra<'_> {
    fn default() -> Self {
        Self {
            owner: None,
            damage: 2.0,
            critical: false,
            pierce_level: 0,
            weapon: None,
            sound_event: None,
            has_been_shot: false,
            left_owner: false,
        }
    }
}
pub fn trident_to_nbt(t: &TridentSave, uuid: [i32; 4], raw: Option<&Tag>) -> Tag {
    trident_to_nbt_full(t, &TridentSaveExtra::default(), uuid, raw)
}
/// `AbstractArrow.addAdditionalSaveData` + `ThrownTrident.addAdditionalSaveData`
/// + `Projectile`'s keys.
pub fn trident_to_nbt_full(
    t: &TridentSave,
    extra: &TridentSaveExtra,
    uuid: [i32; 4],
    raw: Option<&Tag>,
) -> Tag {
    let mut tag = Base {
        id: "minecraft:trident",
        uuid,
        position: t.position,
        motion: t.motion,
        rotation: [t.yaw, t.pitch],
        on_ground: false,
        fall_distance: 0.0,
    }
    .tag(raw);
    for (key, value) in [
        ("life", Tag::Short(t.life as i16)),
        ("shake", Tag::Byte(t.shake as i8)),
        ("inGround", Tag::Byte(i8::from(t.in_ground))),
        // AbstractArrow.Pickup: 0 disallowed, 1 allowed, 2 creative only.
        ("pickup", Tag::Byte(t.pickup.byte())),
        ("damage", Tag::Double(extra.damage.to_bits())),
        ("HasBeenShot", Tag::Byte(i8::from(extra.has_been_shot))),
        ("crit", Tag::Byte(i8::from(extra.critical))),
        ("PierceLevel", Tag::Byte(extra.pierce_level as i8)),
        (
            "SoundEvent",
            string(extra.sound_event.unwrap_or("minecraft:item.trident.hit_ground")),
        ),
        ("item", item_to_nbt(t.item)),
        ("DealtDamage", Tag::Byte(i8::from(t.dealt_damage))),
        ("Fire", Tag::Short(t.fire_ticks as i16)),
    ] {
        put(&mut tag, key, value);
    }
    if let Tag::Compound(map) = &mut tag {
        map.remove(&"Owner".into());
        map.remove(&"weapon".into());
    }
    if let Some(owner) = extra.owner {
        put(&mut tag, "Owner", Tag::IntArray(owner.to_vec()));
    }
    if let Some(weapon) = extra.weapon {
        put(&mut tag, "weapon", item_to_nbt(weapon));
    }
    // Entity.saveWithoutId writes NoGravity only when set; Projectile writes
    // LeftOwner only when true.
    put_flag(&mut tag, "NoGravity", t.no_gravity);
    put_flag(&mut tag, "LeftOwner", extra.left_owner);
    tag
}
/// (position, motion, yaw, pitch, in ground, life, shake, dealt damage,
/// pickup, the trident item, and the 1.21.5 arrow/projectile fields)
pub struct TridentNbt {
    pub position: Vec3,
    pub motion: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub in_ground: bool,
    pub life: i32,
    pub shake: u32,
    pub dealt_damage: bool,
    pub pickup: Pickup,
    pub no_gravity: bool,
    pub fire_ticks: i32,
    pub item: crate::items::ItemStack,
    pub owner: Option<[i32; 4]>,
    pub damage: f64,
    pub critical: bool,
    pub pierce_level: u8,
    pub weapon: Option<crate::items::ItemStack>,
    pub sound_event: String,
    pub has_been_shot: bool,
    pub left_owner: bool,
}
pub fn trident_from_nbt(tag: &Tag) -> Option<TridentNbt> {
    let [yaw, pitch] = rotation(tag);
    Some(TridentNbt {
        position: position(tag)?,
        motion: motion(tag),
        yaw,
        pitch,
        in_ground: flag(tag, "inGround"),
        life: number(tag.get("life")).unwrap_or(0) as i32,
        shake: (number(tag.get("shake")).unwrap_or(0) as i8 as u8) as u32,
        dealt_damage: flag(tag, "DealtDamage"),
        pickup: Pickup::from_byte(number(tag.get("pickup")).unwrap_or(0)),
        no_gravity: flag(tag, "NoGravity"),
        fire_ticks: number(tag.get("Fire")).unwrap_or(0) as i32,
        item: tag
            .get("item")
            .and_then(item_from_nbt)
            .unwrap_or_else(|| crate::items::ItemStack::new("minecraft:trident", 1)),
        owner: uuid_from_tag(tag.get("Owner")),
        damage: float(tag.get("damage")).unwrap_or(2.0),
        critical: flag(tag, "crit"),
        pierce_level: number(tag.get("PierceLevel")).unwrap_or(0) as u8,
        weapon: tag.get("weapon").and_then(item_from_nbt),
        sound_event: text(tag.get("SoundEvent"))
            .unwrap_or_else(|| "minecraft:item.trident.hit_ground".to_string()),
        has_been_shot: flag(tag, "HasBeenShot"),
        left_owner: flag(tag, "LeftOwner"),
    })
}

/// Full 1.21.5 `FallingBlockEntity` save state, including the base `Rotation`
/// and `OnGround` and the carried block entity's `TileEntityData`.
pub struct FallingBlockSave<'a> {
    pub state: Tag,
    pub position: Vec3,
    pub motion: Vec3,
    pub rotation: [f32; 2],
    pub on_ground: bool,
    pub time: i32,
    pub drop_item: bool,
    pub damage: crate::falling_block::Damage,
    pub fall_distance: f64,
    pub tile_entity_data: Option<&'a Tag>,
    pub uuid: [i32; 4],
}
/// `FallingBlockEntity` as loaded, including base `Rotation`/`OnGround` and
/// `TileEntityData`.
pub struct FallingBlockNbt {
    pub state: Tag,
    pub position: Vec3,
    pub motion: Vec3,
    pub rotation: [f32; 2],
    pub on_ground: bool,
    pub time: i32,
    pub fall_distance: f64,
    pub no_gravity: bool,
    pub drop_item: bool,
    pub tile_entity_data: Option<Tag>,
}
/// `FallingBlockEntity.addAdditionalSaveData`: BlockState, Time, DropItem,
/// damage settings, optional TileEntityData, over the base fields.
pub fn falling_block_to_nbt_full(s: &FallingBlockSave) -> Tag {
    falling_block_to_nbt_full_loaded(s, None)
}
/// [`falling_block_to_nbt_full`] over the compound the block was loaded with:
/// `Base` keeps its loaded `Fire`, `Air`, `Invulnerable` and `PortalCooldown`
/// and defaults only the absent ones.
pub fn falling_block_to_nbt_full_loaded(s: &FallingBlockSave, raw: Option<&Tag>) -> Tag {
    let base = Base {
        id: "minecraft:falling_block",
        uuid: s.uuid,
        position: s.position,
        motion: s.motion,
        rotation: s.rotation,
        on_ground: s.on_ground,
        fall_distance: s.fall_distance,
    };
    let mut tag = base.tag(raw);
    for (key, value) in [
        ("BlockState", s.state.clone()),
        ("Time", Tag::Int(s.time)),
        ("DropItem", Tag::Byte(i8::from(s.drop_item))),
    ] {
        put(&mut tag, key, value);
    }
    s.damage.save(&mut tag);
    falling_block_set_tile_entity_data(&mut tag, s.tile_entity_data);
    tag
}
/// `FallingBlockEntity.addAdditionalSaveData`: writes `TileEntityData` only
/// while the block carries a non-null block entity compound.
pub fn falling_block_set_tile_entity_data(tag: &mut Tag, data: Option<&Tag>) {
    if let Tag::Compound(map) = tag {
        match data {
            Some(Tag::Compound(c)) => {
                map.insert("TileEntityData".into(), Tag::Compound(c.clone()));
            }
            _ => {
                map.remove(&"TileEntityData".into());
            }
        }
    }
}
/// `FallingBlockEntity.readAdditionalSaveData`: the carried block entity's
/// compound, when present.
pub fn falling_block_tile_entity_data(tag: &Tag) -> Option<Tag> {
    match tag.get("TileEntityData") {
        Some(Tag::Compound(_)) => tag.get("TileEntityData").cloned(),
        _ => None,
    }
}
/// `FallingBlockEntity`: BlockState, Time, DropItem, HurtEntities.
#[allow(clippy::too_many_arguments)]
pub fn falling_block_to_nbt(
    state: Tag,
    position: Vec3,
    motion: Vec3,
    time: i32,
    drop_item: bool,
    damage: crate::falling_block::Damage,
    fall_distance: f64,
    rotation: [f32; 2],
    uuid: [i32; 4],
) -> Tag {
    falling_block_to_nbt_full(&FallingBlockSave {
        state,
        position,
        motion,
        rotation,
        on_ground: false,
        time,
        drop_item,
        damage,
        fall_distance,
        tile_entity_data: None,
        uuid,
    })
}
/// (block state tag, position, motion, time, fall distance)
pub fn falling_block_from_nbt(tag: &Tag) -> Option<(Tag, Vec3, Vec3, i32, f64)> {
    Some((
        tag.get("BlockState")?.clone(),
        position(tag)?,
        motion(tag),
        number(tag.get("Time")).unwrap_or(0) as i32,
        float(tag.get("fall_distance")).unwrap_or(0.0),
    ))
}
/// Full `FallingBlockEntity.readAdditionalSaveData`.
pub fn falling_block_from_nbt_full(tag: &Tag) -> Option<FallingBlockNbt> {
    Some(FallingBlockNbt {
        state: tag
            .get("BlockState")
            .cloned()
            .unwrap_or_else(|| Tag::compound([("Name", string("minecraft:sand"))])),
        position: position(tag)?,
        motion: motion(tag),
        rotation: rotation(tag),
        on_ground: flag(tag, "OnGround"),
        time: number(tag.get("Time")).unwrap_or(0) as i32,
        fall_distance: float(tag.get("fall_distance")).unwrap_or(0.0),
        no_gravity: flag(tag, "NoGravity"),
        drop_item: number(tag.get("DropItem")).is_none_or(|v| v != 0),
        tile_entity_data: falling_block_tile_entity_data(tag),
    })
}

/// `NoGravity` and `DropItem` (true when absent) of a saved falling block.
pub fn falling_block_flags(tag: &Tag) -> (bool, bool) {
    (
        flag(tag, "NoGravity"),
        number(tag.get("DropItem")).is_none_or(|v| v != 0),
    )
}

/// Painting.addAdditionalSaveData: `facing`, `variant` and `block_pos`.
pub fn painting_to_nbt(p: &Painting, uuid: [i32; 4], raw: Option<&Tag>) -> Tag {
    let (lo, hi) = p.bounds();
    let base = Base {
        id: "minecraft:painting",
        uuid,
        position: Vec3::new(
            (lo[0] + hi[0]) / 2.0,
            (lo[1] + hi[1]) / 2.0,
            (lo[2] + hi[2]) / 2.0,
        ),
        motion: Vec3::ZERO,
        rotation: [f32::from(p.facing) * 90.0, 0.0],
        on_ground: false,
        fall_distance: 0.0,
    };
    let mut tag = base.tag(raw);
    put(&mut tag, "facing", Tag::Byte(p.facing as i8));
    put(&mut tag, "variant", string(&p.variant));
    put(&mut tag, "block_pos", Tag::IntArray(p.pos.to_vec()));
    tag
}
/// `BlockAttachedEntity.readAdditionalSaveData`: `block_pos` is accepted only
/// when it is less than 16 blocks from `blockPosition()` (the block holding
/// `Pos`); a missing, malformed or farther one falls back to that block. A
/// missing `Pos` reads as `Vec3.ZERO` (`Entity.load`).
fn attached_block_pos(tag: &Tag) -> [i32; 3] {
    let at = position(tag).unwrap_or(Vec3::ZERO);
    let derived = [
        at.x.floor() as i32,
        at.y.floor() as i32,
        at.z.floor() as i32,
    ];
    let Some(pos) = block_pos_codec(tag.get("block_pos")) else {
        return derived;
    };
    let d = [0, 1, 2].map(|i| i64::from(pos[i]) - i64::from(derived[i]));
    let dist_sqr = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    // `BlockPos.closerThan(other, 16.0)`: strictly less than 16^2.
    if dist_sqr < 16 * 16 { pos } else { derived }
}
/// The block position, facing and variant of a saved painting. A missing
/// `variant` is 1.21.5's default painting (`minecraft:kebab`); `facing` is
/// `Direction.LEGACY_ID_CODEC`'s 2D byte (`Codec.BYTE` then
/// `Direction.from2DDataValue`: `abs(b % 4)`, 0 SOUTH .. 3 EAST).
pub fn painting_from_nbt(tag: &Tag) -> Option<([i32; 3], u8, String)> {
    let pos = attached_block_pos(tag);
    let b = number(tag.get("facing")).unwrap_or(0) as i8 as i32;
    let facing = (b % 4).abs() as u8;
    let variant = text(tag.get("variant")).unwrap_or_else(|| "minecraft:kebab".to_string());
    Some((pos, facing, variant))
}
/// Cushion.addAdditionalSaveData: the block it sits on and its colour.
pub fn cushion_to_nbt(c: &Cushion, uuid: [i32; 4], raw: Option<&Tag>) -> Tag {
    let base = Base {
        id: "minecraft:cushion",
        uuid,
        position: c.position,
        motion: Vec3::ZERO,
        rotation: [c.yaw, 0.0],
        on_ground: false,
        fall_distance: 0.0,
    };
    let mut tag = base.tag(raw);
    put(&mut tag, "block_pos", Tag::IntArray(c.pos.to_vec()));
    put(&mut tag, "color", string(c.color_name()));
    tag
}
/// The position, block position, yaw and colour of a saved cushion.
pub fn cushion_from_nbt(tag: &Tag, id: u32) -> Option<Cushion> {
    let position = position(tag)?;
    let pos = match tag.get("block_pos") {
        Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
        _ => [
            position.x.floor() as i32,
            position.y.floor() as i32,
            position.z.floor() as i32,
        ],
    };
    let yaw = match tag.get("Rotation") {
        Some(Tag::List(l)) => l
            .first()
            .and_then(|v| crate::save::float(Some(v)))
            .unwrap_or(0.0) as f32,
        _ => 0.0,
    };
    let color =
        crate::entities::dye_index(&text(tag.get("color")).unwrap_or_else(|| "white".into()));
    Some(Cushion {
        id,
        position,
        pos,
        yaw,
        color,
        check_interval: 0,
    })
}

/// `EyeOfEnder.addAdditionalSaveData`: Entity base fields and the `Item`
/// stack (`EyeOfEnder.getDefaultItem` is a plain eye of ender).
pub fn eye_of_ender_to_nbt(
    position: Vec3,
    motion: Vec3,
    rotation: [f32; 2],
    uuid: [i32; 4],
    raw: Option<&Tag>,
) -> Tag {
    let base = Base {
        id: "minecraft:eye_of_ender",
        uuid,
        position,
        motion,
        rotation,
        on_ground: false,
        fall_distance: 0.0,
    };
    let mut tag = base.tag(raw);
    // EyeOfEnder.addAdditionalSaveData saves its `Item` stack; Horizon draws
    // the eye itself and has no live item, so the loaded stack is preserved
    // and a fresh eye writes `getDefaultItem`'s plain eye of ender.
    let item = raw
        .and_then(|t| t.get("Item"))
        .cloned()
        .unwrap_or_else(|| {
            item_to_nbt(&crate::items::ItemStack::new("minecraft:ender_eye", 1))
        });
    put(&mut tag, "Item", item);
    tag
}
/// `EyeOfEnder.readAdditionalSaveData`: the saved `Item` stack, or the
/// default eye of ender when the key is absent.
pub fn eye_of_ender_item(tag: &Tag) -> crate::items::ItemStack {
    tag.get("Item")
        .and_then(item_from_nbt)
        .unwrap_or_else(|| crate::items::ItemStack::new("minecraft:ender_eye", 1))
}
/// `EyeOfEnder.readAdditionalSaveData` / `Entity.load`: the position, motion
/// and rotation of a saved eye of ender. The saved `Item` is the fixed
/// ender-eye sprite Horizon draws itself (`EyeOfEnder.setItem` skip:ui); the
/// eye's target, life and survive flag are not saved in 1.21.5 and start at
/// their defaults after a load.
pub fn eye_of_ender_from_nbt(tag: &Tag) -> Option<(Vec3, Vec3, [f32; 2])> {
    Some((position(tag)?, motion(tag), rotation(tag)))
}

/// `AreaEffectCloud.addAdditionalSaveData`: the base entity fields, `Owner`
/// (a UUID), the 1.21.5 `Particle` compound and `potion_contents`.
pub struct CloudSave<'a> {
    pub position: Vec3,
    pub motion: Vec3,
    pub rotation: [f32; 2],
    pub on_ground: bool,
    pub fall_distance: f64,
    pub uuid: [i32; 4],
    pub owner: Option<[i32; 4]>,
    pub particle: Option<&'a Tag>,
    pub potion_contents: Option<&'a Tag>,
}
/// Shared cloud builder: base keys, `Owner`, `Particle` and `potion_contents`
/// (26.3's `custom_particle` is removed). Callers overwrite the timing and
/// radius fields with the live cloud's values afterwards, or rely on the
/// 1.21.5 defaults filled in here.
pub fn area_effect_cloud_to_nbt(s: &CloudSave, raw: Option<&Tag>) -> Tag {
    let base = Base {
        id: "minecraft:area_effect_cloud",
        uuid: s.uuid,
        position: s.position,
        motion: s.motion,
        rotation: s.rotation,
        on_ground: s.on_ground,
        fall_distance: s.fall_distance,
    };
    let mut tag = base.tag(raw);
    if let Tag::Compound(map) = &mut tag {
        // Entity.saveWithoutId: a fresh entity saves Fire:-1s (its
        // remainingFireTicks is -getFireImmuneTicks()); a loaded value passes
        // through. Air, Invulnerable and PortalCooldown likewise keep what the
        // loaded compound carried, or their vanilla defaults from Base.
        map.insert(
            "Fire".into(),
            raw.and_then(|t| t.get("Fire")).cloned().unwrap_or(Tag::Short(-1)),
        );
        for key in ["Air", "Invulnerable", "PortalCooldown"] {
            if let Some(value) = raw.and_then(|t| t.get(key)) {
                map.insert(key.into(), value.clone());
            }
        }
        map.remove(&"custom_particle".into());
        match s.particle {
            Some(p) => {
                map.insert("Particle".into(), p.clone());
            }
            None => {
                map.insert(
                    "Particle".into(),
                    Tag::compound([
                        ("type", string("minecraft:entity_effect")),
                        ("color", Tag::Int(-1)),
                    ]),
                );
            }
        }
        match s.potion_contents {
            Some(p) => {
                map.insert("potion_contents".into(), p.clone());
            }
            None => {
                map.remove(&"potion_contents".into());
            }
        }
        match s.owner {
            Some(owner) => {
                map.insert("Owner".into(), Tag::IntArray(owner.to_vec()));
            }
            None => {
                map.remove(&"Owner".into());
            }
        }
        for (key, value) in [
            ("Age", Tag::Int(0)),
            ("Duration", Tag::Int(-1)),
            ("WaitTime", Tag::Int(20)),
            ("ReapplicationDelay", Tag::Int(20)),
            ("DurationOnUse", Tag::Int(0)),
            ("Radius", Tag::Float(3.0f32.to_bits())),
            ("RadiusPerTick", Tag::Float(0.0f32.to_bits())),
            ("RadiusOnUse", Tag::Float(0.0f32.to_bits())),
        ] {
            map.entry(key.into()).or_insert(value);
        }
    }
    tag
}
/// The shared base, `Owner`, `Particle` and `potion_contents` read back from
/// an area effect cloud compound.
pub struct CloudNbt {
    pub position: Vec3,
    pub motion: Vec3,
    pub rotation: [f32; 2],
    pub on_ground: bool,
    pub fall_distance: f64,
    pub owner: Option<[i32; 4]>,
    pub particle: Option<Tag>,
    pub potion_contents: Option<Tag>,
}
pub fn area_effect_cloud_from_nbt(tag: &Tag) -> Option<CloudNbt> {
    Some(CloudNbt {
        position: position(tag).unwrap_or(Vec3::ZERO),
        motion: motion(tag),
        rotation: rotation(tag),
        on_ground: flag(tag, "OnGround"),
        fall_distance: float(tag.get("fall_distance")).unwrap_or(0.0),
        owner: uuid_from_tag(tag.get("Owner")),
        particle: tag
            .get("Particle")
            .filter(|p| matches!(p, Tag::Compound(_) | Tag::String(_)))
            .cloned(),
        potion_contents: match tag.get("potion_contents") {
            Some(t @ Tag::Compound(_)) => Some(t.clone()),
            // A bare potion id string is the codec's alternative form; wrap it
            // in the full compound so callers always see `{potion: <id>}`.
            Some(Tag::String(s)) => Some(Tag::compound([("potion", Tag::String(s.clone()))])),
            _ => None,
        },
    })
}

/// `Entity.saveWithoutId` base fields for an entity Horizon keeps only as a
/// compound (a display, interaction or other unsimulated type). The live
/// position, rotation and UUID are written, and the required 1.21.5 defaults
/// for interaction/display entities are filled when the raw compound lacks
/// them.
pub fn other_entity_to_nbt(
    id: &str,
    position: Vec3,
    rotation: [f32; 2],
    uuid: [i32; 4],
    raw: Option<&Tag>,
) -> Tag {
    let motion = raw.map(motion).unwrap_or(Vec3::ZERO);
    let on_ground = raw.is_some_and(|t| flag(t, "OnGround"));
    let fall_distance = raw
        .and_then(|t| float(t.get("fall_distance")))
        .unwrap_or(0.0);
    let base = Base {
        id,
        uuid,
        position,
        motion,
        rotation,
        on_ground,
        fall_distance,
    };
    let mut tag = base.tag(raw);
    // 1.21.5 `Entity.load` reads Fire/Air/Invulnerable/PortalCooldown from the
    // compound and saves those loaded values back; a fresh entity saves
    // Fire:-1s and the Base defaults (300, 0b, 0). Keep the raw tag untouched
    // here so a loaded value passes through and only absent keys take defaults.
    if let Tag::Compound(map) = &mut tag {
        map.insert(
            "Fire".into(),
            raw.and_then(|t| t.get("Fire")).cloned().unwrap_or(Tag::Short(-1)),
        );
        for key in ["Air", "Invulnerable", "PortalCooldown"] {
            if let Some(value) = raw.and_then(|t| t.get(key)) {
                map.insert(key.into(), value.clone());
            }
        }
    }
    apply_other_entity_defaults(id, &mut tag);
    tag
}
/// The defaults 1.21.5 writes for the fields an unsimulated compound does not
/// carry (interaction width/height/response; display transformation fields).
pub fn apply_other_entity_defaults(id: &str, tag: &mut Tag) {
    let short = id.strip_prefix("minecraft:").unwrap_or(id);
    // Display.teleport_duration: `Mth.clamp(getInt("teleport_duration"), 0, 59)`
    // on read, written as an Int at its default too.
    let teleport_duration = number(tag.get("teleport_duration"))
        .unwrap_or(0)
        .clamp(0, 59) as i32;
    let Tag::Compound(map) = tag else {
        return;
    };
    match short {
        "interaction" => {
            for (key, value) in [
                ("width", Tag::Float(1.0f32.to_bits())),
                ("height", Tag::Float(1.0f32.to_bits())),
                ("response", Tag::Byte(0)),
            ] {
                map.entry(key.into()).or_insert(value);
            }
        }
        "item_display" | "block_display" | "text_display" => {
            for (key, value) in [
                ("billboard", string("fixed")),
                ("width", Tag::Float(0.0f32.to_bits())),
                ("height", Tag::Float(0.0f32.to_bits())),
                ("view_range", Tag::Float(1.0f32.to_bits())),
                ("shadow_radius", Tag::Float(0.0f32.to_bits())),
                ("shadow_strength", Tag::Float(1.0f32.to_bits())),
                ("glow_color_override", Tag::Int(-1)),
                ("interpolation_duration", Tag::Int(0)),
            ] {
                map.entry(key.into()).or_insert(value);
            }
            map.insert("teleport_duration".into(), Tag::Int(teleport_duration));
            // Display transformation: the identity when the raw compound had none.
            map.entry("transformation".into()).or_insert_with(|| {
                Tag::compound([
                    ("left_rotation", floats(&[0.0_f32, 0.0, 0.0, 1.0])),
                    ("right_rotation", floats(&[0.0_f32, 0.0, 0.0, 1.0])),
                    ("scale", floats(&[1.0_f32, 1.0, 1.0])),
                    ("translation", floats(&[0.0_f32, 0.0, 0.0])),
                ])
            });
            match short {
                "item_display" => {
                    map.entry("item_display".into())
                        .or_insert_with(|| string("none"));
                }
                "block_display" => {
                    map.entry("block_state".into()).or_insert_with(|| {
                        Tag::compound([("Name", string("minecraft:air"))])
                    });
                }
                "text_display" => {
                    map.entry("alignment".into())
                        .or_insert_with(|| string("center"));
                    for (key, value) in [
                        ("text", Tag::String("".into())),
                        ("line_width", Tag::Int(200)),
                        ("background", Tag::Int(0x4000_0000)),
                        ("text_opacity", Tag::Byte(-1)),
                        ("default_background", Tag::Byte(0)),
                        ("shadow", Tag::Byte(0)),
                        ("see_through", Tag::Byte(0)),
                    ] {
                        map.entry(key.into()).or_insert(value);
                    }
                }
                _ => {}
            }
            // Display.Brightness is nullable and written only when set; a raw
            // `brightness` keeps passing through untouched.
        }
        _ => {}
    }
}

#[cfg(test)]
mod eye_of_ender_nbt_tests {
    use super::*;

    #[test]
    fn an_eye_of_ender_round_trips_its_flight() {
        let position = Vec3::new(1.25, 70.5, -3.5);
        let motion = Vec3::new(0.4, 0.1, -0.25);
        let raw = Tag::compound([("CustomName", string("Watcher"))]);
        let tag = eye_of_ender_to_nbt(position, motion, [12.0, -30.0], [1, 2, 3, 4], Some(&raw));
        assert_eq!(kind(&tag).as_deref(), Some("minecraft:eye_of_ender"));
        assert_eq!(text(tag.get("CustomName")).as_deref(), Some("Watcher"));
        assert!(tag.get("Item").is_some());
        let (back, velocity, rotation) = eye_of_ender_from_nbt(&tag).unwrap();
        assert_eq!(back, position);
        assert_eq!(velocity, motion);
        assert_eq!(rotation, [12.0, -30.0]);
        // A compound without Pos cannot become an eye.
        assert!(
            eye_of_ender_from_nbt(&Tag::compound([("Motion", doubles(&[1.0, 0.0, 0.0]))]))
                .is_none()
        );
    }
}

#[cfg(test)]
mod cushion_tests {
    use super::*;

    #[test]
    fn cushion_save_preserves_color_anchor_rotation_and_unknown_data() {
        let cushion = Cushion {
            id: 7,
            position: Vec3::new(-1.5, 64.5, 3.5),
            pos: [-2, 64, 3],
            yaw: 270.0,
            color: 14,
            check_interval: 55,
        };
        let raw = Tag::compound([("CustomName", string("Seat"))]);
        let tag = cushion_to_nbt(&cushion, [1, 2, 3, 4], Some(&raw));
        assert_eq!(text(tag.get("CustomName")).as_deref(), Some("Seat"));
        let loaded = cushion_from_nbt(&tag, 8).unwrap();
        assert_eq!(loaded.id, 8);
        assert_eq!(loaded.position, cushion.position);
        assert_eq!(loaded.pos, cushion.pos);
        assert_eq!(loaded.yaw, cushion.yaw);
        assert_eq!(loaded.color_name(), "red");
        assert_eq!(loaded.check_interval, 0);
        assert_eq!(loaded.bounds(), cushion.bounds());
    }
}
/// `HangingEntity`'s `Direction.toYRot` for an item frame's 3D `Facing`:
/// north 180, south 0, west 90, east 270; DOWN and UP keep 0.
fn hanging_yaw(facing: u8) -> f32 {
    match facing {
        2 => 180.0,
        3 => 0.0,
        4 => 90.0,
        5 => 270.0,
        _ => 0.0,
    }
}
/// ItemFrame.addAdditionalSaveData.
pub fn item_frame_to_nbt(f: &ItemFrame, uuid: [i32; 4], raw: Option<&Tag>) -> Tag {
    let (lo, hi) = f.bounds();
    let base = Base {
        id: f.kind(),
        uuid,
        position: Vec3::new(
            (lo[0] + hi[0]) / 2.0,
            (lo[1] + hi[1]) / 2.0,
            (lo[2] + hi[2]) / 2.0,
        ),
        motion: Vec3::ZERO,
        rotation: [hanging_yaw(f.facing), 0.0],
        on_ground: false,
        fall_distance: 0.0,
    };
    let mut tag = base.tag(raw);
    // `Entity.saveWithoutId`: `CustomName` before the frame's own fields.
    if let Some(name) = &f.custom_name {
        put(&mut tag, "CustomName", name.clone());
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"CustomName".into());
    }
    put(&mut tag, "Facing", Tag::Byte(f.facing as i8));
    put(&mut tag, "block_pos", Tag::IntArray(f.pos.to_vec()));
    put(&mut tag, "ItemRotation", Tag::Byte(f.rotation as i8));
    put(
        &mut tag,
        "ItemDropChance",
        Tag::Float(f.drop_chance.to_bits()),
    );
    put(&mut tag, "Invisible", Tag::Byte(i8::from(f.invisible)));
    put(&mut tag, "Fixed", Tag::Byte(i8::from(f.fixed)));
    if let Tag::Compound(map) = &mut tag {
        map.remove(&horizon_world::nbt::JavaString::from("Item"));
    }
    if let Some(item) = &f.item {
        // An item frame holds a single item; vanilla copies it with count 1.
        let mut item = item.clone();
        item.count = 1;
        put(&mut tag, "Item", item_to_nbt(&item));
    }
    tag
}
pub fn item_frame_from_nbt(tag: &Tag, id: u32) -> Option<ItemFrame> {
    let pos = attached_block_pos(tag);
    // `ItemFrame.addAdditionalSaveData`: `Facing` is
    // `Direction.LEGACY_ID_CODEC` (`Codec.BYTE` then
    // `Direction.from3DDataValue`: `abs(b % 6)`), DOWN (0) when missing.
    let b = number(tag.get("Facing")).unwrap_or(0) as i8 as i32;
    let facing = (b % 6).abs() as u8;
    Some(ItemFrame {
        id,
        pos,
        facing,
        glow: kind(tag).as_deref() == Some("minecraft:glow_item_frame"),
        item: tag.get("Item").and_then(item_from_nbt).map(|mut stack| {
            stack.count = 1;
            stack
        }),
        rotation: (number(tag.get("ItemRotation")).unwrap_or(0) & 7) as u8,
        drop_chance: float(tag.get("ItemDropChance")).map_or(1.0, |v| v as f32),
        fixed: flag(tag, "Fixed"),
        invisible: flag(tag, "Invisible"),
        check_interval: 0,
        custom_name: tag.get("CustomName").cloned(),
    })
}
/// ArmorStand.addAdditionalSaveData with LivingEntity's `equipment`.
pub fn armor_stand_to_nbt(a: &ArmorStand, uuid: [i32; 4], raw: Option<&Tag>) -> Tag {
    let base = Base {
        id: "minecraft:armor_stand",
        uuid,
        position: a.position,
        motion: a.velocity,
        rotation: [a.yaw, a.pitch],
        on_ground: a.on_ground,
        fall_distance: 0.0,
    };
    let mut tag = base.tag(raw);
    let equipment: Vec<(&str, Tag)> = ArmorStand::SLOTS
        .iter()
        .zip(&a.equipment)
        .filter_map(|(slot, stack)| Some((*slot, item_to_nbt(stack.as_ref()?))))
        .collect();
    // `equipment` is saved only when something is worn, `Marker` only when set.
    if equipment.is_empty() {
        if let Tag::Compound(map) = &mut tag {
            map.remove(&"equipment".into());
        }
    } else {
        put(&mut tag, "equipment", Tag::compound(equipment));
    }
    put(&mut tag, "DisabledSlots", Tag::Int(a.disabled_slots));
    for (key, value) in [
        ("Small", a.small),
        ("ShowArms", a.show_arms),
        ("NoBasePlate", a.no_base_plate),
        ("Invisible", a.invisible),
    ] {
        put(&mut tag, key, Tag::Byte(i8::from(value)));
    }
    if a.marker {
        put(&mut tag, "Marker", Tag::Byte(1));
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"Marker".into());
    }
    // Entity.saveWithoutId writes NoGravity only when set.
    if a.no_gravity {
        put(&mut tag, "NoGravity", Tag::Byte(1));
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"NoGravity".into());
    }
    if a.name_visible {
        put(&mut tag, "CustomNameVisible", Tag::Byte(1));
    } else if let Tag::Compound(map) = &mut tag {
        map.remove(&"CustomNameVisible".into());
    }
    // A name from the save keeps its own shape unless it changed; an unset
    // name clears a stale raw CustomName.
    match &a.custom_name {
        Some(name) if !tag.get("CustomName").is_some_and(|t| name_text(t) == *name) => {
            put(
                &mut tag,
                "CustomName",
                crate::scoreboard::json_to_tag(&name.component()),
            );
        }
        Some(_) => {}
        None => {
            if let Tag::Compound(map) = &mut tag {
                map.remove(&"CustomName".into());
            }
        }
    }
    put(&mut tag, "Health", Tag::Float(a.health.to_bits()));
    put(&mut tag, "Fire", Tag::Short(a.fire_ticks as i16));
    // ArmorStand.addAdditionalSaveData: the `Pose` parts that are not default.
    let pose: Vec<(&str, Tag)> = ArmorStand::POSE_KEYS
        .into_iter()
        .zip(a.pose)
        .zip(ArmorStand::DEFAULT_POSE)
        .filter(|((_, rotation), default)| rotation != default)
        .map(|((key, rotation), _)| (key, floats(&rotation)))
        .collect();
    put(&mut tag, "Pose", Tag::compound(pose));
    // LivingEntity.addAdditionalSaveData and ArmorStand's own fields.
    if let Tag::Compound(map) = &mut tag {
        let hurt_by_timestamp = raw
            .and_then(|t| number(t.get("HurtByTimestamp")))
            .unwrap_or(0) as i32;
        for (key, value) in [
            ("HurtTime", Tag::Short(0)),
            ("DeathTime", Tag::Short(0)),
            ("HurtByTimestamp", Tag::Int(hurt_by_timestamp)),
            ("AbsorptionAmount", Tag::Float(0)),
            ("FallFlying", Tag::Byte(0)),
        ] {
            map.insert(key.into(), value);
        }
        map.remove(&"current_impulse_context_reset_grace_time".into());
        // AttributeMap.pack: the movement_speed instance the stand's first
        // tick makes (removeFrost), at the registry default.
        map.entry("attributes".into()).or_insert_with(|| {
            Tag::List(if a.speed_instance {
                vec![Tag::compound([
                    ("id", string(SPEED_ATTRIBUTE)),
                    ("base", Tag::Double(0.7f64.to_bits())),
                ])]
            } else {
                Vec::new()
            })
        });
        map.entry("Brain".into())
            .or_insert_with(|| Tag::compound([("memories", Tag::Compound(Compound::new()))]));
        map.entry("DisabledSlots".into()).or_insert(Tag::Int(0));
        map.entry("Pose".into())
            .or_insert_with(|| Tag::Compound(Compound::new()));
    }
    tag
}
/// The attribute every living entity's first tick makes (`removeFrost`).
const SPEED_ATTRIBUTE: &str = "minecraft:movement_speed";
pub fn armor_stand_from_nbt(tag: &Tag, id: u32) -> Option<ArmorStand> {
    let [yaw, pitch] = rotation(tag);
    let mut a = ArmorStand::new(id, position(tag)?, yaw);
    a.pitch = pitch;
    // AttributeMap.load makes an instance for each saved attribute.
    a.speed_instance = matches!(tag.get("attributes"), Some(Tag::List(list))
        if list.iter().any(|attr| text(attr.get("id")).as_deref() == Some(SPEED_ATTRIBUTE)));
    a.velocity = motion(tag);
    a.health = float(tag.get("Health")).unwrap_or(20.0) as f32;
    a.fire_ticks = number(tag.get("Fire")).unwrap_or(0) as i32;
    a.custom_name = tag.get("CustomName").map(name_text);
    a.name_visible = flag(tag, "CustomNameVisible");
    if let Some(eq) = tag.get("equipment") {
        for (i, slot) in ArmorStand::SLOTS.iter().enumerate() {
            a.equipment[i] = eq.get(slot).and_then(item_from_nbt);
        }
    }
    a.small = flag(tag, "Small");
    a.show_arms = flag(tag, "ShowArms");
    a.disabled_slots = number(tag.get("DisabledSlots")).unwrap_or(0) as i32;
    a.no_base_plate = flag(tag, "NoBasePlate");
    a.invisible = flag(tag, "Invisible");
    a.marker = flag(tag, "Marker");
    a.no_gravity = flag(tag, "NoGravity");
    a.on_ground = flag(tag, "OnGround");
    // ArmorStand.readAdditionalSaveData: each part of `Pose` that is a list of
    // three numbers, the others staying at their defaults.
    if let Some(pose) = tag.get("Pose") {
        for (rotation, key) in a.pose.iter_mut().zip(ArmorStand::POSE_KEYS) {
            if let Some(Tag::List(values)) = pose.get(key)
                && values.len() == 3
            {
                for (r, v) in rotation.iter_mut().zip(values) {
                    *r = float(Some(v)).unwrap_or(0.0) as f32;
                }
            }
        }
    }
    Some(a)
}
/// A boat entity (`minecraft:<wood>_boat`, `minecraft:bamboo_chest_raft`...):
/// chest boats keep their slots in `Items` (`ContainerHelper.saveAllItems`).
pub fn boat_to_nbt(
    id: &str,
    position: Vec3,
    motion: Vec3,
    rotation: [f32; 2],
    uuid: [i32; 4],
    raw: Option<&Tag>,
    items: Option<&[Option<crate::items::ItemStack>]>,
) -> Tag {
    let mut tag = Base {
        id,
        uuid,
        position,
        motion,
        rotation,
        on_ground: false,
        fall_distance: 0.0,
    }
    .tag(raw);
    if let Tag::Compound(map) = &mut tag {
        match items {
            Some(items) => {
                map.insert("Items".into(), crate::save::encode_items(items));
            }
            // 1.21.5 saves `Items` only for a chest boat.
            None => {
                map.remove(&"Items".into());
            }
        }
    }
    tag
}
/// A vehicle's base entity tag (boats and minecarts).
pub fn vehicle_to_nbt(
    id: &str,
    position: Vec3,
    motion: Vec3,
    rotation: [f32; 2],
    uuid: [i32; 4],
    raw: Option<&Tag>,
) -> Tag {
    Base {
        id,
        uuid,
        position,
        motion,
        rotation,
        on_ground: false,
        fall_distance: 0.0,
    }
    .tag(raw)
}
pub fn boat_from_nbt(tag: &Tag) -> Option<(Vec3, Vec3, f32)> {
    Some((position(tag)?, motion(tag), rotation(tag)[0]))
}

/// `VillagerData`: type, profession and level.
fn villager_data(m: &Mob) -> Tag {
    use crate::mobs::render::{PROFESSIONS, VILLAGER_TYPES};
    Tag::compound([
        (
            "type",
            string(&format!(
                "minecraft:{}",
                VILLAGER_TYPES[m.extra.variant as usize % VILLAGER_TYPES.len()]
            )),
        ),
        (
            "profession",
            string(&format!(
                "minecraft:{}",
                PROFESSIONS[m.extra.variant2 as usize % PROFESSIONS.len()]
            )),
        ),
        ("level", Tag::Int(i32::from(m.extra.variant3.max(1)))),
    ])
}
/// `AbstractVillager` "Offers" (`MerchantOffers.CODEC`): written only when
/// the offers are made (not null); a null offers leaves no key, so the
/// offers a loaded villager carried are not resurrected after its
/// profession changed them away.
fn put_offers(map: &mut Compound, m: &Mob) {
    match m.extra.trade.as_ref().filter(|t| !t.unset) {
        Some(t) => {
            map.insert("Offers".into(), offers_to_nbt(&t.offers));
        }
        None => {
            map.remove(&"Offers".into());
        }
    }
}
/// `ItemCost.CODEC`: id, count (always written) and the exact components.
fn item_cost_to_nbt(stack: &crate::items::ItemStack) -> Tag {
    let mut tag = item_to_nbt(stack);
    if let Tag::Compound(c) = &mut tag
        && !c.contains_key(&"count".into())
    {
        c.insert("count".into(), Tag::Int(stack.count as i32));
    }
    tag
}
/// `MerchantOffers.CODEC`: `{Recipes: [...]}`, each offer without the
/// fields at their defaults.
pub fn offers_to_nbt(offers: &[crate::merchant::MerchantOffer]) -> Tag {
    let recipes = offers
        .iter()
        .map(|o| {
            let mut entries = vec![
                ("buy", item_cost_to_nbt(&o.base_cost_a.stack)),
                ("sell", item_to_nbt(&o.result)),
            ];
            // `MerchantOffer.CODEC` omits fields at their defaults.
            if o.uses != 0 {
                entries.push(("uses", Tag::Int(o.uses)));
            }
            if o.max_uses != 4 {
                entries.push(("maxUses", Tag::Int(o.max_uses)));
            }
            if o.price_multiplier != 0.0 {
                entries.push(("priceMultiplier", Tag::Float(o.price_multiplier.to_bits())));
            }
            if o.xp != 1 {
                entries.push(("xp", Tag::Int(o.xp)));
            }
            if !o.reward_exp {
                entries.push(("rewardExp", Tag::Byte(0)));
            }
            if o.special_price_diff != 0 {
                entries.push(("specialPrice", Tag::Int(o.special_price_diff)));
            }
            if o.demand != 0 {
                entries.push(("demand", Tag::Int(o.demand)));
            }
            if let Some(b) = &o.cost_b {
                entries.push(("buyB", item_cost_to_nbt(&b.stack)));
            }
            Tag::compound(entries)
        })
        .collect::<Vec<_>>();
    // An empty list is the field's default: left out.
    if recipes.is_empty() {
        return Tag::Compound(Compound::new());
    }
    Tag::compound([("Recipes", Tag::List(recipes))])
}
/// The offers of a `MerchantOffers.CODEC` tag, or `None` for null offers.
/// `MerchantOffers.CODEC` is a list codec of record codecs inside an
/// `optionalFieldOf("Recipes", [])`: DFU's list decoder always partials the
/// recipes that decoded, so one recipe without its required `buy`/`sell`
/// is dropped and the surviving recipes (possibly none) are the offers —
/// a present list never reads as null. An absent or non-list `Recipes` is
/// the field's default empty list; only a non-compound offers tag reads as
/// absent (null offers). The other fields are lenient optionals in vanilla
/// and keep their defaults when unreadable or absent, `buyB` included.
pub fn offers_from_nbt(tag: &Tag) -> Option<Vec<crate::merchant::MerchantOffer>> {
    use crate::merchant::{ItemCost, MerchantOffer};
    if !matches!(tag, Tag::Compound(_)) {
        return None;
    }
    let Some(recipes) = tag.get("Recipes") else {
        return Some(Vec::new());
    };
    let Tag::List(recipes) = recipes else {
        return Some(Vec::new());
    };
    Some(
        recipes
            .iter()
            .filter_map(|r| {
                let cost = |key| {
                    r.get(key)
                        .and_then(item_from_nbt)
                        .map(|stack| ItemCost { stack })
                };
                Some(MerchantOffer {
                    base_cost_a: cost("buy")?,
                    cost_b: cost("buyB"),
                    result: r.get("sell").and_then(item_from_nbt)?,
                    uses: number(r.get("uses")).unwrap_or(0) as i32,
                    max_uses: number(r.get("maxUses")).unwrap_or(4) as i32,
                    reward_exp: number(r.get("rewardExp")).unwrap_or(1) != 0,
                    special_price_diff: number(r.get("specialPrice")).unwrap_or(0) as i32,
                    demand: number(r.get("demand")).unwrap_or(0) as i32,
                    price_multiplier: float(r.get("priceMultiplier")).unwrap_or(0.0) as f32,
                    xp: number(r.get("xp")).unwrap_or(1) as i32,
                })
            })
            .collect(),
    )
}
/// The villager brain's `job_site`, `home` and `meeting_point` memories.
fn put_memories(map: &mut Compound, m: &Mob) {
    let mut memories: Vec<(&str, Tag)> = [
        ("minecraft:job_site", m.extra.home),
        ("minecraft:home", m.extra.bed),
        ("minecraft:meeting_point", m.extra.meeting),
    ]
    .into_iter()
    .enumerate()
    .filter_map(|(i, (key, p))| {
        // `GlobalPos.CODEC`: the dimension the memory was loaded with.
        let dimension = m.ai.villager_memory_dimensions[i].unwrap_or("minecraft:overworld");
        let pos = Tag::compound([
            ("dimension", string(dimension)),
            ("pos", Tag::IntArray(p?.to_vec())),
        ]);
        Some((key, Tag::compound([("value", pos)])))
    })
    .collect();
    crate::mobs::villager::write_memories(m, &mut memories);
    map.insert(
        "Brain".into(),
        Tag::compound([("memories", Tag::compound(memories))]),
    );
}
fn read_villager(m: &mut Mob, tag: &Tag) {
    use crate::{
        merchant::Trader,
        mobs::render::{PROFESSIONS, VILLAGER_TYPES},
    };
    if let Some(data) = tag.get("VillagerData") {
        let name = |key| text(data.get(key)).map(|s| s.trim_start_matches("minecraft:").to_owned());
        if let Some(t) = name("type").and_then(|t| VILLAGER_TYPES.iter().position(|v| *v == t)) {
            m.extra.variant = t as u8;
        }
        m.extra.variant2 = name("profession")
            .and_then(|p| PROFESSIONS.iter().position(|v| *v == p))
            .unwrap_or(0) as u8;
        m.extra.variant3 = number(data.get("level")).unwrap_or(1).clamp(1, 5) as u8;
    }
    // `GlobalPos.CODEC` memories: the dimension rides with the position.
    let memory_keys = [
        "minecraft:job_site",
        "minecraft:home",
        "minecraft:meeting_point",
    ];
    let mut positions: [Option<[i32; 3]>; 3] = [None; 3];
    let mut dimensions: [Option<&'static str>; 3] = [None; 3];
    for (i, key) in memory_keys.iter().enumerate() {
        let value = tag
            .get("Brain")
            .and_then(|b| b.get("memories"))
            .and_then(|b| b.get(key))
            .and_then(|j| j.get("value"));
        positions[i] = value.and_then(|v| match v.get("pos") {
            Some(Tag::IntArray(a)) if a.len() == 3 => Some([a[0], a[1], a[2]]),
            _ => None,
        });
        if let Some(dimension) = text(value.and_then(|v| v.get("dimension"))) {
            dimensions[i] = Some(crate::mobs::allay::dimension_id(&dimension));
        }
    }
    m.extra.home = positions[0];
    m.extra.bed = positions[1];
    m.extra.meeting = positions[2];
    m.ai.villager_memory_dimensions = dimensions;
    if m.species() == crate::mobs::Species::Villager {
        crate::mobs::villager::read_nbt(m, tag);
    }
    if m.species() == crate::mobs::Species::WanderingTrader {
        // WanderingTrader.readAdditionalSaveData: both default to idle.
        m.extra.ints[5] = number(tag.get("DespawnDelay")).unwrap_or(0) as i32;
        m.extra.point = match tag.get("wander_target") {
            Some(Tag::IntArray(a)) if a.len() == 3 => {
                Some([f64::from(a[0]), f64::from(a[1]), f64::from(a[2])])
            }
            _ => None,
        };
    }
    // `AbstractVillager.readAdditionalSaveData` reads the offers (null when
    // the field is absent or does not decode), and `Villager` reads `Xp`,
    // `LastRestock` and `RestocksToday` unconditionally: a save carrying
    // only `RestocksToday` still counts its restocks for the day.
    let offers = tag.get("Offers").and_then(offers_from_nbt);
    let xp = number(tag.get("Xp")).unwrap_or(0) as i32;
    if offers.is_none()
        && tag.get("Offers").is_none()
        && xp == 0
        && tag.get("LastRestock").is_none()
        && tag.get("RestocksToday").is_none()
    {
        return;
    }
    m.extra.trade = Some(Box::new(Trader {
        unset: offers.is_none(),
        xp,
        offers: offers.unwrap_or_default(),
        last_restock: number(tag.get("LastRestock")).unwrap_or(0),
        restocks_today: number(tag.get("RestocksToday")).unwrap_or(0) as i32,
        check_day: 0,
        update_merchant_timer: 0,
        increase_profession_level_on_update: false,
    }));
}

#[cfg(test)]
mod tnt_power_tests {
    use super::*;

    /// `PrimedTnt.readAdditionalSaveData`: `explosion_power` defaults to 4 and
    /// is clamped to 0..128 both ways, so a summoned `explosion_power:200` is
    /// 128 and one that is absent is ordinary TNT.
    #[test]
    fn explosion_power_is_read_clamped_and_defaulted() {
        let with = |power: Option<f32>| {
            let mut map = std::collections::BTreeMap::new();
            if let Some(p) = power {
                map.insert("explosion_power".into(), Tag::Float(p.to_bits()));
            }
            Tag::Compound(map)
        };
        assert_eq!(tnt_power(&with(None)), 4.0);
        assert_eq!(tnt_power(&with(Some(10.0))), 10.0);
        assert_eq!(tnt_power(&with(Some(200.0))), 128.0);
        assert_eq!(tnt_power(&with(Some(-3.0))), 0.0);
        // And it round-trips through the save, which writes it only when it is
        // not the default.
        let saved = tnt_to_nbt(
            Vec3::ZERO,
            Vec3::ZERO,
            false,
            20,
            10.0,
            string("minecraft:tnt"),
            [0.0, 0.0],
            [1, 2, 3, 4],
            None,
        );
        assert_eq!(tnt_power(&saved), 10.0);
        let plain = tnt_to_nbt(
            Vec3::ZERO,
            Vec3::ZERO,
            false,
            20,
            4.0,
            string("minecraft:tnt"),
            [0.0, 0.0],
            [1, 2, 3, 4],
            None,
        );
        assert!(plain.get("explosion_power").is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::ItemStack;

    #[test]
    fn cubes_omit_supplied_age_and_pigs_keep_modeled_age() {
        use crate::mobs::Species;
        for (species, id) in [
            (Species::Slime, "minecraft:slime"),
            (Species::MagmaCube, "minecraft:magma_cube"),
            (Species::Pig, "minecraft:pig"),
        ] {
            let mut kind = crate::mobs::sensor_scan_tests::kind();
            let ty = Arc::make_mut(&mut kind);
            ty.species = species;
            ty.id = id.into();
            let mut mob = Mob::new(1, kind, Vec3::ZERO, 0.0);
            mob.extra.age = -37;
            let expected = (species == Species::Pig).then_some(Tag::Int(-37));
            for age in [None, Some(0), Some(-24000), Some(37)] {
                let mut raw = Tag::compound([("h228_control", Tag::Int(42))]);
                if let Some(age) = age
                    && let Tag::Compound(map) = &mut raw
                {
                    map.insert("Age".into(), Tag::Int(age));
                }
                let saved = mob_to_nbt(&mob, [0; 4], Some(&raw), None);
                assert_eq!(saved.get("Age"), expected.as_ref(), "{species:?}, {age:?}");
                assert_eq!(saved.get("h228_control"), Some(&Tag::Int(42)));
            }
            let saved = mob_to_nbt(&mob, [0; 4], None, None);
            assert_eq!(
                saved.get("Age"),
                expected.as_ref(),
                "{species:?}, no raw tag"
            );
        }
    }

    #[test]
    fn ageable_mobs_save_age_and_forced_age_without_age_locked() {
        use crate::mobs::Species;
        for (id, species) in [
            ("minecraft:zombie_nautilus", Species::ZombieNautilus),
            ("minecraft:nautilus", Species::Nautilus),
        ] {
            let mut kind = crate::mobs::sensor_scan_tests::kind();
            let def = Arc::make_mut(&mut kind);
            def.id = id.into();
            def.species = species;
            let mut mob = Mob::new(1, kind, Vec3::ZERO, 0.0);
            mob.extra.age = -123;
            mob.extra.forced_age = 19;
            mob.extra.age_locked = true;
            let raw = Tag::compound([
                ("Age", Tag::Int(37)),
                ("ForcedAge", Tag::Int(99)),
                ("AgeLocked", Tag::Byte(0)),
                ("audit:unrelated", Tag::Int(7)),
            ]);
            for base in [None, Some(&raw)] {
                let saved = mob_to_nbt(&mob, [0; 4], base, None);
                assert_eq!(saved.get("Age"), Some(&Tag::Int(-123)), "{id}");
                assert_eq!(saved.get("ForcedAge"), Some(&Tag::Int(19)), "{id}");
                assert!(saved.get("AgeLocked").is_none(), "{id}: 26.3-only key");
                if base.is_some() {
                    assert_eq!(saved.get("audit:unrelated"), Some(&Tag::Int(7)));
                }
            }
        }
    }

    #[test]
    fn a_vindicators_johnny_flag_round_trips_through_nbt() {
        use crate::mobs::Species;
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let ty = Arc::make_mut(&mut kind);
        ty.id = "minecraft:vindicator".into();
        ty.species = Species::Vindicator;
        let types: HashMap<String, Arc<MobType>> =
            [("minecraft:vindicator".into(), kind.clone())].into();
        let mut mob = Mob::new(1, kind, Vec3::ZERO, 0.0);
        mob.extra.johnny = true;
        let saved = mob_to_nbt(&mob, [0; 4], None, None);
        assert_eq!(saved.get("Johnny"), Some(&Tag::Byte(1)));
        let back = mob_from_nbt(&saved, &types, 2, None).unwrap();
        assert!(back.extra.johnny);
        mob.extra.johnny = false;
        let plain = mob_to_nbt(&mob, [0; 4], None, None);
        assert!(plain.get("Johnny").is_none());
        let back = mob_from_nbt(&plain, &types, 3, None).unwrap();
        assert!(!back.extra.johnny);
    }

    /// A mount keeps its body armour and a helmet (say
    /// `/item replace entity <horse> armor.head with minecraft:iron_helmet`)
    /// in their own slots through a save: vanilla holds both (`equipment.body`
    /// and `equipment.head`), one in each.
    #[test]
    fn a_horses_save_keeps_a_helmet_and_its_body_armour_apart() {
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let ty = Arc::make_mut(&mut kind);
        ty.id = "minecraft:horse".into();
        ty.species = crate::mobs::Species::Horse;
        let types = [("minecraft:horse".into(), kind)].into();
        let raw = Tag::compound([
            ("id", string("minecraft:horse")),
            ("Pos", doubles(&[4.5, 220.0, 4.5])),
            ("Tame", Tag::Byte(1)),
            (
                "equipment",
                Tag::compound([
                    (
                        "body",
                        Tag::compound([
                            ("id", string("minecraft:diamond_horse_armor")),
                            ("count", Tag::Int(1)),
                        ]),
                    ),
                    (
                        "head",
                        Tag::compound([
                            ("id", string("minecraft:iron_helmet")),
                            ("count", Tag::Int(1)),
                        ]),
                    ),
                ]),
            ),
        ]);
        let m = mob_from_nbt(&raw, &types, 1, None).unwrap();
        assert_eq!(
            m.extra.body.as_deref(),
            Some("minecraft:diamond_horse_armor")
        );
        assert_eq!(m.extra.head.as_deref(), Some("minecraft:iron_helmet"));
        let saved = mob_to_nbt(&m, [0; 4], Some(&raw), None);
        let eq = saved.get("equipment").unwrap();
        let id = |key: &str| {
            eq.get(key)
                .and_then(|i| text(i.get("id")))
                .unwrap_or_default()
        };
        assert_eq!(id("body"), "minecraft:diamond_horse_armor");
        assert_eq!(id("head"), "minecraft:iron_helmet");
    }

    /// A wolf loads its armor (`equipment.body`) into the body slot with the
    /// durability it lost, and a helmet next to it into the head slot.
    #[test]
    fn a_wolfs_save_keeps_its_armour_and_a_helmet_apart() {
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let ty = Arc::make_mut(&mut kind);
        ty.id = "minecraft:wolf".into();
        ty.species = crate::mobs::Species::Wolf;
        let types = [("minecraft:wolf".into(), kind)].into();
        let armor = Tag::compound([
            ("id", string("minecraft:wolf_armor")),
            ("count", Tag::Int(1)),
            (
                "components",
                Tag::compound([("minecraft:damage", Tag::Int(9))]),
            ),
        ]);
        let raw = Tag::compound([
            ("id", string("minecraft:wolf")),
            ("Pos", doubles(&[4.5, 220.0, 4.5])),
            ("Owner", Tag::IntArray([0; 4].to_vec())),
            (
                "equipment",
                Tag::compound([
                    ("body", armor),
                    (
                        "head",
                        Tag::compound([
                            ("id", string("minecraft:iron_helmet")),
                            ("count", Tag::Int(1)),
                        ]),
                    ),
                ]),
            ),
        ]);
        let m = mob_from_nbt(&raw, &types, 1, None).unwrap();
        assert_eq!(m.extra.body.as_deref(), Some("minecraft:wolf_armor"));
        assert_eq!(m.extra.body_damage, 9);
        assert_eq!(m.extra.head.as_deref(), Some("minecraft:iron_helmet"));
    }

    fn fused_creeper(fuse: Option<i16>) -> (Mob, Tag) {
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let ty = Arc::make_mut(&mut kind);
        ty.id = "minecraft:creeper".into();
        ty.species = crate::mobs::Species::Creeper;
        let types = [("minecraft:creeper".into(), kind)].into();
        let mut tag = Tag::compound([
            ("id", string("minecraft:creeper")),
            ("Pos", doubles(&[4.5, 220.0, 4.5])),
            ("ignited", Tag::Byte(1)),
            ("NoAI", Tag::Byte(1)),
            ("NoGravity", Tag::Byte(1)),
        ]);
        if let (Some(fuse), Tag::Compound(c)) = (fuse, &mut tag) {
            c.insert("Fuse".into(), Tag::Short(fuse));
        }
        (mob_from_nbt(&tag, &types, 1, None).unwrap(), tag)
    }

    #[test]
    fn creeper_fuse_nbt_controls_explosion_tick_and_saves_runtime_value() {
        for (fuse, boundary) in [
            (Some(1), 1),
            (None, 30),
            (Some(40), 40),
            (Some(0), 1),
            (Some(-1), 1),
        ] {
            let (mut mob, raw) = fused_creeper(fuse);
            let mut events = Vec::new();
            for tick in 1..=boundary {
                crate::mobs::hostile::creeper_tick(&mut mob, &mut events);
                assert_eq!(mob.removed, tick == boundary, "Fuse={fuse:?}, tick={tick}");
            }
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(e, crate::mobs::MobEvent::Explode(..)))
                    .count(),
                1
            );
            mob.max_swell = 7;
            let saved = mob_to_nbt(&mob, [0; 4], Some(&raw), None);
            assert_eq!(saved.get("Fuse"), Some(&Tag::Short(7)));
        }
    }

    #[test]
    fn creeper_fall_swell_uses_custom_fuse_without_a_zero_floor() {
        for (fuse, expected) in [(Some(1), -4), (None, 25), (Some(40), 35)] {
            let (mut mob, _) = fused_creeper(fuse);
            mob.cause_fall_damage_from(100.0, 0.0, &mut Vec::new());
            assert_eq!(mob.swell, expected, "Fuse={fuse:?}");
        }
    }

    #[test]
    fn loaded_villager_command_names_follow_profession_and_custom_name() {
        use crate::mobs::Species;
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let def = Arc::make_mut(&mut kind);
        def.id = "minecraft:villager".into();
        def.species = Species::Villager;
        let types = [("minecraft:villager".into(), kind)].into();
        for (profession, key) in [
            ("none", "entity.minecraft.villager.none"),
            ("nitwit", "entity.minecraft.villager.nitwit"),
            ("cleric", "entity.minecraft.villager.cleric"),
            ("farmer", "entity.minecraft.villager.farmer"),
            ("librarian", "entity.minecraft.villager.librarian"),
        ] {
            let data = Tag::compound([
                ("profession", string(&format!("minecraft:{profession}"))),
                ("type", string("minecraft:plains")),
                ("level", Tag::Int(1)),
            ]);
            let mut tag = Tag::compound([
                ("id", string("minecraft:villager")),
                ("Pos", doubles(&[4.5, 220.0, 4.5])),
                ("NoAI", Tag::Byte(1)),
                ("VillagerData", data.clone()),
            ]);
            let mob = mob_from_nbt(&tag, &types, 7, None).unwrap();
            assert_eq!(villager_data(&mob), data);
            assert_eq!(mob.command_name().translation_key(), Some(key));
            put(&mut tag, "CustomName", string("Ada"));
            let named = mob_from_nbt(&tag, &types, 8, None).unwrap();
            assert_eq!(
                named.command_name().component(),
                crate::text::Text::literal("Ada").component()
            );
        }
    }

    #[test]
    fn other_mob_command_names_keep_their_type_and_custom_name() {
        use crate::mobs::Species;
        for (id, species, key) in [
            (
                "minecraft:zombie_villager",
                Species::ZombieVillager,
                "entity.minecraft.zombie_villager",
            ),
            (
                "minecraft:wandering_trader",
                Species::WanderingTrader,
                "entity.minecraft.wandering_trader",
            ),
            ("audit:helper", Species::Pig, "entity.audit.helper"),
        ] {
            let mut kind = crate::mobs::sensor_scan_tests::kind();
            let def = Arc::make_mut(&mut kind);
            def.id = id.into();
            def.species = species;
            let mut mob = Mob::new(1, kind, Vec3::ZERO, 0.0);
            mob.extra.variant2 = 4;
            assert_eq!(mob.command_name().translation_key(), Some(key));
            mob.custom_name = Some("Ada".into());
            assert_eq!(mob.command_name().plain(), "Ada");
        }
    }

    #[test]
    fn mob_loading_accepts_default_namespace_and_preserves_custom_namespaces() {
        let cow = crate::mobs::sensor_scan_tests::kind();
        let types = [
            ("minecraft:cow".into(), cow.clone()),
            ("test:cow".into(), cow),
        ]
        .into();
        let pos = || {
            Tag::List(
                [4.5_f64, 220.0, 6.5]
                    .map(|v| Tag::Double(v.to_bits()))
                    .to_vec(),
            )
        };
        for id in ["cow", ":cow", "minecraft:cow", "test:cow"] {
            let tag = Tag::compound([("id", string(id)), ("Pos", pos()), ("NoAI", Tag::Byte(1))]);
            let mob = mob_from_nbt(&tag, &types, 7, None).expect(id);
            assert_eq!(mob.position, Vec3::new(4.5, 220.0, 6.5));
            assert!(mob.no_ai);
        }
        let unknown = Tag::compound([("id", string("other:cow")), ("Pos", pos())]);
        assert!(mob_from_nbt(&unknown, &types, 8, None).is_none());
    }

    /// #13199/#14805: `readAdditionalSaveData` only clamps a negative `Health`
    /// to 0 (`setHealth`); a body saved dead is loaded and finishes dying.
    #[test]
    fn a_mob_saved_dead_keeps_its_body() {
        let cow = crate::mobs::sensor_scan_tests::kind();
        let types = [("minecraft:cow".into(), cow)].into();
        let pos = Tag::List(
            [4.5_f64, 220.0, 6.5]
                .map(|v| Tag::Double(v.to_bits()))
                .to_vec(),
        );
        for health in [0.0_f32, -3.0] {
            let tag = Tag::compound([
                ("id", string("minecraft:cow")),
                ("Pos", pos.clone()),
                ("Health", Tag::Float(health.to_bits())),
            ]);
            let mob = mob_from_nbt(&tag, &types, 7, None).expect("a dead body loads");
            assert_eq!(mob.health, 0.0);
            assert!(!mob.alive());
        }
    }

    /// A saved rocket and trident come back with their own Life, LifeTime,
    /// flags and position (the keys vanilla's addAdditionalSaveData writes).
    #[test]
    fn rocket_and_trident_round_trip() {
        let item = ItemStack::new("minecraft:firework_rocket", 1);
        let tag = firework_rocket_to_nbt(
            &RocketSave {
                rotation: [25.0, -10.0],
                position: Vec3::new(1.5, 70.0, -3.25),
                motion: Vec3::new(0.0, 0.5, 0.0),
                life: 7,
                lifetime: 31,
                item: &item,
                angled: true,
                owner: None,
                left_owner: false,
                has_been_shot: true,
            },
            [1, 2, 3, 4],
            None,
        );
        let r = firework_rocket_from_nbt(&tag, None).unwrap();
        assert_eq!((r.life, r.lifetime, r.angled), (7, 31, true));
        assert_eq!(r.position, Vec3::new(1.5, 70.0, -3.25));
        assert_eq!(r.rotation, [25.0, -10.0]);
        assert!(r.has_been_shot);
        let trident = ItemStack::new("minecraft:trident", 1);
        let tag = trident_to_nbt(
            &TridentSave {
                position: Vec3::new(2.0, 64.0, 2.0),
                motion: Vec3::new(0.0, -0.25, 0.0),
                yaw: 10.0,
                pitch: 20.0,
                in_ground: true,
                life: 9,
                shake: 3,
                dealt_damage: true,
                pickup: Pickup::CreativeOnly,
                no_gravity: true,
                fire_ticks: 0,
                item: &trident,
            },
            [1, 2, 3, 4],
            None,
        );
        let t = trident_from_nbt(&tag).unwrap();
        // `Entity.saveWithoutId` writes NoGravity only when set.
        assert!(t.no_gravity);
        assert!(matches!(tag.get("NoGravity"), Some(Tag::Byte(1))));
        assert_eq!((t.in_ground, t.life, t.shake), (true, 9, 3));
        assert_eq!((t.dealt_damage, t.pickup), (true, Pickup::CreativeOnly));
        assert_eq!((t.yaw, t.pitch), (10.0, 20.0));
    }

    /// The item, the spawn delay and the fields Horizon doesn't model come
    /// back; a compound without an item is no spawner.
    #[test]
    fn ominous_item_spawner_round_trip() {
        let item = ItemStack {
            item: Arc::from("minecraft:ominous_trial_key"),
            count: 1,
            damage: 0,
            extra: None,
        };
        let raw = Tag::compound([("CustomName", string("kept"))]);
        let at = Vec3::new(10.5, 64.25, -3.5);
        let tag = ominous_item_spawner_to_nbt(&item, at, 97, [1, 2, 3, 4], Some(&raw));
        assert_eq!(
            kind(&tag).as_deref(),
            Some("minecraft:ominous_item_spawner")
        );
        assert_eq!(uuid(&tag), Some([1, 2, 3, 4]));
        assert!(matches!(
            tag.get("spawn_item_after_ticks"),
            Some(Tag::Long(97))
        ));
        assert!(tag.get("CustomName").is_some());
        let (back, pos, after) = ominous_item_spawner_from_nbt(&tag).unwrap();
        assert_eq!(
            (back.item.as_ref(), back.count),
            ("minecraft:ominous_trial_key", 1)
        );
        assert_eq!((pos, after), (at, 97));
        assert!(ominous_item_spawner_from_nbt(&raw).is_none());
        // No item is `ItemStack.EMPTY`, which writes no key back.
        let empty = ominous_item_spawner_to_nbt(
            &crate::items::ItemStack::new("minecraft:air", 1),
            at,
            0,
            [1, 2, 3, 4],
            Some(&tag),
        );
        assert!(empty.get("item").is_none());
        let (back, pos, after) = ominous_item_spawner_from_nbt(&empty).unwrap();
        assert_eq!((back.item.as_ref(), pos, after), ("minecraft:air", at, 0));
    }

    #[test]
    fn armor_stand_names_keep_their_formatting_across_a_save() {
        let tag = Tag::compound([
            (
                "Pos",
                Tag::List(vec![
                    Tag::Double(0.0f64.to_bits()),
                    Tag::Double(64.0f64.to_bits()),
                    Tag::Double(0.0f64.to_bits()),
                ]),
            ),
            ("CustomName", string("§6Hello")),
            ("CustomNameVisible", Tag::Byte(1)),
        ]);
        let a = armor_stand_from_nbt(&tag, 7).unwrap();
        let name = a.custom_name.as_ref().unwrap();
        assert_eq!(name.plain(), "Hello");
        assert!(name.spans[0].style.color.is_some());
        assert!(a.name_visible);
        let saved = armor_stand_to_nbt(&a, [0; 4], Some(&tag));
        let restored = armor_stand_from_nbt(&saved, 7).unwrap();
        assert_eq!(restored.custom_name, a.custom_name);
        assert!(restored.name_visible);
    }

    #[test]
    fn armor_stand_keeps_no_gravity_through_a_save() {
        let tag = Tag::compound([
            ("id", string("minecraft:armor_stand")),
            (
                "Pos",
                Tag::List(vec![
                    Tag::Double(0.0f64.to_bits()),
                    Tag::Double(64.0f64.to_bits()),
                    Tag::Double(0.0f64.to_bits()),
                ]),
            ),
            ("NoGravity", Tag::Byte(1)),
        ]);
        let mut a = armor_stand_from_nbt(&tag, 7).unwrap();
        assert!(a.no_gravity, "summon NBT sets the flag");
        let saved = armor_stand_to_nbt(&a, [0; 4], Some(&tag));
        assert_eq!(saved.get("NoGravity"), Some(&Tag::Byte(1)));
        assert!(armor_stand_from_nbt(&saved, 7).unwrap().no_gravity);
        // `data merge entity @s {NoGravity:0b}` clears it again.
        a.no_gravity = false;
        let cleared = armor_stand_to_nbt(&a, [0; 4], Some(&saved));
        assert!(cleared.get("NoGravity").is_none());
        assert!(!armor_stand_from_nbt(&cleared, 7).unwrap().no_gravity);
    }

    #[test]
    fn falling_block_round_trip_keeps_impact_distance_and_settings() {
        let state = Tag::compound([("Name", string("minecraft:damaged_anvil"))]);
        let position = Vec3::new(3.5, 100.0, -7.5);
        let velocity = Vec3::new(0.0, -1.25, 0.0);
        let damage = crate::falling_block::Damage {
            cancel_drop: true,
            ..crate::falling_block::Damage::anvil()
        };
        let tag = falling_block_to_nbt(
            state.clone(),
            position,
            velocity,
            30,
            false,
            damage,
            19.75,
            [0.0, 0.0],
            [1, 2, 3, 4],
        );
        let (loaded_state, pos, motion, age, distance) = falling_block_from_nbt(&tag).unwrap();
        assert_eq!(loaded_state, state);
        assert_eq!(
            (pos, motion, age, distance),
            (position, velocity, 30, 19.75)
        );
        assert_eq!(falling_block_flags(&tag), (false, false));
        assert_eq!(crate::falling_block::Damage::from_nbt(&tag, true), damage);
        assert_eq!(uuid(&tag), Some([1, 2, 3, 4]));
    }

    #[test]
    fn loaded_item_lifetime_counters_tick_with_signed_sentinels() {
        let root = std::env::var_os("HORIZON_TEST_RESOURCES")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../.local/horizon-client")
                    .join(horizon_core::VANILLA_VERSION)
            });
        if !root.join("movement-properties.nbt").exists() {
            return;
        }
        let assets = crate::assets::Assets::load(&root).unwrap();
        let registry = assets.registry;
        let facts = crate::blocks::BlockFacts::load(&root, registry).unwrap();
        let collision = crate::collisions::load(&root, registry).unwrap();
        let fluids = crate::motion::FluidResources::new(&assets, &facts).unwrap();
        let mut world =
            crate::world::World::new(registry.default_state("minecraft:air").unwrap(), 0);
        world
            .chunks
            .insert((0, 0), Arc::new(crate::chunk::Chunk::empty(0, 0)));
        let tick = |item: &mut ItemEntity| {
            item.tick(
                &world,
                registry,
                &facts,
                &collision,
                false,
                &fluids,
                &[],
                None,
                None,
            )
        };
        let fresh = Tag::compound([
            ("id", string("minecraft:item")),
            ("Pos", doubles(&[4.5, 210.0, 4.5])),
            ("NoGravity", Tag::Byte(1)),
            (
                "Item",
                Tag::compound([("id", string("minecraft:stone")), ("count", Tag::Int(1))]),
            ),
        ]);
        for delay in [32767_i16, -1, 0, 1, 2] {
            for age in [-32768_i16, -1, 0, 5998, 5999, 6000, 32767] {
                let mut item = item_entity_from_nbt(&fresh, 1, 0.0).unwrap();
                for _ in 0..3 {
                    assert!(tick(&mut item));
                }
                assert_eq!(item.age, 3);
                let mut data = item_entity_to_nbt(&item, [0, 0, 0, 1], None);
                put(&mut data, "Age", Tag::Short(age));
                put(&mut data, "PickupDelay", Tag::Short(delay));
                let mut item = item_entity_from_nbt(&data, 1, 0.0).unwrap();
                let mut alive = true;
                for step in 0..=3 {
                    if step > 0 && alive {
                        alive = tick(&mut item);
                    }
                    let expected_age = if age == i16::MIN {
                        i32::from(age)
                    } else {
                        i32::from(age) + step
                    };
                    let expected_alive = step == 0 || expected_age < 6000;
                    assert_eq!(
                        alive, expected_alive,
                        "age={age}, delay={delay}, tick={step}"
                    );
                    if !alive {
                        continue;
                    }
                    let data = item_entity_to_nbt(&item, [0, 0, 0, 1], None);
                    let expected_delay = if delay > 0 && delay != i16::MAX {
                        (i32::from(delay) - step).max(0)
                    } else {
                        i32::from(delay)
                    };
                    assert_eq!(
                        number(data.get("Age")),
                        Some(i64::from(expected_age)),
                        "age={age}, tick={step}"
                    );
                    assert_eq!(
                        number(data.get("PickupDelay")),
                        Some(i64::from(expected_delay)),
                        "age={age}, delay={delay}, tick={step}"
                    );
                }
            }
        }
        let mut legacy = item_entity_from_nbt(&fresh, 1, 0.0).unwrap();
        legacy.pickup_delay = i64::from(u32::MAX);
        assert!(tick(&mut legacy));
        assert_eq!(legacy.pickup_delay, i64::from(u32::MAX));
    }

    #[test]
    fn item_entities_round_trip() {
        let e = ItemEntity {
            rotation: [0.0, 0.0],
            join: Default::default(),
            no_gravity: false,
            health: 2,
            fire_ticks: 73,
            thrower: Some([5, 6, 7, 8]),
            target: None,
            id: 7,
            stack: ItemStack {
                item: Arc::from("minecraft:diamond_pickaxe"),
                count: 1,
                damage: 5,
                extra: None,
            },
            position: Vec3::new(100.5, 64.0, -31.5),
            previous: Vec3::ZERO,
            velocity: Vec3::new(0.0, -0.04, 0.0),
            on_ground: true,
            vertical_collision: false,
            horizontal_collision: false,
            age: 120,
            pickup_delay: 10,
            ticks: 0,
            bob_offset: 0.0,
            needs_sync: false,
            stuck: Vec3::ZERO,
            was_touching_water: false,
        };
        let tag = item_entity_to_nbt(&e, [1, 2, 3, 4], None);
        assert_eq!(kind(&tag).as_deref(), Some("minecraft:item"));
        assert_eq!(uuid(&tag), Some([1, 2, 3, 4]));
        let back = item_entity_from_nbt(&tag, 9, 0.0).unwrap();
        assert_eq!(back.stack.damage, 5);
        assert_eq!((back.health, back.fire_ticks), (2, 73));
        assert_eq!(
            (back.age, back.pickup_delay, back.on_ground),
            (120, 10, true)
        );
        assert_eq!(back.position.x, 100.5);
        assert_eq!(back.thrower, e.thrower);
        let mut cleared = back;
        cleared.thrower = None;
        let cleared = item_entity_to_nbt(&cleared, [1, 2, 3, 4], Some(&tag));
        assert!(cleared.get("Thrower").is_none());
    }
    #[test]
    fn animal_nbt_preserves_signed_integer_in_love_and_defaults_after_removal() {
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let def = Arc::make_mut(&mut kind);
        def.id = "minecraft:pig".into();
        def.species = crate::mobs::Species::Pig;
        let types = [("minecraft:pig".into(), kind)].into();
        for (input, expected) in [
            (Tag::Int(-32769), -32769),
            (Tag::Int(-32768), -32768),
            (Tag::Int(-129), -129),
            (Tag::Int(-128), -128),
            (Tag::Int(-1), -1),
            (Tag::Byte(-1), -1),
            (Tag::Byte(-128), -128),
            (Tag::Int(0), 0),
            (Tag::Int(1), 1),
            (Tag::Int(37), 37),
        ] {
            let raw = Tag::compound([
                ("id", string("minecraft:pig")),
                ("Pos", doubles(&[4.0, 200.0, 4.0])),
                ("NoAI", Tag::Byte(1)),
                ("NoGravity", Tag::Byte(1)),
                ("InLove", input),
            ]);
            let mob = mob_from_nbt(&raw, &types, 1, None).unwrap();
            assert_eq!(mob.extra.in_love, expected);
            // Query snapshots and saves both write the live field as an int,
            // regardless of whether there is an old compound to preserve.
            for old in [None, Some(&raw)] {
                let mut saved = mob_to_nbt(&mob, [0, 0, 0, 1], old, None);
                assert_eq!(saved.get("InLove"), Some(&Tag::Int(expected)));
                if let Tag::Compound(map) = &mut saved {
                    map.remove(&"InLove".into());
                }
                let cleared = mob_from_nbt(&saved, &types, 2, None).unwrap();
                assert_eq!(cleared.extra.in_love, 0);
                let saved = mob_to_nbt(&cleared, [0, 0, 0, 1], Some(&saved), None);
                assert_eq!(saved.get("InLove"), Some(&Tag::Int(0)));
            }
        }
    }

    #[test]
    fn unknown_fields_survive() {
        let raw = Tag::compound([
            ("id", string("minecraft:item")),
            ("CustomName", string("x")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            (
                "Item",
                Tag::compound([("id", string("minecraft:stone")), ("count", Tag::Int(3))]),
            ),
        ]);
        let e = item_entity_from_nbt(&raw, 1, 0.0).unwrap();
        let tag = item_entity_to_nbt(&e, [0; 4], Some(&raw));
        assert_eq!(text(tag.get("CustomName")).as_deref(), Some("x"));
        assert_eq!(number(tag.get("Health")), Some(5));
    }
    #[test]
    fn saved_rotation_is_the_entitys_own() {
        // `/tp <entity> x y z 90 10` sets the entity's yaw and pitch; the save
        // (`/data get ... Rotation`) writes them, not [0, 0].
        let tnt = tnt_to_nbt(
            Vec3::ZERO,
            Vec3::ZERO,
            false,
            20,
            4.0,
            string("minecraft:tnt"),
            [90.0, 10.0],
            [1; 4],
            None,
        );
        assert_eq!(rotation(&tnt), [90.0, 10.0]);
        let mut stand = ArmorStand::new(1, Vec3::ZERO, 0.0);
        stand.yaw = 90.0;
        stand.pitch = 10.0;
        assert_eq!(
            rotation(&armor_stand_to_nbt(&stand, [1; 4], None)),
            [90.0, 10.0]
        );
        let cart = vehicle_to_nbt(
            "minecraft:minecart",
            Vec3::ZERO,
            Vec3::ZERO,
            [90.0, 10.0],
            [1; 4],
            None,
        );
        assert_eq!(rotation(&cart), [90.0, 10.0]);
    }

    #[test]
    fn entities_without_fire_save_zero_and_a_mob_saves_its_speed_instance() {
        // Entity.remainingFireTicks starts at 0; LivingEntity.removeFrost makes
        // the movement_speed instance AttributeMap.pack then saves.
        let orb = ExperienceOrb {
            rotation: [0.0, 0.0],
            join: Default::default(),
            no_gravity: false,
            id: 0,
            position: Vec3::ZERO,
            previous: Vec3::ZERO,
            velocity: Vec3::ZERO,
            value: 1,
            age: 0,
            on_ground: false,
            count: 1,
            ticks: 0,
            health: 5,
        };
        let tag = orb_to_nbt(&orb, [0; 4]);
        assert_eq!(tag.get("Fire"), Some(&Tag::Short(0)));
        // A stand summoned this tick has no instance yet; its first tick makes
        // it, and a save that lists it (`/data merge`, a reload) keeps it.
        let attributes =
            |stand: &ArmorStand| match armor_stand_to_nbt(stand, [0; 4], None).get("attributes") {
                Some(Tag::List(attrs)) => attrs
                    .iter()
                    .map(|a| (text(a.get("id")).unwrap(), a.get("base").cloned()))
                    .collect::<Vec<_>>(),
                other => panic!("attributes: {other:?}"),
            };
        let mut stand = ArmorStand::new(1, Vec3::ZERO, 0.0);
        assert_eq!(attributes(&stand), []);
        stand.speed_instance = true;
        let speed = vec![(
            "minecraft:movement_speed".to_owned(),
            Some(Tag::Double(0.7f64.to_bits())),
        )];
        assert_eq!(attributes(&stand), speed);
        let saved = armor_stand_to_nbt(&stand, [0; 4], None);
        assert_eq!(attributes(&armor_stand_from_nbt(&saved, 1).unwrap()), speed);
    }
    #[test]
    fn trident_saves_1_21_5_defaults_without_left_owner() {
        let trident = ItemStack::new("minecraft:trident", 1);
        let tag = trident_to_nbt(
            &TridentSave {
                position: Vec3::ZERO,
                motion: Vec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
                in_ground: false,
                life: 0,
                shake: 0,
                dealt_damage: false,
                pickup: Pickup::Allowed,
                no_gravity: false,
                fire_ticks: 0,
                item: &trident,
            },
            [0; 4],
            None,
        );
        assert!(tag.get("LeftOwner").is_none());
        assert_eq!(number(tag.get("HasBeenShot")), Some(0));
        assert_eq!(number(tag.get("DealtDamage")), Some(0));
        assert_eq!(float(tag.get("damage")), Some(2.0));
        assert_eq!(number(tag.get("PierceLevel")), Some(0));
        assert_eq!(
            text(tag.get("SoundEvent")).as_deref(),
            Some("minecraft:item.trident.hit_ground")
        );
        assert!(tag.get("Owner").is_none() && tag.get("weapon").is_none());
    }
    #[test]
    fn orbs_keep_their_count() {
        let o = ExperienceOrb {
            rotation: [0.0, 0.0],
            join: Default::default(),
            no_gravity: false,
            id: 0,
            position: Vec3::new(1.0, 2.0, 3.0),
            previous: Vec3::ZERO,
            velocity: Vec3::ZERO,
            value: 7,
            age: 3,
            on_ground: false,
            count: 3,
            ticks: 0,
            health: 5,
        };
        let tag = orb_to_nbt(&o, [0; 4]);
        let back = orbs_from_nbt(&tag);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].value, 7);
        assert_eq!(back[0].count, 3);
    }

    /// `Entity.load` + `Entity.saveWithoutId`: a loaded Fire, Air, Invulnerable
    /// and PortalCooldown pass through (`Base` keeps them from the raw compound);
    /// a raw-less save gets the defaults, and a partially loaded compound keeps
    /// the present keys while filling the absent ones.
    #[test]
    fn loaded_base_entity_fields_are_preserved_and_fresh_defaults_written() {
        let raw = Tag::compound([
            ("id", string("minecraft:item")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            ("Fire", Tag::Short(20)),
            ("Air", Tag::Short(123)),
            ("Invulnerable", Tag::Byte(1)),
            ("PortalCooldown", Tag::Int(42)),
            (
                "Item",
                Tag::compound([("id", string("minecraft:stone")), ("count", Tag::Int(1))]),
            ),
        ]);
        let e = item_entity_from_nbt(&raw, 1, 0.0).unwrap();
        let saved = item_entity_to_nbt(&e, [1, 2, 3, 4], Some(&raw));
        assert_eq!(saved.get("Fire"), Some(&Tag::Short(20)));
        assert_eq!(saved.get("Air"), Some(&Tag::Short(123)));
        assert_eq!(saved.get("Invulnerable"), Some(&Tag::Byte(1)));
        assert_eq!(saved.get("PortalCooldown"), Some(&Tag::Int(42)));

        let cart = vehicle_to_nbt(
            "minecraft:minecart",
            Vec3::ZERO,
            Vec3::ZERO,
            [0.0, 0.0],
            [1, 2, 3, 4],
            None,
        );
        assert_eq!(cart.get("Fire"), Some(&Tag::Short(0)));
        assert_eq!(cart.get("Air"), Some(&Tag::Short(300)));
        assert_eq!(cart.get("Invulnerable"), Some(&Tag::Byte(0)));
        assert_eq!(cart.get("PortalCooldown"), Some(&Tag::Int(0)));

        let partial = Tag::compound([
            ("Invulnerable", Tag::Byte(1)),
            ("PortalCooldown", Tag::Int(9)),
        ]);
        let saved = vehicle_to_nbt(
            "minecraft:minecart",
            Vec3::ZERO,
            Vec3::ZERO,
            [0.0, 0.0],
            [1; 4],
            Some(&partial),
        );
        assert_eq!(saved.get("Fire"), Some(&Tag::Short(0)));
        assert_eq!(saved.get("Air"), Some(&Tag::Short(300)));
        assert_eq!(saved.get("Invulnerable"), Some(&Tag::Byte(1)));
        assert_eq!(saved.get("PortalCooldown"), Some(&Tag::Int(9)));
    }

    /// The loaded builders for orbs and falling blocks pass `raw` through
    /// `Base`: a V0 orb/falling block carrying `Invulnerable:1b` keeps its
    /// loaded base keys, while a fresh save gets the defaults.
    #[test]
    fn loaded_orbs_and_falling_blocks_preserve_base_keys() {
        let orb = ExperienceOrb {
            rotation: [0.0, 0.0],
            join: Default::default(),
            no_gravity: false,
            id: 0,
            position: Vec3::new(1.0, 2.0, 3.0),
            previous: Vec3::ZERO,
            velocity: Vec3::ZERO,
            value: 7,
            age: 3,
            on_ground: false,
            count: 3,
            ticks: 0,
            health: 5,
        };
        let raw = Tag::compound([
            ("id", string("minecraft:experience_orb")),
            ("Pos", doubles(&[1.0, 2.0, 3.0])),
            ("Fire", Tag::Short(5)),
            ("Air", Tag::Short(120)),
            ("Invulnerable", Tag::Byte(1)),
            ("PortalCooldown", Tag::Int(7)),
        ]);
        let saved = orb_to_nbt_loaded(&orb, [1, 2, 3, 4], Some(&raw));
        assert_eq!(saved.get("Fire"), Some(&Tag::Short(5)));
        assert_eq!(saved.get("Air"), Some(&Tag::Short(120)));
        assert_eq!(saved.get("Invulnerable"), Some(&Tag::Byte(1)));
        assert_eq!(saved.get("PortalCooldown"), Some(&Tag::Int(7)));
        assert_eq!(number(saved.get("Value")), Some(7));
        let fresh = orb_to_nbt(&orb, [1, 2, 3, 4]);
        assert_eq!(fresh.get("Fire"), Some(&Tag::Short(0)));
        assert_eq!(fresh.get("Air"), Some(&Tag::Short(300)));
        assert_eq!(fresh.get("Invulnerable"), Some(&Tag::Byte(0)));
        assert_eq!(fresh.get("PortalCooldown"), Some(&Tag::Int(0)));

        let save = FallingBlockSave {
            state: Tag::compound([("Name", string("minecraft:sand"))]),
            position: Vec3::new(1.5, 70.0, -2.5),
            motion: Vec3::new(0.0, -0.5, 0.0),
            rotation: [0.0, 0.0],
            on_ground: false,
            time: 12,
            drop_item: true,
            damage: crate::falling_block::Damage::anvil(),
            fall_distance: 1.5,
            tile_entity_data: None,
            uuid: [1, 2, 3, 4],
        };
        let raw = Tag::compound([
            ("id", string("minecraft:falling_block")),
            ("Fire", Tag::Short(5)),
            ("Air", Tag::Short(120)),
            ("Invulnerable", Tag::Byte(1)),
            ("PortalCooldown", Tag::Int(7)),
        ]);
        let saved = falling_block_to_nbt_full_loaded(&save, Some(&raw));
        assert_eq!(saved.get("Fire"), Some(&Tag::Short(5)));
        assert_eq!(saved.get("Air"), Some(&Tag::Short(120)));
        assert_eq!(saved.get("Invulnerable"), Some(&Tag::Byte(1)));
        assert_eq!(saved.get("PortalCooldown"), Some(&Tag::Int(7)));
        assert_eq!(number(saved.get("Time")), Some(12));
        let fresh = falling_block_to_nbt_full(&save);
        assert_eq!(fresh.get("Fire"), Some(&Tag::Short(0)));
        assert_eq!(fresh.get("Air"), Some(&Tag::Short(300)));
        assert_eq!(fresh.get("Invulnerable"), Some(&Tag::Byte(0)));
        assert_eq!(fresh.get("PortalCooldown"), Some(&Tag::Int(0)));
    }
}

fn write_axolotl_memories(m: &Mob, map: &mut Compound) {
    let brain = map
        .entry("Brain".into())
        .or_insert_with(|| Tag::Compound(Compound::new()));
    if !matches!(brain, Tag::Compound(_)) {
        *brain = Tag::Compound(Compound::new());
    }
    let Tag::Compound(brain) = brain else { return };
    let memories = brain
        .entry("memories".into())
        .or_insert_with(|| Tag::Compound(Compound::new()));
    if !matches!(memories, Tag::Compound(_)) {
        *memories = Tag::Compound(Compound::new());
    }
    let Tag::Compound(memories) = memories else {
        return;
    };
    let mm = m.extra.animal_brain.as_deref().map(|b| &b.mem);
    let hunting = mm.and_then(|mem| {
        let slot = &mem.hunting_cooldown;
        slot.value().map(|value| {
            let mut entry = Tag::compound([("value", Tag::Byte(i8::from(value)))]);
            if slot.ttl() != i64::MAX {
                put(&mut entry, "ttl", Tag::Long(slot.ttl()));
            }
            entry
        })
    });
    // ExpirableValue.codec: integer value and optional finite long TTL.
    let integer_memory = |slot: &crate::mobs::animal_brain::Slot<i32>| {
        slot.value().map(|v| {
            let mut entry = Tag::compound([("value", Tag::Int(v))]);
            if slot.ttl() != i64::MAX {
                put(&mut entry, "ttl", Tag::Long(slot.ttl()));
            }
            entry
        })
    };
    let play_dead = mm.and_then(|m| integer_memory(&m.play_dead_ticks));
    let temptation = mm.and_then(|m| integer_memory(&m.temptation_cooldown_ticks));
    for (key, value) in [
        ("minecraft:has_hunting_cooldown", hunting),
        ("minecraft:play_dead_ticks", play_dead),
        ("minecraft:temptation_cooldown_ticks", temptation),
    ] {
        if let Some(value) = value {
            memories.insert(key.into(), value);
        } else {
            memories.remove(&key.into());
        }
    }
}
/// Saved variants and fish/axolotl bucket flags. Missing variants use a
/// medium salmon or index 0; a missing bucket flag is false.
fn read_variant(m: &mut Mob, tag: &Tag) {
    use crate::mobs::Species as S;
    // AbstractFish/Axolotl.readAdditionalSaveData: false when absent.
    // Tadpole.setFromBucket ignores the input.
    if matches!(
        m.species(),
        S::Cod | S::Salmon | S::Pufferfish | S::TropicalFish | S::Axolotl
    ) {
        m.extra.from_bucket = flag(tag, "FromBucket");
    }
    let int = |key| number(tag.get(key)).unwrap_or(0) as i32;
    match m.species() {
        S::Axolotl | S::Parrot => m.extra.variant = int("Variant").clamp(0, 4) as u8,
        // Rabbit.Variant.LEGACY_CODEC: an unknown id is brown.
        S::Rabbit => {
            m.extra.variant = match int("RabbitType") {
                v @ (0..=5 | 99) => v as u8,
                _ => 0,
            }
        }
        S::Salmon => {
            m.extra.variant = text(tag.get("type"))
                .and_then(|t| SALMON_SIZES.iter().position(|v| *v == t))
                .unwrap_or(1) as u8;
        }
        S::TropicalFish => {
            let packed = int("Variant");
            let (size, index) = (packed & 0xFF, (packed >> 8) & 0xFF);
            // TropicalFish.Pattern.byId: an unknown id is a kob.
            m.extra.variant = if size <= 1 && index < 6 {
                (size * 6 + index) as u8
            } else {
                0
            };
            // TropicalFish.getBaseColor/getPatternColor use DyeColor.byId:
            // read the full byte, then default invalid color ids to white.
            let color = |shift| match (packed >> shift) & 0xFF {
                value @ 0..=15 => value as u8,
                _ => 0,
            };
            m.extra.variant2 = color(16);
            m.extra.variant3 = color(24);
        }
        _ => {}
    }
}
fn restore_axolotl_memories(m: &mut Mob, tag: &Tag) {
    let memories = tag.get("Brain").and_then(|b| b.get("memories"));
    // Initialize/clear the slot without applying the runtime setter's positive-TTL rule to saved data.
    crate::mobs::animal_brain::set_hunting_cooldown(m, 0);
    if let Some(b) = m.extra.animal_brain.as_mut() {
        if let Some(entry) = memories.and_then(|v| v.get("minecraft:has_hunting_cooldown"))
            && let Some(value) = number(entry.get("value"))
        {
            // NbtOps decodes the boolean through getAsByte()!=0; ExpirableValue's optional TTL is lenient.
            let ttl = number(entry.get("ttl")).unwrap_or(i64::MAX);
            b.mem.hunting_cooldown.set_ttl((value as i8) != 0, ttl);
        }
        for (key, slot) in [
            ("minecraft:play_dead_ticks", &mut b.mem.play_dead_ticks),
            (
                "minecraft:temptation_cooldown_ticks",
                &mut b.mem.temptation_cooldown_ticks,
            ),
        ] {
            if let Some(entry) = memories.and_then(|b| b.get(key))
                && let Some(value) = number(entry.get("value"))
            {
                // ExpirableValue.codec's lenient optional TTL defaults to permanent.
                slot.set_ttl(value as i32, number(entry.get("ttl")).unwrap_or(i64::MAX));
            }
        }
    }
}
const AXOLOTL_VARIANTS: [&str; 5] = ["lucy", "wild", "gold", "cyan", "blue"];
/// `Salmon.Variant` names, by id.
const SALMON_SIZES: [&str; 3] = ["small", "medium", "large"];
/// `TropicalFish.Pattern` names in enum order: the six small patterns, then
/// the six large ones (the order of `extra.variant`).
const TROPICAL_PATTERNS: [&str; 12] = [
    "kob",
    "sunstreak",
    "snooper",
    "dasher",
    "brinely",
    "spotty",
    "flopper",
    "stripey",
    "glitter",
    "blockfish",
    "betty",
    "clayfish",
];
/// `Bucketable.saveDefaultDataToBucketTag`, with the age an axolotl and a
/// tadpole add (`saveToBucketTag`).
pub fn bucket_data(m: &Mob) -> Tag {
    let mut data = Tag::compound([("Health", Tag::Float(m.health.to_bits()))]);
    if matches!(
        m.species(),
        crate::mobs::Species::Axolotl | crate::mobs::Species::Tadpole
    ) {
        put(&mut data, "Age", Tag::Int(m.extra.age));
    }
    for (key, on) in [
        ("NoAI", m.no_ai),
        ("Silent", m.silent),
        ("NoGravity", m.no_gravity),
        ("Glowing", m.glowing),
        ("Invulnerable", m.invulnerable_flag),
        ("PersistenceRequired", m.persistent),
    ] {
        if on {
            put(&mut data, key, Tag::Byte(1));
        }
    }
    if let Some(ttl) = crate::mobs::animal_brain::hunting_cooldown(m) {
        put(&mut data, "HuntingCooldown", Tag::Long(ttl));
    }
    data
}
pub fn bucket_components(m: &Mob) -> crate::item_data::StackData {
    let mut data = crate::item_data::StackData {
        custom_name: m
            .custom_name
            .as_ref()
            .map(|name| Tag::String(name.as_str().into())),
        ..Default::default()
    };
    data.set_other("minecraft:bucket_entity_data", Some(bucket_data(m)));
    if m.species() == crate::mobs::Species::Axolotl {
        let variant = AXOLOTL_VARIANTS
            .get(usize::from(m.extra.variant))
            .unwrap_or(&"lucy");
        data.set_other("minecraft:axolotl/variant", Some(string(variant)));
    }
    // Salmon.saveToBucketTag: the size.
    if m.species() == crate::mobs::Species::Salmon {
        let size = SALMON_SIZES
            .get(usize::from(m.extra.variant))
            .unwrap_or(&"medium");
        data.set_other("minecraft:salmon/size", Some(string(size)));
    }
    // TropicalFish.saveToBucketTag: the pattern and both colours.
    if m.species() == crate::mobs::Species::TropicalFish {
        let dye = |i: u8| crate::mobs::render::DYE_NAMES[usize::from(i) & 15];
        let pattern = TROPICAL_PATTERNS
            .get(usize::from(m.extra.variant))
            .unwrap_or(&"kob");
        data.set_other("minecraft:tropical_fish/pattern", Some(string(pattern)));
        data.set_other(
            "minecraft:tropical_fish/base_color",
            Some(string(dye(m.extra.variant2))),
        );
        data.set_other(
            "minecraft:tropical_fish/pattern_color",
            Some(string(dye(m.extra.variant3))),
        );
    }
    data
}
/// `Entity.applyComponentsFromItemStack` → the spawned mob's
/// `applyImplicitComponents`: a bucket's contents (`MobBucketItem.spawn`) and
/// a spawn egg (`PostSpawnProcessor.apply`) both land here. Vanilla applies
/// these after `finalizeSpawn`, so a component wins over the biome variant.
pub fn apply_item_components(m: &mut Mob, stack: &crate::items::ItemStack) {
    let Some(components) = stack.data() else {
        return;
    };
    if let Some(name) = stack.custom_name() {
        m.custom_name = Some(name);
    }
    if let Some(data) = components.other("minecraft:bucket_entity_data") {
        if let Some(v) = number(data.get("Age")) {
            m.extra.age = v as i32;
        }
        // Keep old Horizon buckets readable; the modern component below takes precedence.
        if let Some(v) = number(data.get("Variant")) {
            m.extra.variant = v as u8;
        }
        if let Some(v) = float(data.get("Health")) {
            m.health = v as f32;
        }
        for (key, flag) in [
            ("NoAI", &mut m.no_ai),
            ("Silent", &mut m.silent),
            ("NoGravity", &mut m.no_gravity),
            ("Glowing", &mut m.glowing),
            ("Invulnerable", &mut m.invulnerable_flag),
        ] {
            if let Some(v) = number(data.get(key)) {
                *flag = v != 0;
            }
        }
        m.persistent |= flag(data, "PersistenceRequired");
        if m.species() == crate::mobs::Species::Axolotl {
            crate::mobs::animal_brain::set_hunting_cooldown(
                m,
                number(data.get("HuntingCooldown")).unwrap_or(0),
            );
        }
    }
    if m.species() == crate::mobs::Species::Axolotl
        && let Some(name) = text(components.other("minecraft:axolotl/variant"))
        && let Some(id) = AXOLOTL_VARIANTS
            .iter()
            .position(|&v| v == name.trim_start_matches("minecraft:"))
    {
        m.extra.variant = id as u8;
    }
    // Salmon.applyImplicitComponents: the size.
    if m.species() == crate::mobs::Species::Salmon
        && let Some(name) = text(components.other("minecraft:salmon/size"))
        && let Some(id) = SALMON_SIZES
            .iter()
            .position(|&v| v == name.trim_start_matches("minecraft:"))
    {
        m.extra.variant = id as u8;
    }
    // TropicalFish.applyImplicitComponent: the pattern and both colours.
    if m.species() == crate::mobs::Species::TropicalFish {
        let name = |key| text(components.other(key));
        let dye = |key| {
            name(key).and_then(|n| {
                crate::mobs::render::DYE_NAMES
                    .iter()
                    .position(|&v| v == n.trim_start_matches("minecraft:"))
            })
        };
        if let Some(id) = name("minecraft:tropical_fish/pattern").and_then(|n| {
            TROPICAL_PATTERNS
                .iter()
                .position(|&v| v == n.trim_start_matches("minecraft:"))
        }) {
            m.extra.variant = id as u8;
        }
        if let Some(id) = dye("minecraft:tropical_fish/base_color") {
            m.extra.variant2 = id as u8;
        }
        if let Some(id) = dye("minecraft:tropical_fish/pattern_color") {
            m.extra.variant3 = id as u8;
        }
    }
    // Chicken, Cow and Pig.applyImplicitComponents: their variant and sound
    // variant components, both registry names (`minecraft:warm`,
    // `minecraft:picky`).
    let species = m.species();
    let (variant, sound) = match species {
        crate::mobs::Species::Chicken => (
            Some("minecraft:chicken/variant"),
            Some("minecraft:chicken/sound_variant"),
        ),
        crate::mobs::Species::Cow => (
            Some("minecraft:cow/variant"),
            Some("minecraft:cow/sound_variant"),
        ),
        crate::mobs::Species::Pig => (
            Some("minecraft:pig/variant"),
            Some("minecraft:pig/sound_variant"),
        ),
        // ZombieNautilus.applyImplicitComponents: the variant only.
        crate::mobs::Species::ZombieNautilus => (Some("minecraft:zombie_nautilus/variant"), None),
        // Fox and Frog.applyImplicitComponent: `setVariant` from the component
        // alone, so a spawn egg carrying one hatches that variant.
        crate::mobs::Species::Fox => (Some("minecraft:fox/variant"), None),
        crate::mobs::Species::Frog => (Some("minecraft:frog/variant"), None),
        // Parrot and Rabbit.applyImplicitComponent: the enum variant names,
        // stored as the parrot ordinal or the legacy RabbitType id.
        crate::mobs::Species::Parrot => (Some("minecraft:parrot/variant"), None),
        crate::mobs::Species::Rabbit => (Some("minecraft:rabbit/variant"), None),
        // Horse.applyImplicitComponent: `setVariant` sets the coat colour and
        // keeps the markings the spawn picked (`getTypeVariant() & -256`),
        // which Horizon keeps in `extra.variant2` and leaves alone here.
        crate::mobs::Species::Horse => (Some("minecraft:horse/variant"), None),
        // Llama.applyImplicitComponent, which a trader llama inherits.
        crate::mobs::Species::Llama | crate::mobs::Species::TraderLlama => {
            (Some("minecraft:llama/variant"), None)
        }
        _ => (None, None),
    };
    if let Some(name) = variant.and_then(|id| text(components.other(id))) {
        m.extra.variant = crate::mobs::finalize::variant_index(species, &name);
    }
    if let Some(name) = sound.and_then(|id| text(components.other(id)))
        && let Some(i) = crate::mobs::finalize::sound_variants(species)
            .iter()
            .position(|v| *v == name.trim_start_matches("minecraft:"))
    {
        m.extra.sound_variant = Some(i as u8);
    }
    // MushroomCow.applyImplicitComponents: `Variant.DEFAULT` is red, as the
    // save's `Type` reads it.
    if species == crate::mobs::Species::Mooshroom
        && let Some(name) = text(components.other("minecraft:mooshroom/variant"))
    {
        m.extra.variant = u8::from(name.trim_start_matches("minecraft:") == "brown");
    }
    // Sheep.applyImplicitComponents: the wool colour, a DyeColor id.
    if species == crate::mobs::Species::Sheep
        && let Some(name) = text(components.other("minecraft:sheep/color"))
        && let Some(i) = crate::mobs::render::DYE_NAMES
            .iter()
            .position(|c| *c == name.trim_start_matches("minecraft:"))
    {
        m.extra.color = i as u8;
    }
    // Shulker.applyImplicitComponents: the shell colour, a DyeColor id.
    if species == crate::mobs::Species::Shulker
        && let Some(name) = text(components.other("minecraft:shulker/color"))
        && let Some(i) = crate::mobs::render::DYE_NAMES
            .iter()
            .position(|c| *c == name.trim_start_matches("minecraft:"))
    {
        m.extra.color = i as u8;
    }
    // ZombieVillager.applyImplicitComponents and
    // Villager.applyImplicitComponents: the villager type registry name.
    if matches!(
        species,
        crate::mobs::Species::Villager | crate::mobs::Species::ZombieVillager
    ) && let Some(name) = text(components.other("minecraft:villager/variant"))
        && let Some(i) = crate::mobs::render::VILLAGER_TYPES
            .iter()
            .position(|t| *t == name.trim_start_matches("minecraft:"))
    {
        m.extra.variant = i as u8;
    }
}

#[cfg(test)]
mod axolotl_nbt_tests {
    use super::*;
    #[test]
    fn axolotl_boolean_memory_preserves_values_and_saved_lifetimes() {
        let key = "minecraft:has_hunting_cooldown";
        for (value, expected) in [
            (Some(Tag::Byte(0)), Some(false)),
            (Some(Tag::Byte(1)), Some(true)),
            (Some(Tag::Byte(2)), Some(true)),
            (Some(Tag::Byte(-1)), Some(true)),
            (Some(Tag::Short(1)), Some(true)),
            (Some(Tag::Long(1)), Some(true)),
            // NbtOps.FALSE/TRUE: getAsByte() != 0 truncates wider numbers and
            // floats to a byte.
            (Some(Tag::Int(256)), Some(false)),
            (Some(Tag::Int(257)), Some(true)),
            (Some(Tag::Float(0.5f32.to_bits())), Some(false)),
            (Some(Tag::Double((-0.5f64).to_bits())), Some(false)),
            (Some(string("true")), None),
            (Some(Tag::Compound(Compound::new())), None),
            (None, None),
        ] {
            for ttl in [None, Some(3), Some(0), Some(-1), Some(i64::MAX)] {
                let mut entry = Tag::Compound(Compound::new());
                if let Some(value) = &value {
                    put(&mut entry, "value", value.clone());
                }
                if let Some(ttl) = ttl {
                    put(&mut entry, "ttl", Tag::Long(ttl));
                }
                let raw = Tag::compound([(
                    "Brain",
                    Tag::compound([("memories", Tag::compound([(key, entry)]))]),
                )]);
                let mut kind = crate::mobs::sensor_scan_tests::kind();
                let ty = Arc::make_mut(&mut kind);
                ty.id = "minecraft:axolotl".into();
                ty.species = crate::mobs::Species::Axolotl;
                let mut mob = Mob::new(1, kind, Vec3::ZERO, 0.0);
                restore_axolotl_memories(&mut mob, &raw);
                let saved = mob_to_nbt(&mob, [0; 4], Some(&raw), None);
                let entry = saved
                    .get("Brain")
                    .and_then(|b| b.get("memories"))
                    .and_then(|m| m.get(key));
                match expected {
                    Some(value) => {
                        let entry = entry.expect("false and nonpositive lifetimes remain present");
                        assert_eq!(entry.get("value"), Some(&Tag::Byte(i8::from(value))));
                        let expected_ttl = ttl.filter(|v| *v != i64::MAX).map(Tag::Long);
                        assert_eq!(entry.get("ttl"), expected_ttl.as_ref());
                    }
                    None => assert!(entry.is_none(), "invalid/missing boolean must be dropped"),
                }
            }
        }
    }
    #[test]
    fn aquatic_from_bucket_saves_defaults_and_tadpole_constant() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let types: HashMap<_, _> = crate::mobs::MobTypes::load(&root)
            .unwrap()
            .types
            .into_iter()
            .map(|(id, kind)| (id, Arc::new(kind)))
            .collect();
        for kind in [
            "cod",
            "salmon",
            "pufferfish",
            "tropical_fish",
            "axolotl",
            "tadpole",
        ] {
            for value in [None, Some(false), Some(true)] {
                let mut input = Tag::compound([
                    ("id", string(&format!("minecraft:{kind}"))),
                    ("Pos", doubles(&[10.5, 220.0, 10.5])),
                ]);
                if let (Some(value), Tag::Compound(map)) = (value, &mut input) {
                    map.insert("FromBucket".into(), Tag::Byte(i8::from(value)));
                }
                let m = mob_from_nbt(&input, &types, 1, None).unwrap();
                let expected = kind == "tadpole" || value.unwrap_or(false);
                for raw in [None, Some(&input)] {
                    let saved = mob_to_nbt(&m, [1; 4], raw, None);
                    assert_eq!(
                        saved.get("FromBucket"),
                        Some(&Tag::Byte(i8::from(expected))),
                        "{kind}, input={value:?}, raw={}",
                        raw.is_some()
                    );
                }
            }
        }
        let pig = Mob::new(1, types["minecraft:pig"].clone(), Vec3::ZERO, 0.0);
        assert!(
            mob_to_nbt(&pig, [1; 4], None, None)
                .get("FromBucket")
                .is_none()
        );
    }

    #[test]
    fn bucket_cooldown_and_brain_memories_survive_and_expired_cooldown_is_removed() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let kind = Arc::new(data.types.get("minecraft:axolotl").unwrap().clone());
        let mut m = Mob::new(1, kind.clone(), Vec3::new(0.0, 4.0, 0.0), 0.0);
        crate::mobs::animal_brain::set_hunting_cooldown(&mut m, 123);
        m.extra.variant = 4;
        m.extra.age = -24000;
        m.extra.age_locked = true;
        m.no_ai = true;
        m.silent = true;
        m.no_gravity = true;
        m.glowing = true;
        m.invulnerable_flag = true;
        m.persistent = true;
        m.custom_name = Some("Bucket friend".into());
        m.health = 5.0;

        {
            let mm = &mut m.extra.animal_brain.as_mut().unwrap().mem;
            mm.play_dead_ticks.set(78);
            mm.temptation_cooldown_ticks.set(42);
        }
        let raw = Tag::compound([(
            "Brain",
            Tag::compound([(
                "memories",
                Tag::compound([("test:unrelated", Tag::compound([("value", Tag::Int(9))]))]),
            )]),
        )]);
        let tag = mob_to_nbt(&m, [1, 2, 3, 4], Some(&raw), None);
        let memories = tag.get("Brain").unwrap().get("memories").unwrap();
        assert!(memories.get("test:unrelated").is_some());
        assert_eq!(
            number(
                memories
                    .get("minecraft:play_dead_ticks")
                    .unwrap()
                    .get("value")
            ),
            Some(78)
        );
        assert_eq!(
            number(
                memories
                    .get("minecraft:temptation_cooldown_ticks")
                    .unwrap()
                    .get("value")
            ),
            Some(42)
        );
        let mut stack = crate::items::ItemStack::new("minecraft:axolotl_bucket", 1);
        stack.extra = Some(Box::new(bucket_components(&m)));
        assert_eq!(
            text(stack.data().unwrap().other("minecraft:axolotl/variant")),
            Some("blue".into())
        );
        assert!(bucket_data(&m).get("Variant").is_none());
        assert_eq!(number(bucket_data(&m).get("Age")), Some(-24000));
        assert!(
            bucket_data(&m).get("AgeLocked").is_none(),
            "26.3-only bucket key"
        );
        let stack = item_from_nbt(&item_to_nbt(&stack)).unwrap();
        let mut restored = Mob::new(2, kind, Vec3::new(0.0, 4.0, 0.0), 0.0);
        apply_item_components(&mut restored, &stack);
        assert_eq!(
            crate::mobs::animal_brain::hunting_cooldown(&restored),
            Some(123)
        );
        assert_eq!(
            (
                restored.extra.variant,
                restored.extra.age,
                restored.extra.age_locked
            ),
            (4, -24000, false)
        );
        assert!(
            restored.no_ai
                && restored.silent
                && restored.no_gravity
                && restored.glowing
                && restored.invulnerable_flag
                && restored.persistent
        );
        assert_eq!(restored.custom_name.as_deref(), Some("Bucket friend"));
        assert_eq!(restored.health, 5.0);
        m.glowing = false;
        m.add_effect("glowing", 200, 0);
        assert!(m.has_effect("minecraft:glowing"));
        assert!(bucket_data(&m).get("Glowing").is_none());
        m.glowing = true;
        assert_eq!(number(bucket_data(&m).get("Glowing")), Some(1));
        for (persistent, expected) in [(None, false), (Some(0), false), (Some(1), true)] {
            let mut data = Tag::Compound(Compound::new());
            if let Some(value) = persistent {
                put(&mut data, "PersistenceRequired", Tag::Byte(value));
            }
            let mut bucket = crate::items::ItemStack::new("minecraft:axolotl_bucket", 1);
            bucket
                .data_mut()
                .set_other("minecraft:bucket_entity_data", Some(data));
            restored.persistent = false;
            apply_item_components(&mut restored, &bucket);
            assert_eq!(restored.persistent, expected);
            restored.persistent = true;
            apply_item_components(&mut restored, &bucket);
            assert!(restored.persistent, "bucket data cannot clear persistence");
        }
        restored.ticks_frozen = 140;
        restored.ignite_for_ticks(160);
        assert_eq!(restored.ticks_frozen, 0);
        restored.ticks_frozen = 140;
        restored.ignite_for_ticks(1);
        assert_eq!(
            restored.ticks_frozen, 0,
            "even an ignition that does not extend burning clears freeze"
        );
        for (id, name) in AXOLOTL_VARIANTS.iter().enumerate() {
            let mut vanilla = crate::items::ItemStack::new("minecraft:axolotl_bucket", 1);
            vanilla.extra = Some(Box::new(crate::item_data::StackData {
                other: vec![("minecraft:axolotl/variant".into(), string(name))],
                ..Default::default()
            }));
            apply_item_components(&mut restored, &vanilla);
            assert_eq!(
                usize::from(restored.extra.variant),
                id,
                "component-only vanilla buckets work"
            );
        }
        let mut legacy = crate::items::ItemStack::new("minecraft:axolotl_bucket", 1);
        legacy.extra = Some(Box::new(crate::item_data::StackData {
            other: vec![(
                "minecraft:bucket_entity_data".into(),
                Tag::compound([("Variant", Tag::Int(3))]),
            )],
            ..Default::default()
        }));
        apply_item_components(&mut restored, &legacy);
        assert_eq!(restored.extra.variant, 3);
        legacy
            .data_mut()
            .set_other("minecraft:axolotl/variant", Some(string("gold")));
        apply_item_components(&mut restored, &legacy);
        assert_eq!(
            restored.extra.variant, 2,
            "component wins over old Horizon data"
        );

        crate::mobs::animal_brain::set_hunting_cooldown(&mut m, 0);
        assert!(bucket_data(&m).get("HuntingCooldown").is_none());
        let saved = mob_to_nbt(&m, [1, 2, 3, 4], Some(&tag), None);
        assert!(
            saved
                .get("Brain")
                .unwrap()
                .get("memories")
                .unwrap()
                .get("minecraft:has_hunting_cooldown")
                .is_none()
        );
        restore_axolotl_memories(&mut restored, &saved);
        let mm = &restored.extra.animal_brain.as_ref().unwrap().mem;
        assert_eq!(mm.play_dead_ticks.value(), Some(78));
        assert_eq!(mm.temptation_cooldown_ticks.value(), Some(42));
    }
}

#[cfg(test)]
mod sheep_nbt_tests {
    use super::*;
    #[test]
    fn a_sheep_keeps_its_dyed_and_sheared_wool() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let mut m = Mob::new(
            1,
            Arc::new(data.types["minecraft:sheep"].clone()),
            Vec3::new(0.0, 4.0, 0.0),
            0.0,
        );
        // Summoned white, then dyed red and sheared: the save has it now.
        let raw = Tag::compound([("Color", Tag::Byte(0)), ("Sheared", Tag::Byte(0))]);
        (m.extra.color, m.extra.sheared) = (14, true);
        let tag = mob_to_nbt(&m, [1, 2, 3, 4], Some(&raw), None);
        assert_eq!(
            (number(tag.get("Color")), number(tag.get("Sheared"))),
            (Some(14), Some(1))
        );
        let types: HashMap<String, Arc<MobType>> = data
            .types
            .iter()
            .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
            .collect();
        let back = mob_from_nbt(&tag, &types, 2, None).unwrap();
        assert_eq!((back.extra.color, back.extra.sheared), (14, true));
    }

    /// `Hoglin.readAdditionalSaveData` and `addAdditionalSaveData`:
    /// `CannotBeHunted` (a bastion's hoglins) stays with the hoglin, and such a
    /// hoglin is no piglin's prey (`Hoglin.canBeHunted`).
    #[test]
    fn a_hoglin_keeps_cannot_be_hunted_and_is_no_prey() {
        use crate::mobs::Species;
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let ty = Arc::make_mut(&mut kind);
        ty.species = Species::Hoglin;
        ty.id = "minecraft:hoglin".into();
        let types = HashMap::from([("minecraft:hoglin".to_owned(), kind)]);
        let hoglin = |cannot: Option<i8>| {
            let mut tag = Tag::compound([
                ("id", string("minecraft:hoglin")),
                ("Pos", doubles(&[0.0, 64.0, 0.0])),
            ]);
            if let (Some(b), Tag::Compound(map)) = (cannot, &mut tag) {
                map.insert("CannotBeHunted".into(), Tag::Byte(b));
            }
            tag
        };
        let raw = hoglin(Some(1));
        let protected = mob_from_nbt(&raw, &types, 1, None).unwrap();
        assert!(protected.extra.cannot_be_hunted);
        assert!(!protected.seen(None).huntable);
        let saved = mob_to_nbt(&protected, [0; 4], Some(&raw), None);
        assert_eq!(saved.get("CannotBeHunted"), Some(&Tag::Byte(1)));
        for raw in [hoglin(None), hoglin(Some(0))] {
            let prey = mob_from_nbt(&raw, &types, 2, None).unwrap();
            assert!(!prey.extra.cannot_be_hunted);
            assert!(prey.seen(None).huntable);
            let saved = mob_to_nbt(&prey, [0; 4], Some(&raw), None);
            // 1.21.5 Hoglin.addAdditionalSaveData always saves the flag, 0 or 1
            // (V0 hoglins carried CannotBeHunted:0b).
            assert_eq!(saved.get("CannotBeHunted"), Some(&Tag::Byte(0)));
        }
    }

    /// `Mob.addAdditionalSaveData` and `readAdditionalSaveData`:
    /// `DeathLootTable` and a set `DeathLootTableSeed` stay with the mob.
    #[test]
    fn a_death_loot_table_round_trips() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let types: HashMap<String, Arc<MobType>> = data
            .types
            .iter()
            .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
            .collect();
        let summoned = Tag::compound([
            ("id", string("minecraft:zombie")),
            ("Pos", doubles(&[0.0, 64.0, 0.0])),
            ("DeathLootTable", string("mymod:entities/boss")),
            ("DeathLootTableSeed", Tag::Long(42)),
        ]);
        let m = mob_from_nbt(&summoned, &types, 2, None).unwrap();
        assert_eq!(
            m.extra.death_loot_table.as_deref(),
            Some("mymod:entities/boss")
        );
        assert_eq!(m.extra.death_loot_seed, 42);
        let tag = mob_to_nbt(&m, [1, 2, 3, 4], None, None);
        assert_eq!(
            text(tag.get("DeathLootTable")).as_deref(),
            Some("mymod:entities/boss")
        );
        assert_eq!(number(tag.get("DeathLootTableSeed")), Some(42));
        // None set: neither is written.
        let plain = Tag::compound([
            ("id", string("minecraft:zombie")),
            ("Pos", doubles(&[0.0, 64.0, 0.0])),
        ]);
        let plain = mob_from_nbt(&plain, &types, 3, None).unwrap();
        let tag = mob_to_nbt(&plain, [1, 2, 3, 4], None, None);
        assert!(tag.get("DeathLootTable").is_none() && tag.get("DeathLootTableSeed").is_none());
    }

    /// `Rabbit.addAdditionalSaveData` and `readAdditionalSaveData`: `MoreCarrotTicks`.
    #[test]
    fn a_rabbit_keeps_how_full_of_carrots_it_is() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let types: HashMap<String, Arc<MobType>> = data
            .types
            .iter()
            .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
            .collect();
        let mut m = Mob::new(
            1,
            Arc::new(data.types["minecraft:rabbit"].clone()),
            Vec3::new(0.0, 4.0, 0.0),
            0.0,
        );
        m.extra.more_carrot_ticks = 33;
        let tag = mob_to_nbt(&m, [1, 2, 3, 4], None, None);
        assert_eq!(number(tag.get("MoreCarrotTicks")), Some(33));
        let back = mob_from_nbt(&tag, &types, 2, None).unwrap();
        assert_eq!(back.extra.more_carrot_ticks, 33);
    }

    /// `Ocelot.addAdditionalSaveData` and `readAdditionalSaveData`: `Trusting`.
    #[test]
    fn an_ocelot_keeps_its_trust() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let types: HashMap<String, Arc<MobType>> = data
            .types
            .iter()
            .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
            .collect();
        let mut m = Mob::new(
            1,
            Arc::new(data.types["minecraft:ocelot"].clone()),
            Vec3::new(0.0, 4.0, 0.0),
            0.0,
        );
        let tag = mob_to_nbt(&m, [1, 2, 3, 4], None, None);
        assert_eq!(number(tag.get("Trusting")), Some(0));
        m.extra.trusting = true;
        let tag = mob_to_nbt(&m, [1, 2, 3, 4], None, None);
        assert_eq!(number(tag.get("Trusting")), Some(1));
        let back = mob_from_nbt(&tag, &types, 2, None).unwrap();
        assert!(back.extra.trusting);
    }

    /// `Mannequin.addAdditionalSaveData` and `readAdditionalSaveData`: `immovable`, and the
    /// description (the default is not written, `hide_description` hides it, a component stays).
    #[test]
    #[ignore = "26.3-only: minecraft:mannequin is not in the 1.21.5 prepared entity-types data"]
    fn a_mannequin_keeps_its_immovable_flag_and_description() {
        use crate::mobs::MannequinDescription as D;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let types: HashMap<String, Arc<MobType>> = data
            .types
            .iter()
            .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
            .collect();
        let mut m = Mob::new(
            1,
            Arc::new(data.types["minecraft:mannequin"].clone()),
            Vec3::new(0.0, 4.0, 0.0),
            0.0,
        );
        let save = |m: &Mob| mob_to_nbt(m, [1, 2, 3, 4], None, None);
        // The default description is not written; it comes back.
        let tag = save(&m);
        assert!(tag.get("description").is_none() && tag.get("hide_description").is_none());
        assert_eq!(number(tag.get("immovable")), Some(0));
        let back = mob_from_nbt(&tag, &types, 2, None).unwrap();
        assert_eq!(
            (back.extra.immovable, back.extra.description),
            (false, D::Default)
        );
        // Hidden, and immovable.
        m.extra.immovable = true;
        m.extra.description = D::Hidden;
        let tag = save(&m);
        assert_eq!(number(tag.get("hide_description")), Some(1));
        let back = mob_from_nbt(&tag, &types, 2, None).unwrap();
        assert_eq!(
            (back.extra.immovable, back.extra.description),
            (true, D::Hidden)
        );
        // A component of the world's own.
        let own = Tag::compound([("text", string("Guard")), ("color", string("red"))]);
        m.extra.description = D::Custom(own.clone());
        let tag = save(&m);
        assert_eq!(tag.get("description"), Some(&own));
        let back = mob_from_nbt(&tag, &types, 2, None).unwrap();
        assert_eq!(back.extra.description, D::Custom(own));
    }

    /// The only lib test that registers mod effects (once per process).
    #[test]
    fn a_mob_keeps_a_mod_effect() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let types: HashMap<String, Arc<MobType>> = crate::mobs::MobTypes::load(&root)
            .unwrap()
            .types
            .into_iter()
            .map(|(k, v)| (k, Arc::new(v)))
            .collect();
        crate::brewing::register_mod_effects([(
            "testfx:glow".to_owned(),
            1,
            crate::brewing::Category::Harmful,
        )]);
        let mut m = Mob::new(1, types["minecraft:pig"].clone(), Vec3::ZERO, 0.0);
        m.add_effect(crate::brewing::effect("testfx:glow").unwrap().id, 200, 2);
        let tag = mob_to_nbt(&m, [1, 2, 3, 4], None, None);
        let Some(Tag::List(saved)) = tag.get("active_effects") else {
            panic!("no active_effects");
        };
        assert_eq!(text(saved[0].get("id")).as_deref(), Some("testfx:glow"));
        let back = mob_from_nbt(&tag, &types, 2, None).unwrap();
        assert_eq!(back.extra.effects, [("testfx:glow", 200, 2)]);
    }

    #[test]
    fn an_amplifier_of_zero_is_left_out_of_active_effects() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let types: HashMap<String, Arc<MobType>> = crate::mobs::MobTypes::load(&root)
            .unwrap()
            .types
            .into_iter()
            .map(|(k, v)| (k, Arc::new(v)))
            .collect();
        let mut m = Mob::new(1, types["minecraft:pig"].clone(), Vec3::ZERO, 0.0);
        let speed = crate::brewing::effect("minecraft:speed").unwrap().id;
        m.add_effect(speed, 200, 0);
        m.add_effect(
            crate::brewing::effect("minecraft:slowness").unwrap().id,
            200,
            2,
        );
        let tag = mob_to_nbt(&m, [1, 2, 3, 4], None, None);
        let Some(Tag::List(saved)) = tag.get("active_effects") else {
            panic!("no active_effects");
        };
        assert!(saved[0].get("amplifier").is_none());
        assert!(saved[1].get("amplifier").is_some());
        let back = mob_from_nbt(&tag, &types, 2, None).unwrap();
        assert_eq!(back.extra.effects[0].2, 0);
        assert_eq!(back.extra.effects[1].2, 2);
    }

    fn sound_variant_test_mob(
        id: &str,
        species: crate::mobs::Species,
    ) -> (Mob, HashMap<String, Arc<MobType>>) {
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let def = Arc::make_mut(&mut kind);
        def.id = id.into();
        def.species = species;
        let types: HashMap<String, Arc<MobType>> = [(id.to_owned(), kind.clone())].into();
        (Mob::new(1, kind, Vec3::ZERO, 0.0), types)
    }

    /// 1.21.5 has a sound variant registry for wolves only: pigs, cows,
    /// chickens and cats keep their `variant` through a save and load, but
    /// write no `sound_variant` (even when the live mob holds one or the raw
    /// compound carries a stale key) and ignore a stray raw one.
    #[test]
    fn farm_animals_keep_their_variant_and_no_sound_variant() {
        use crate::mobs::Species;
        for (id, species) in [
            ("minecraft:pig", Species::Pig),
            ("minecraft:cow", Species::Cow),
            ("minecraft:chicken", Species::Chicken),
            ("minecraft:cat", Species::Cat),
        ] {
            let (mut m, types) = sound_variant_test_mob(id, species);
            m.extra.variant = 1;
            m.extra.sound_variant = Some(2);
            let tag = mob_to_nbt(&m, [1, 2, 3, 4], None, None);
            assert!(tag.get("sound_variant").is_none(), "{species:?}");
            let variant = text(tag.get("variant")).unwrap();
            let back = mob_from_nbt(&tag, &types, 2, None).unwrap();
            assert_eq!(
                (back.extra.variant, back.extra.sound_variant),
                (1, None),
                "{species:?}"
            );
            let stale = Tag::compound([
                ("sound_variant", string("minecraft:classic")),
                ("variant", string(&variant)),
            ]);
            let saved = mob_to_nbt(&m, [1, 2, 3, 4], Some(&stale), None);
            assert!(saved.get("sound_variant").is_none(), "{species:?}");
            assert_eq!(
                text(saved.get("variant")).as_deref(),
                Some(variant.as_str())
            );
            // Loading a raw farm animal with a stray sound_variant ignores it.
            let raw = Tag::compound([
                ("id", string(id)),
                ("Pos", doubles(&[0.0, 4.0, 0.0])),
                ("variant", string(&variant)),
                ("sound_variant", string("minecraft:mini")),
            ]);
            let loaded = mob_from_nbt(&raw, &types, 3, None).unwrap();
            assert_eq!(loaded.extra.sound_variant, None, "{species:?}");
            assert_eq!(loaded.extra.variant, 1, "{species:?}");
        }
        // The finalize registries (26.3 lists for the farm animals) still match
        // the prepared resource data when it is present.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        use crate::mobs::finalize;
        let registries = finalize::SpawnRegistries::load(&root);
        for (species, registry) in [
            (Species::Pig, &registries.pig_sound),
            (Species::Cow, &registries.cow_sound),
            (Species::Chicken, &registries.chicken_sound),
            (Species::Cat, &registries.cat_sound),
            (Species::Wolf, &registries.wolf_sound),
        ] {
            if registry.names.is_empty() {
                continue;
            }
            assert_eq!(
                finalize::sound_variants(species),
                registry.names,
                "{species:?}"
            );
        }
        assert_eq!(
            finalize::sound_variants(Species::Wolf),
            registries.wolf_sound.names
        );
    }

    fn wolf_sound_index(name: &str) -> u8 {
        crate::mobs::finalize::sound_variants(crate::mobs::Species::Wolf)
            .iter()
            .position(|n| *n == name)
            .unwrap() as u8
    }

    /// `Wolf.addAdditionalSaveData` writes `sound_variant` unconditionally:
    /// a default (`None`), classic-index or out-of-registry wolf saves
    /// `minecraft:classic`, overwriting any stale raw value.
    #[test]
    fn a_wolf_always_saves_its_sound_variant() {
        use crate::mobs::Species;
        let classic = wolf_sound_index("classic");
        for sound_variant in [None, Some(classic), Some(255)] {
            let (mut m, _) = sound_variant_test_mob("minecraft:wolf", Species::Wolf);
            m.extra.sound_variant = sound_variant;
            let saved = mob_to_nbt(&m, [1, 2, 3, 4], None, None);
            assert_eq!(
                text(saved.get("variant")).as_deref(),
                Some("minecraft:pale"),
                "{sound_variant:?}"
            );
            assert_eq!(
                text(saved.get("sound_variant")).as_deref(),
                Some("minecraft:classic"),
                "{sound_variant:?}"
            );
        }
        // A fresh wolf with no variant state overrides a stale raw sound.
        let (m, _) = sound_variant_test_mob("minecraft:wolf", Species::Wolf);
        let stale = Tag::compound([
            ("id", string("minecraft:wolf")),
            ("Pos", doubles(&[0.0, 4.0, 0.0])),
            ("sound_variant", string("minecraft:cute")),
        ]);
        let saved = mob_to_nbt(&m, [1, 2, 3, 4], Some(&stale), None);
        assert_eq!(
            text(saved.get("sound_variant")).as_deref(),
            Some("minecraft:classic")
        );
    }

    /// A V0-shape wolf save (explicit `sound_variant`), a wolf save missing
    /// the key (defaults to classic), and a wolf with a non-default sound
    /// variant all load and resave their `variant` and `sound_variant`.
    #[test]
    fn a_wolf_sound_variant_round_trips_through_nbt() {
        use crate::mobs::Species;
        let (_, types) = sound_variant_test_mob("minecraft:wolf", Species::Wolf);
        let v0 = Tag::compound([
            ("id", string("minecraft:wolf")),
            ("Pos", doubles(&[4.5, 220.0, 4.5])),
            ("variant", string("minecraft:pale")),
            ("sound_variant", string("minecraft:classic")),
        ]);
        let m = mob_from_nbt(&v0, &types, 1, None).unwrap();
        assert_eq!(m.extra.variant, 0);
        assert_eq!(m.extra.sound_variant, Some(wolf_sound_index("classic")));
        let saved = mob_to_nbt(&m, [0; 4], Some(&v0), None);
        assert_eq!(
            text(saved.get("variant")).as_deref(),
            Some("minecraft:pale")
        );
        assert_eq!(
            text(saved.get("sound_variant")).as_deref(),
            Some("minecraft:classic")
        );
        // A raw wolf with no sound_variant loads as the default and resaves
        // the explicit classic name.
        let bare = Tag::compound([
            ("id", string("minecraft:wolf")),
            ("Pos", doubles(&[4.5, 220.0, 4.5])),
        ]);
        let m = mob_from_nbt(&bare, &types, 2, None).unwrap();
        assert_eq!(m.extra.sound_variant, None);
        let saved = mob_to_nbt(&m, [0; 4], Some(&bare), None);
        assert_eq!(
            text(saved.get("sound_variant")).as_deref(),
            Some("minecraft:classic")
        );
        // Non-default indexes (angry, puglin) round-trip by name.
        for name in ["angry", "puglin"] {
            let index = wolf_sound_index(name);
            let expected = format!("minecraft:{name}");
            let raw = Tag::compound([
                ("id", string("minecraft:wolf")),
                ("Pos", doubles(&[0.0, 4.0, 0.0])),
                ("sound_variant", string(&expected)),
            ]);
            let m = mob_from_nbt(&raw, &types, 3, None).unwrap();
            assert_eq!(m.extra.sound_variant, Some(index), "{name}");
            let saved = mob_to_nbt(&m, [0; 4], Some(&raw), None);
            assert_eq!(
                text(saved.get("sound_variant")).as_deref(),
                Some(expected.as_str()),
                "{name}"
            );
            let back = mob_from_nbt(&saved, &types, 4, None).unwrap();
            assert_eq!(back.extra.sound_variant, Some(index), "{name}");
        }
    }

    /// An unknown or non-string raw `sound_variant` on a wolf loads as the
    /// default and resaves `minecraft:classic`.
    #[test]
    fn a_wolf_ignores_an_unknown_or_non_string_sound_variant() {
        use crate::mobs::Species;
        let (_, types) = sound_variant_test_mob("minecraft:wolf", Species::Wolf);
        let mut raw = Tag::compound([
            ("id", string("minecraft:wolf")),
            ("Pos", doubles(&[0.0, 4.0, 0.0])),
        ]);
        for stray in [Some(string("minecraft:bogus")), Some(Tag::Int(3)), None] {
            if let Tag::Compound(map) = &mut raw {
                match &stray {
                    Some(t) => {
                        map.insert("sound_variant".into(), t.clone());
                    }
                    None => {
                        map.remove(&"sound_variant".into());
                    }
                }
            }
            let m = mob_from_nbt(&raw, &types, 3, None).unwrap();
            assert_eq!(m.extra.sound_variant, None, "{stray:?}");
            let saved = mob_to_nbt(&m, [0; 4], Some(&raw), None);
            assert_eq!(
                text(saved.get("sound_variant")).as_deref(),
                Some("minecraft:classic"),
                "{stray:?}"
            );
        }
    }

    #[test]
    fn ageable_parrots_frogs_and_pigs_keep_modeled_age() {
        use crate::mobs::Species;
        for (species, id) in [
            (Species::Parrot, "minecraft:parrot"),
            (Species::Frog, "minecraft:frog"),
            (Species::Pig, "minecraft:pig"),
        ] {
            let mut kind = crate::mobs::sensor_scan_tests::kind();
            let ty = Arc::make_mut(&mut kind);
            ty.species = species;
            ty.id = id.into();
            let mut mob = Mob::new(1, kind, Vec3::ZERO, 0.0);
            mob.extra.age = -37;
            mob.extra.forced_age = 12;
            for raw in [
                None,
                Some(Tag::Compound(Default::default())),
                Some(Tag::compound([("Age", Tag::Int(0))])),
                Some(Tag::compound([("Age", Tag::Int(-100))])),
                Some(Tag::compound([("Age", Tag::Int(100))])),
                Some(Tag::compound([(
                    "AgeLocked",
                    Tag::Byte(1),
                )])),
            ] {
                let saved = mob_to_nbt(&mob, [0; 4], raw.as_ref(), None);
                assert_eq!(
                    saved.get("Age"),
                    Some(&Tag::Int(-37)),
                    "{species:?}, raw={raw:?}"
                );
                assert_eq!(
                    saved.get("ForcedAge"),
                    Some(&Tag::Int(12)),
                    "{species:?}, raw={raw:?}"
                );
                assert!(saved.get("AgeLocked").is_none(), "{species:?}");
            }
        }
    }

    #[test]
    fn a_baby_villager_keeps_its_age() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let types: HashMap<String, Arc<MobType>> = data
            .types
            .iter()
            .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
            .collect();
        let saved = Tag::compound([
            ("id", string("minecraft:villager")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            ("Age", Tag::Int(-21359)),
        ]);
        let m = mob_from_nbt(&saved, &types, 1, None).unwrap();
        assert_eq!(m.extra.age, -21359);
        let tag = mob_to_nbt(&m, [1, 2, 3, 4], None, None);
        assert_eq!(number(tag.get("Age")), Some(-21359));
        assert!(tag.get("AgeLocked").is_none());
    }

    /// `Dolphin.addAdditionalSaveData`: a fed dolphin stays fed and a wet one
    /// stays wet across a reload; a save with neither field reads as an unfed
    /// dolphin at full moistness.
    #[test]
    fn a_dolphins_moistness_and_fish_survive_a_save() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let types: HashMap<String, Arc<MobType>> = data
            .types
            .iter()
            .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
            .collect();
        // A fresh dolphin starts full, as `Dolphin`'s field does.
        let mut m = Mob::new(
            1,
            types["minecraft:dolphin"].clone(),
            Vec3::new(0.5, 64.0, 0.5),
            0.0,
        );
        assert_eq!(m.extra.counter, 2400);
        m.extra.flag = true;
        m.extra.counter = 123;
        let tag = mob_to_nbt(&m, [1, 2, 3, 4], None, None);
        assert_eq!(number(tag.get("Moistness")), Some(123));
        assert_eq!(number(tag.get("GotFish")), Some(1));
        let back = mob_from_nbt(&tag, &types, 2, None).unwrap();
        assert!(back.extra.flag, "fed");
        assert_eq!(back.extra.counter, 123);
        // A save with neither field: unfed, full.
        let bare = Tag::compound([
            ("id", string("minecraft:dolphin")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
        ]);
        let back = mob_from_nbt(&bare, &types, 3, None).unwrap();
        assert!(!back.extra.flag);
        assert_eq!(back.extra.counter, 2400);
    }

    /// `WanderingTrader.addAdditionalSaveData`: the visit's countdown and the
    /// place it is walking to (a `BlockPos` codec, so an int array), which the
    /// despawn and stroll goals read back after a reload.
    #[test]
    fn a_wandering_traders_countdown_and_target_survive_a_save() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let types: HashMap<String, Arc<MobType>> = data
            .types
            .iter()
            .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
            .collect();
        let mut m = Mob::new(
            1,
            types["minecraft:wandering_trader"].clone(),
            Vec3::new(0.5, 64.0, 0.5),
            0.0,
        );
        m.extra.ints[5] = 48000;
        m.extra.point = Some([12.0, 65.0, -30.0]);
        let tag = mob_to_nbt(&m, [1, 2, 3, 4], None, None);
        assert_eq!(number(tag.get("DespawnDelay")), Some(48000));
        let Some(Tag::IntArray(target)) = tag.get("wander_target") else {
            panic!("wander_target missing");
        };
        assert_eq!(target, &vec![12, 65, -30]);
        let back = mob_from_nbt(&tag, &types, 2, None).unwrap();
        assert_eq!(back.extra.ints[5], 48000);
        assert_eq!(back.extra.point, Some([12.0, 65.0, -30.0]));
        // A save with neither field: idle, and nothing to walk to.
        let bare = Tag::compound([
            ("id", string("minecraft:wandering_trader")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
        ]);
        let back = mob_from_nbt(&bare, &types, 3, None).unwrap();
        assert_eq!((back.extra.ints[5], back.extra.point), (0, None));
    }

    #[test]
    fn mobs_keep_their_variant_puff_state_carried_block_and_conversion_times() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let types: HashMap<String, Arc<MobType>> = data
            .types
            .iter()
            .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
            .collect();
        let registry = horizon_world::registry::BlockRegistry::from_facts_json(
            std::fs::File::open(root.join("facts.json")).unwrap(),
        )
        .unwrap();
        let new = |kind: &str| Mob::new(1, types[kind].clone(), Vec3::new(0.0, 4.0, 0.0), 0.0);
        let round_trip = |m: &Mob| {
            let tag = mob_to_nbt(m, [1, 2, 3, 4], None, Some(&registry));
            (mob_from_nbt(&tag, &types, 2, Some(&registry)).unwrap(), tag)
        };
        // A save with nothing but where the mob stands.
        let empty =
            |kind: &str| Tag::compound([("id", string(kind)), ("Pos", doubles(&[0.5, 64.0, 0.5]))]);
        let mut fox = new("minecraft:fox");
        fox.extra.variant = 1;
        let (back, tag) = round_trip(&fox);
        assert_eq!(text(tag.get("Type")).as_deref(), Some("snow"));
        assert_eq!(number(tag.get("Sleeping")), Some(0));
        assert_eq!(back.extra.variant, 1);
        // MushroomCow: a brown mooshroom stays brown, and a save without (or
        // with an unknown) Type reads as red.
        let mut mooshroom = new("minecraft:mooshroom");
        mooshroom.extra.variant = 1;
        let (back, tag) = round_trip(&mooshroom);
        assert_eq!(text(tag.get("Type")).as_deref(), Some("brown"));
        assert_eq!(back.extra.variant, 1);
        mooshroom.extra.variant = 0;
        let (back, tag) = round_trip(&mooshroom);
        assert_eq!(text(tag.get("Type")).as_deref(), Some("red"));
        assert_eq!(back.extra.variant, 0);
        // Its stew effects round-trip as the component's bare {id, duration}
        // entries, and a cleared list is not written at all.
        mooshroom.extra.variant = 1;
        mooshroom.extra.stew_effects = Some(vec![(Arc::from("minecraft:night_vision"), 100)]);
        let (back, tag) = round_trip(&mooshroom);
        assert_eq!(back.extra.stew_effects, mooshroom.extra.stew_effects);
        let entry = match tag.get("stew_effects") {
            Some(Tag::List(list)) => list.first().expect("one effect"),
            other => panic!("stew_effects: {other:?}"),
        };
        assert_eq!(
            (text(entry.get("id")), number(entry.get("duration"))),
            (Some("minecraft:night_vision".into()), Some(100))
        );
        mooshroom.extra.stew_effects = None;
        let (back, tag) = round_trip(&mooshroom);
        assert_eq!(back.extra.stew_effects, None);
        assert!(tag.get("stew_effects").is_none());
        let mut rabbit = new("minecraft:rabbit");
        rabbit.extra.variant = 4;
        let (back, tag) = round_trip(&rabbit);
        assert_eq!(number(tag.get("RabbitType")), Some(4));
        assert_eq!(back.extra.variant, 4);
        let mut goat = new("minecraft:goat");
        (goat.extra.screaming, goat.extra.lost_horns) = (true, [false, true]);
        let (back, tag) = round_trip(&goat);
        assert_eq!(number(tag.get("HasRightHorn")), Some(0));
        assert_eq!(
            (back.extra.screaming, back.extra.lost_horns),
            (true, [false, true])
        );
        // Pufferfish.addAdditionalSaveData: the puff state, 0 when the save
        // has none and at most 2 when it has more.
        let mut pufferfish = new("minecraft:pufferfish");
        pufferfish.extra.size = 2;
        let (back, tag) = round_trip(&pufferfish);
        assert_eq!(number(tag.get("PuffState")), Some(2));
        assert_eq!(back.extra.size, 2);
        assert_eq!(
            mob_from_nbt(&empty("minecraft:pufferfish"), &types, 3, Some(&registry))
                .unwrap()
                .extra
                .size,
            0
        );
        let puffed = Tag::compound([
            ("id", string("minecraft:pufferfish")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            ("PuffState", Tag::Int(5)),
        ]);
        assert_eq!(
            mob_from_nbt(&puffed, &types, 3, Some(&registry))
                .unwrap()
                .extra
                .size,
            2
        );
        // Enderman.addAdditionalSaveData: the block it carries, always `{Name, Properties?}`
        // (1.21.5); a bare block name from an older Horizon save is read too.
        let mut enderman = new("minecraft:enderman");
        let grass = registry.default_state("minecraft:grass_block");
        enderman.extra.carried = grass;
        let (back, tag) = round_trip(&enderman);
        assert_eq!(
            tag.get("carriedBlockState")
                .and_then(|s| text(s.get("Name")))
                .as_deref(),
            Some("minecraft:grass_block")
        );
        let mut bare = tag.clone();
        if let Tag::Compound(m) = &mut bare {
            m.insert("carriedBlockState".into(), string("minecraft:grass_block"));
        }
        assert_eq!(
            mob_from_nbt(&bare, &types, 3, Some(&registry))
                .unwrap()
                .extra
                .carried,
            grass
        );
        assert_eq!(back.extra.carried, grass);
        let log = registry
            .id(&horizon_world::chunk::BlockState {
                name: "minecraft:oak_log".into(),
                properties: [("axis".to_owned(), "x".to_owned())].into(),
            })
            .unwrap();
        enderman.extra.carried = Some(log);
        let (back, tag) = round_trip(&enderman);
        assert!(matches!(
            tag.get("carriedBlockState"),
            Some(Tag::Compound(_))
        ));
        assert_eq!(back.extra.carried, Some(log));
        // Nothing carried: no key, and none read back; an air state reads as
        // no block at all.
        enderman.extra.carried = None;
        let (back, tag) = round_trip(&enderman);
        assert_eq!(tag.get("carriedBlockState"), None);
        assert_eq!(back.extra.carried, None);
        let air = Tag::compound([
            ("id", string("minecraft:enderman")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            ("carriedBlockState", string("minecraft:air")),
        ]);
        assert_eq!(
            mob_from_nbt(&air, &types, 3, Some(&registry))
                .unwrap()
                .extra
                .carried,
            None
        );
        // A goat saved without horn flags has both, as vanilla reads it.
        assert_eq!(
            mob_from_nbt(&empty("minecraft:goat"), &types, 3, None)
                .unwrap()
                .extra
                .lost_horns,
            [false; 2]
        );
        // Zombie and Skeleton.addAdditionalSaveData: the `ConversionTracker`
        // tags, -1 for a counter that is not running, and both come back into
        // the counters the tick uses.
        let mut zombie = new("minecraft:zombie");
        // 1.21.5 Zombie saves InWaterTime from `isInWater()` (the cached
        // wasTouchingWater, `fluids.in_water`), not eye immersion.
        zombie.fluids.in_water = true;
        zombie.fluids.eye_in_water = false;
        zombie.extra.counter = 300;
        let (back, tag) = round_trip(&zombie);
        assert_eq!(number(tag.get("InWaterTime")), Some(300));
        assert_eq!(number(tag.get("DrownedConversionTime")), Some(-1));
        assert_eq!((back.extra.counter, back.extra.counter2), (300, 0));
        (zombie.extra.counter, zombie.extra.counter2) = (600, 301);
        let (back, tag) = round_trip(&zombie);
        assert_eq!(number(tag.get("InWaterTime")), Some(600));
        // counter2 = 301 means the conversion time saved is 300 (counter2 - 1).
        assert_eq!(number(tag.get("DrownedConversionTime")), Some(300));
        assert_eq!((back.extra.counter, back.extra.counter2), (600, 301));
        // An eye-immersed zombie that is not in water saves -1, and one in
        // water with dry eyes saves its affliction counter.
        let mut out_of_water = new("minecraft:zombie");
        out_of_water.fluids.in_water = false;
        out_of_water.fluids.eye_in_water = true;
        out_of_water.extra.counter = 75;
        let (_, tag) = round_trip(&out_of_water);
        assert_eq!(number(tag.get("InWaterTime")), Some(-1));
        let mut in_water = new("minecraft:zombie");
        in_water.fluids.in_water = true;
        in_water.fluids.eye_in_water = false;
        in_water.extra.counter = 90;
        let (_, tag) = round_trip(&in_water);
        assert_eq!(number(tag.get("InWaterTime")), Some(90));
        let mut skeleton = new("minecraft:skeleton");
        skeleton.extra.counter = 70;
        let (back, tag) = round_trip(&skeleton);
        // 1.21.5 Skeleton saves only StrayConversionTime; FreezingTime is a
        // later version's key (V0 vanilla skeleton had none) and is ignored.
        assert!(tag.get("FreezingTime").is_none());
        assert_eq!(number(tag.get("StrayConversionTime")), Some(-1));
        assert_eq!((back.extra.counter, back.extra.counter2), (0, 0));
        (skeleton.extra.counter, skeleton.extra.counter2) = (140, 301);
        let (back, tag) = round_trip(&skeleton);
        assert!(tag.get("FreezingTime").is_none());
        assert_eq!(number(tag.get("StrayConversionTime")), Some(300));
        assert_eq!((back.extra.counter, back.extra.counter2), (0, 301));
        // Not converting: -1 in the conversion tag, and nothing starts on load.
        for (kind, affliction, conversion) in [
            ("minecraft:zombie", Some("InWaterTime"), "DrownedConversionTime"),
            ("minecraft:skeleton", None, "StrayConversionTime"),
        ] {
            let mut m = new(kind);
            (m.extra.counter, m.extra.counter2) = (-1, 0);
            let (back, tag) = round_trip(&m);
            match affliction {
                Some(key) => assert_eq!(number(tag.get(key)), Some(-1)),
                None => assert!(tag.get("FreezingTime").is_none()),
            }
            assert_eq!(number(tag.get(conversion)), Some(-1));
            let expected_counter = if kind == "minecraft:zombie" { -1 } else { 0 };
            assert_eq!(
                (back.extra.counter, back.extra.counter2),
                (expected_counter, 0)
            );
        }
        // A stale FreezingTime on a skeleton save is cleared.
        let stale = Tag::compound([("FreezingTime", Tag::Int(50))]);
        let saved = mob_to_nbt(&new("minecraft:skeleton"), [1; 4], Some(&stale), None);
        assert!(saved.get("FreezingTime").is_none());
        // A saved conversion time starts one: `startConversion`.
        let saved = Tag::compound([
            ("id", string("minecraft:zombie")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            ("InWaterTime", Tag::Int(600)),
            ("DrownedConversionTime", Tag::Int(300)),
        ]);
        let back = mob_from_nbt(&saved, &types, 4, None).unwrap();
        assert_eq!((back.extra.counter, back.extra.counter2), (600, 301));
    }
}

#[cfg(test)]
mod item_component_tests {
    use super::*;
    #[test]
    fn a_spawn_egg_beats_the_biome_variant() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let spawn = |kind: &str, id: u32| {
            let mut m = Mob::new(
                id,
                Arc::new(data.types[kind].clone()),
                Vec3::new(0.0, 4.0, 0.0),
                0.0,
            );
            // What `finalizeSpawn` leaves in a temperate biome.
            m.extra.variant = 0;
            m
        };
        let mut egg = crate::items::ItemStack::new("minecraft:chicken_spawn_egg", 1);
        egg.data_mut()
            .set_other("minecraft:chicken/variant", Some(string("minecraft:warm")));
        let mut hen = spawn("minecraft:chicken", 1);
        assert_eq!(hen.extra.variant, 0);
        apply_item_components(&mut hen, &egg);
        assert_eq!(hen.extra.variant, 1, "minecraft:warm, not the biome's");
        // MushroomCow.applyImplicitComponents: the egg's variant, and the
        // component the mob reports back.
        let mut egg = crate::items::ItemStack::new("minecraft:mooshroom_spawn_egg", 1);
        egg.data_mut().set_other(
            "minecraft:mooshroom/variant",
            Some(string("minecraft:brown")),
        );
        let mut mooshroom = spawn("minecraft:mooshroom", 3);
        apply_item_components(&mut mooshroom, &egg);
        let (id, variant) = crate::mobs::finalize::variant_component(&mooshroom).unwrap();
        assert_eq!(
            (id, variant.as_str()),
            ("minecraft:mooshroom/variant", "minecraft:brown")
        );
        // Sheep.applyImplicitComponents: the egg's colour over the mob's.
        let mut egg = crate::items::ItemStack::new("minecraft:sheep_spawn_egg", 1);
        egg.data_mut()
            .set_other("minecraft:sheep/color", Some(string("lime")));
        let mut sheep = spawn("minecraft:sheep", 2);
        apply_item_components(&mut sheep, &egg);
        assert_eq!(sheep.extra.color, 5, "lime, not the white it started as");
        // Shulker.applyImplicitComponents: the egg's colour over undyed.
        let mut egg = crate::items::ItemStack::new("minecraft:shulker_spawn_egg", 1);
        egg.data_mut()
            .set_other("minecraft:shulker/color", Some(string("red")));
        let mut shulker = spawn("minecraft:shulker", 4);
        apply_item_components(&mut shulker, &egg);
        assert_eq!(shulker.extra.color, 14, "red, not undyed");
        // Villager.applyImplicitComponents and
        // ZombieVillager.applyImplicitComponents: the variant component
        // overrides the type a command or egg horizon picked.
        for kind in ["minecraft:villager", "minecraft:zombie_villager"] {
            let mut m = spawn(kind, 5);
            assert_eq!(m.extra.variant, 0);
            let mut egg = crate::items::ItemStack::new(&format!("{kind}_spawn_egg"), 1);
            egg.data_mut().set_other(
                "minecraft:villager/variant",
                Some(string("minecraft:taiga")),
            );
            apply_item_components(&mut m, &egg);
            assert_eq!(m.extra.variant, 6, "{kind}: taiga type, not plains");
        }
        // ZombieNautilus.applyImplicitComponents: the egg carries the coral
        // variant over the temperate one the biome picked. Zombie nautiluses
        // are 26.3-only and absent from the 1.21.5 prepared data.
        if data.types.contains_key("minecraft:zombie_nautilus") {
            let mut egg = crate::items::ItemStack::new("minecraft:zombie_nautilus_spawn_egg", 1);
            egg.data_mut().set_other(
                "minecraft:zombie_nautilus/variant",
                Some(string("minecraft:warm")),
            );
            let mut nautilus = spawn("minecraft:zombie_nautilus", 4);
            apply_item_components(&mut nautilus, &egg);
            assert_eq!(nautilus.extra.variant, 1, "minecraft:warm, not temperate");
        }
    }

    /// `Fox.applyImplicitComponent` and `Frog.applyImplicitComponent`: the
    /// variant component alone decides the mob, `setVariant` from the egg.
    #[test]
    fn a_fox_or_frog_spawn_egg_picks_its_variant_component() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let spawn = |kind: &str, id: u32| {
            Mob::new(
                id,
                Arc::new(data.types[kind].clone()),
                Vec3::new(0.0, 4.0, 0.0),
                0.0,
            )
        };
        // A red fox, as a spawn in a forest leaves it.
        let mut fox = spawn("minecraft:fox", 1);
        assert_eq!(fox.extra.variant, 0);
        let mut egg = crate::items::ItemStack::new("minecraft:fox_spawn_egg", 1);
        egg.data_mut()
            .set_other("minecraft:fox/variant", Some(string("minecraft:snow")));
        apply_item_components(&mut fox, &egg);
        assert_eq!(fox.extra.variant, 1, "Fox.Variant.SNOW, not red");
        // A temperate frog, as a swamp spawn leaves it.
        let mut frog = spawn("minecraft:frog", 2);
        assert_eq!(frog.extra.variant, 0);
        let mut egg = crate::items::ItemStack::new("minecraft:frog_spawn_egg", 1);
        egg.data_mut()
            .set_other("minecraft:frog/variant", Some(string("minecraft:warm")));
        apply_item_components(&mut frog, &egg);
        assert_eq!(frog.extra.variant, 1, "minecraft:warm, not temperate");
        // An unknown name falls back to the codec's default, red.
        let mut egg = crate::items::ItemStack::new("minecraft:fox_spawn_egg", 1);
        egg.data_mut()
            .set_other("minecraft:fox/variant", Some(string("minecraft:temperate")));
        apply_item_components(&mut fox, &egg);
        assert_eq!(fox.extra.variant, 0, "unknown names read as red");
    }

    /// `Parrot.applyImplicitComponent` and `Rabbit.applyImplicitComponent`:
    /// the spawn egg's variant component sets `extra.variant`, a parrot
    /// ordinal or the legacy RabbitType id (99 for the killer bunny).
    #[test]
    fn a_parrot_or_rabbit_spawn_egg_picks_its_variant_component() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let spawn = |kind: &str, id: u32| {
            Mob::new(
                id,
                Arc::new(data.types[kind].clone()),
                Vec3::new(0.0, 4.0, 0.0),
                0.0,
            )
        };
        // A red and blue parrot, the first variant finalizeSpawn picks.
        let mut parrot = spawn("minecraft:parrot", 1);
        assert_eq!(parrot.extra.variant, 0);
        let mut egg = crate::items::ItemStack::new("minecraft:parrot_spawn_egg", 1);
        egg.data_mut()
            .set_other("minecraft:parrot/variant", Some(string("minecraft:gray")));
        apply_item_components(&mut parrot, &egg);
        assert_eq!(parrot.extra.variant, 4, "Parrot.Variant.GRAY");
        // An unknown name reads as the enum's default, red_blue.
        let mut egg = crate::items::ItemStack::new("minecraft:parrot_spawn_egg", 1);
        egg.data_mut().set_other(
            "minecraft:parrot/variant",
            Some(string("minecraft:temperate")),
        );
        apply_item_components(&mut parrot, &egg);
        assert_eq!(parrot.extra.variant, 0, "unknown names read as red_blue");
        // A brown rabbit, the default coat.
        let mut rabbit = spawn("minecraft:rabbit", 2);
        assert_eq!(rabbit.extra.variant, 0);
        let mut egg = crate::items::ItemStack::new("minecraft:rabbit_spawn_egg", 1);
        egg.data_mut().set_other(
            "minecraft:rabbit/variant",
            Some(string("minecraft:white_splotched")),
        );
        apply_item_components(&mut rabbit, &egg);
        assert_eq!(rabbit.extra.variant, 3, "Rabbit.Variant.WHITE_SPLOTCHED");
        // The killer bunny keeps its legacy id, 99.
        let mut egg = crate::items::ItemStack::new("minecraft:rabbit_spawn_egg", 1);
        egg.data_mut()
            .set_other("minecraft:rabbit/variant", Some(string("minecraft:evil")));
        apply_item_components(&mut rabbit, &egg);
        assert_eq!(rabbit.extra.variant, 99, "Rabbit.Variant.EVIL");
        // An unknown name reads as the legacy codec's default, brown.
        let mut egg = crate::items::ItemStack::new("minecraft:rabbit_spawn_egg", 1);
        egg.data_mut().set_other(
            "minecraft:rabbit/variant",
            Some(string("minecraft:temperate")),
        );
        apply_item_components(&mut rabbit, &egg);
        assert_eq!(rabbit.extra.variant, 0, "unknown names read as brown");
    }

    /// `Horse.applyImplicitComponent` and `Llama.applyImplicitComponent`: the
    /// `.../variant` component sets the coat colour. A horse's markings are
    /// the other half of the packed variant its spawn picked and stay.
    #[test]
    fn a_horse_or_llama_spawn_egg_picks_its_variant_component() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let spawn = |kind: &str, id: u32| {
            Mob::new(
                id,
                Arc::new(data.types[kind].clone()),
                Vec3::new(0.0, 4.0, 0.0),
                0.0,
            )
        };
        // A black horse (Horse.Variant.BLACK, 4) with a white field (markings
        // 2), as a spawn in a plains leaves it.
        let mut horse = spawn("minecraft:horse", 1);
        (horse.extra.variant, horse.extra.variant2) = (4, 2);
        let mut egg = crate::items::ItemStack::new("minecraft:horse_spawn_egg", 1);
        egg.data_mut().set_other(
            "minecraft:horse/variant",
            Some(string("minecraft:dark_brown")),
        );
        apply_item_components(&mut horse, &egg);
        assert_eq!(horse.extra.variant, 6, "Horse.Variant.DARK_BROWN");
        assert_eq!(
            horse.extra.variant2, 2,
            "the markings the spawn picked stay"
        );
        // `Horse.get(DataComponents.HORSE_VARIANT)` reports it back.
        let (id, variant) = crate::mobs::finalize::variant_component(&horse).unwrap();
        assert_eq!(
            (id, variant.as_str()),
            ("minecraft:horse/variant", "minecraft:dark_brown")
        );
        // The save keeps the packed `Variant` int and gains no `variant` name,
        // which only `VariantUtils.writeVariant` species store.
        let tag = mob_to_nbt(&horse, [1, 2, 3, 4], None, None);
        assert_eq!(tag.get("variant"), None);
        assert!(
            matches!(tag.get("Variant"), Some(Tag::Int(v)) if *v == 6 | 2 << 8),
            "colour 6 and markings 2 packed"
        );
        // A llama, as a spawn in a plains leaves it: creamy.
        let mut egg = crate::items::ItemStack::new("minecraft:llama_spawn_egg", 1);
        egg.data_mut()
            .set_other("minecraft:llama/variant", Some(string("minecraft:gray")));
        let mut llama = spawn("minecraft:llama", 2);
        assert_eq!(llama.extra.variant, 0);
        apply_item_components(&mut llama, &egg);
        assert_eq!(llama.extra.variant, 3, "Llama.Variant.GRAY");
        // TraderLlama inherits the llama's arm.
        let mut trader = spawn("minecraft:trader_llama", 3);
        apply_item_components(&mut trader, &egg);
        assert_eq!(trader.extra.variant, 3, "the trader llama reads it too");
    }

    /// `EntityType.updateCustomEntityTag`: the egg's `entity_data` on the mob it
    /// spawned, when the type is its own — the mob's compound, the data merged
    /// over it and loaded back, as the spawn egg site does it.
    #[test]
    fn a_spawn_eggs_entity_data_reaches_the_mob_it_spawned() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let types: HashMap<String, Arc<MobType>> = data
            .types
            .iter()
            .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
            .collect();
        let egg = |entity_data: Option<Tag>| {
            let mut egg = crate::items::ItemStack::new("minecraft:zombie_spawn_egg", 1);
            if let Some(data) = entity_data {
                egg.data_mut()
                    .set_other("minecraft:entity_data", Some(data));
            }
            egg
        };
        let spawn = |stack: &crate::items::ItemStack| {
            let mut m = Mob::new(
                2,
                types["minecraft:zombie"].clone(),
                Vec3::new(0.0, 4.0, 0.0),
                0.0,
            );
            apply_item_components(&mut m, stack);
            let Some(data) =
                crate::block_entity_item::spawn_egg_entity_data(stack, &m.kind.id, false)
            else {
                return m;
            };
            let tag = crate::data_cmd::merged(&mob_to_nbt(&m, [1, 2, 3, 4], None, None), data);
            mob_from_nbt(&tag, &types, 2, None).unwrap()
        };
        // `entity_data={NoAI:1b}`: no id, so the egg's own type holds the data.
        assert!(spawn(&egg(Some(Tag::compound([("NoAI", Tag::Byte(1))])))).no_ai);
        // `entity_data.id` names another type: the egg's own type, data skipped.
        let other = spawn(&egg(Some(Tag::compound([
            ("id", string("minecraft:pig")),
            ("NoAI", Tag::Byte(1)),
        ]))));
        assert_eq!(other.kind.id.as_str(), "minecraft:zombie");
        assert!(!other.no_ai);
        // A plain egg is unchanged.
        assert!(!spawn(&egg(None)).no_ai);
    }
}

#[cfg(test)]
mod fireball_nbt_tests {
    use super::*;
    #[test]
    fn a_fireball_round_trips_its_flight() {
        let raw = Tag::compound([
            ("id", Tag::String("minecraft:fireball".into())),
            ("Pos", doubles(&[1.0, 70.0, -2.5])),
            ("Motion", doubles(&[0.0, -0.5, 1.0])),
            ("ExplosionPower", Tag::Byte(4)),
            ("acceleration_power", Tag::Double(0.0f64.to_bits())),
        ]);
        let p = fireball_from_nbt(&raw, None).unwrap();
        assert_eq!(p.kind, ProjectileKind::LargeFireball { power: 4 });
        assert_eq!((p.velocity.z, p.acceleration), (1.0, 0.0));
        let back = fireball_to_nbt(&p, [1, 2, 3, 4], None, None).unwrap();
        assert_eq!(number(back.get("ExplosionPower")), Some(4));
        assert_eq!(float(back.get("acceleration_power")), Some(0.0));
        // Projectile.addAdditionalSaveData: no LeftOwner unless set, HasBeenShot always.
        assert!(back.get("LeftOwner").is_none());
        assert_eq!(number(back.get("HasBeenShot")), Some(0));
        assert_eq!(
            read_doubles::<3>(back.get("Motion")),
            Some([0.0, -0.5, 1.0])
        );
        // A default fireball keeps vanilla's power and acceleration.
        let plain = Tag::compound([
            ("id", Tag::String("minecraft:fireball".into())),
            ("Pos", doubles(&[0.0, 0.0, 0.0])),
        ]);
        let p = fireball_from_nbt(&plain, None).unwrap();
        assert_eq!(
            (p.kind, p.acceleration),
            (ProjectileKind::LargeFireball { power: 1 }, 0.1)
        );
        // `/summon` and a saved world give back both wind charges.
        for (id, kind) in [
            ("minecraft:wind_charge", ProjectileKind::WindCharge),
            (
                "minecraft:breeze_wind_charge",
                ProjectileKind::BreezeWindCharge,
            ),
        ] {
            let tag = Tag::compound([
                ("id", Tag::String(id.into())),
                ("Pos", doubles(&[0.0, 0.0, 0.0])),
            ]);
            assert_eq!(fireball_from_nbt(&tag, None).unwrap().kind, kind);
        }
    }

    /// `Fireball.addAdditionalSaveData` / `readAdditionalSaveData`: both fireballs save
    /// `Item`, a fire charge by default, and a loaded one stays, as one item.
    #[test]
    fn a_fireball_saves_its_item() {
        let item_of = |tag: &Tag| {
            let item = tag.get("Item").and_then(item_from_nbt).unwrap();
            (item.item.to_string(), item.count)
        };
        for id in ["minecraft:fireball", "minecraft:small_fireball"] {
            let plain = Tag::compound([
                ("id", Tag::String(id.into())),
                ("Pos", doubles(&[0.0, 0.0, 0.0])),
            ]);
            let p = fireball_from_nbt(&plain, None).unwrap();
            let back = fireball_to_nbt(&p, [1, 2, 3, 4], None, Some(&plain)).unwrap();
            assert_eq!(
                item_of(&back),
                ("minecraft:fire_charge".to_owned(), 1),
                "{id}"
            );
            // A loaded item stays, as a single one, on the entity itself.
            let mut loaded = plain.clone();
            put(
                &mut loaded,
                "Item",
                item_to_nbt(&crate::items::ItemStack::new("minecraft:diamond", 5)),
            );
            let p = fireball_from_nbt(&loaded, None).unwrap();
            let held = p.item.as_ref().unwrap();
            assert_eq!((&*held.item, held.count), ("minecraft:diamond", 1), "{id}");
            // `addAdditionalSaveData` writes `getItem()`: the item in the
            // compound it was loaded from does not replace the one it holds,
            // which is what `/data get` and the chunk save then report.
            let mut stale = plain.clone();
            put(
                &mut stale,
                "Item",
                item_to_nbt(&crate::items::ItemStack::new("minecraft:stone", 8)),
            );
            let back = fireball_to_nbt(&p, [1, 2, 3, 4], None, Some(&stale)).unwrap();
            assert_eq!(item_of(&back), ("minecraft:diamond".to_owned(), 1), "{id}");
            // An empty one falls back to the fire charge.
            let mut empty = plain.clone();
            put(
                &mut empty,
                "Item",
                item_to_nbt(&crate::items::ItemStack::new("minecraft:air", 1)),
            );
            let p = fireball_from_nbt(&empty, None).unwrap();
            let back = fireball_to_nbt(&p, [1, 2, 3, 4], None, Some(&empty)).unwrap();
            assert_eq!(
                item_of(&back),
                ("minecraft:fire_charge".to_owned(), 1),
                "{id}"
            );
        }
        // The wind charges are not `Fireball`s: they save no item.
        let wind = Tag::compound([
            ("id", Tag::String("minecraft:wind_charge".into())),
            ("Pos", doubles(&[0.0, 0.0, 0.0])),
        ]);
        let p = fireball_from_nbt(&wind, None).unwrap();
        let back = fireball_to_nbt(&p, [1, 2, 3, 4], None, Some(&wind)).unwrap();
        assert!(back.get("Item").is_none());
    }

    #[test]
    fn a_summoned_potion_flies_as_the_item_its_compound_names() {
        // `ThrowableItemProjectile.getDefaultItem`: the item its entity type is
        // named after, so a bare summon is a splash potion with no effects and
        // the chunk saves it (ThrowableProjectile is not transient).
        for id in ["minecraft:splash_potion", "minecraft:lingering_potion"] {
            let bare = Tag::compound([
                ("id", Tag::String(id.into())),
                ("Pos", doubles(&[24.5, 216.0, 24.5])),
            ]);
            let p = throwable_from_nbt(&bare, None).unwrap();
            assert_eq!(p.kind.id(), id);
            assert_eq!(
                p.kind,
                ProjectileKind::Potion(
                    Box::new(crate::items::ItemStack::new(id, 1)),
                    id == "minecraft:lingering_potion"
                )
            );
            assert!(saved_with_chunk(&p));
            let tag = throwable_to_nbt(&p, [1; 4], None, None).unwrap();
            let item = tag.get("Item").and_then(item_from_nbt).unwrap();
            assert_eq!((&*item.item, item.count), (id, 1));
            assert_eq!(item.potion(), None);
        }
        // `readAdditionalSaveData`: the `Item` it flies as, `potion_contents`
        // and all, so what it splashes is the potion's.
        let harming = Tag::compound([
            ("id", Tag::String("minecraft:splash_potion".into())),
            ("Pos", doubles(&[24.5, 216.0, 24.5])),
            (
                "Item",
                item_to_nbt(
                    &crate::items::ItemStack::new("minecraft:splash_potion", 1)
                        .with_potion("minecraft:harming"),
                ),
            ),
        ]);
        let p = throwable_from_nbt(&harming, None).unwrap();
        let ProjectileKind::Potion(stack, _) = &p.kind else {
            panic!("a potion");
        };
        assert_eq!(stack.potion(), Some("minecraft:harming"));
        // The stack stays in the tag it was loaded from.
        let tag = throwable_to_nbt(&p, [1; 4], None, Some(&harming)).unwrap();
        let item = tag.get("Item").and_then(item_from_nbt).unwrap();
        assert_eq!(item.potion(), Some("minecraft:harming"));
        // A lingering potion is its own entity type.
        let lingering = Tag::compound([
            ("id", Tag::String("minecraft:lingering_potion".into())),
            ("Pos", doubles(&[0.0, 64.0, 0.0])),
            (
                "Item",
                item_to_nbt(
                    &crate::items::ItemStack::new("minecraft:lingering_potion", 1)
                        .with_potion("minecraft:poison"),
                ),
            ),
        ]);
        let p = throwable_from_nbt(&lingering, None).unwrap();
        assert_eq!(p.kind.id(), "minecraft:lingering_potion");
    }

    #[test]
    fn wind_charges_in_flight_are_saved_and_read_back() {
        // vanilla 26.3 saves them (`Entity.shouldBeSaved` is true; the round
        // trip of a vanilla world lost all four before this).
        for id in ["minecraft:wind_charge", "minecraft:breeze_wind_charge"] {
            let saved = Tag::compound([
                ("id", Tag::String(id.into())),
                ("Pos", doubles(&[4.5, 80.0, 10.5])),
                ("NoGravity", Tag::Byte(1)),
                ("acceleration_power", Tag::Double(0.1_f64.to_bits())),
            ]);
            let p = fireball_from_nbt(&saved, None).unwrap();
            assert_eq!(p.kind.id(), id);
            assert!(saved_with_chunk(&p), "{id}");
            let tag = fireball_to_nbt(&p, [1; 4], None, Some(&saved)).unwrap();
            assert_eq!(kind(&tag).as_deref(), Some(id));
            assert_eq!(tag.get("NoGravity"), Some(&Tag::Byte(1)));
        }
    }

    #[test]
    fn a_lingering_potion_keeps_its_type_whatever_item_it_flies_as() {
        // `/summon minecraft:lingering_potion ~ ~ ~ {Item:{id:"minecraft:splash_potion"}}`
        // is a `ThrownLingeringPotion` in vanilla and stays one when saved.
        let tag = Tag::compound([
            ("id", Tag::String("minecraft:lingering_potion".into())),
            ("Pos", doubles(&[24.5, 80.0, 8.5])),
            (
                "Item",
                item_to_nbt(&crate::items::ItemStack::new("minecraft:splash_potion", 1)),
            ),
        ]);
        let p = throwable_from_nbt(&tag, None).unwrap();
        assert_eq!(p.kind.id(), "minecraft:lingering_potion");
        let back = throwable_to_nbt(&p, [1; 4], None, Some(&tag)).unwrap();
        assert_eq!(kind(&back).as_deref(), Some("minecraft:lingering_potion"));
        let item = back.get("Item").and_then(item_from_nbt).unwrap();
        assert_eq!(&*item.item, "minecraft:splash_potion");
    }

    #[test]
    fn a_summoned_painting_or_frame_has_no_block_pos_and_sits_at_its_position() {
        // BlockAttachedEntity.setPos: the block holding the summon position.
        let painting = Tag::compound([
            ("id", Tag::String("minecraft:painting".into())),
            ("Pos", doubles(&[28.5, 80.0, 6.5])),
            ("variant", Tag::String("minecraft:kebab".into())),
            ("facing", Tag::Byte(3)),
        ]);
        assert_eq!(
            painting_from_nbt(&painting),
            Some(([28, 80, 6], 3, "minecraft:kebab".to_string()))
        );
        let frame = Tag::compound([
            ("id", Tag::String("minecraft:item_frame".into())),
            ("Pos", doubles(&[-0.5, 80.0, 6.5])),
            ("Facing", Tag::Byte(1)),
        ]);
        assert_eq!(item_frame_from_nbt(&frame, 1).unwrap().pos, [-1, 80, 6]);
    }

    #[test]
    fn a_named_frame_drops_with_its_custom_name() {
        // `ItemFrame.getFrameItemStackWithData`: the frame item, then
        // `DataComponents.CUSTOM_NAME` from `getCustomName`. Glow frames
        // share it through `GlowItemFrame.getFrameItemStack`.
        for id in ["minecraft:item_frame", "minecraft:glow_item_frame"] {
            let tag = Tag::compound([
                ("id", string(id)),
                ("Pos", doubles(&[0.5, 64.0, 0.5])),
                ("Facing", Tag::Byte(2)),
                ("CustomName", string("Gallery")),
            ]);
            let frame = item_frame_from_nbt(&tag, 1).unwrap();
            let stack = frame.item_stack_with_data();
            assert_eq!(&*stack.item, id);
            assert_eq!(stack.count, 1);
            assert_eq!(stack.custom_name().as_deref(), Some("Gallery"));
            let saved = item_frame_to_nbt(&frame, [1, 2, 3, 4], None);
            assert_eq!(text(saved.get("CustomName")).as_deref(), Some("Gallery"));
        }
        let bare = Tag::compound([
            ("id", string("minecraft:item_frame")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            ("Facing", Tag::Byte(3)),
        ]);
        let frame = item_frame_from_nbt(&bare, 2).unwrap();
        assert!(frame.custom_name.is_none());
        assert!(frame.item_stack_with_data().custom_name().is_none());
        assert!(
            item_frame_to_nbt(&frame, [1, 2, 3, 4], Some(&bare))
                .get("CustomName")
                .is_none()
        );
    }

    #[test]
    fn projectile_shot_flag_round_trips_independently_of_age() {
        for id in [
            "minecraft:snowball",
            "minecraft:fireball",
            "minecraft:llama_spit",
            "minecraft:shulker_bullet",
        ] {
            for shot in [0, 1] {
                let raw = Tag::compound([
                    ("id", Tag::String(id.into())),
                    ("Pos", doubles(&[1.0, 70.0, 2.0])),
                    ("HasBeenShot", Tag::Byte(shot)),
                ]);
                let mut p = throwable_from_nbt(&raw, None)
                    .or_else(|| fireball_from_nbt(&raw, None))
                    .or_else(|| spit_or_bullet_from_nbt(&raw, None))
                    .unwrap();
                assert_eq!(p.has_been_shot, shot != 0);
                for age in [0, 12] {
                    p.age = age;
                    let tag = throwable_to_nbt(&p, [1, 2, 3, 4], None, Some(&raw))
                        .or_else(|| fireball_to_nbt(&p, [1, 2, 3, 4], None, Some(&raw)))
                        .or_else(|| spit_or_bullet_to_nbt(&p, [1, 2, 3, 4], None, None, Some(&raw)))
                        .unwrap();
                    assert_eq!(number(tag.get("HasBeenShot")), Some(i64::from(shot)));
                }
            }
        }
    }

    #[test]
    fn shulker_bullet_round_trips_its_target_direction_steps_and_motion() {
        let player = [5, 6, 7, 8];
        let target = [9, 10, 11, 12];
        let mut p = Projectile::new(
            ProjectileKind::ShulkerBullet {
                target: Some(Who::Mob(42)),
                dir: Some(3),
                steps: 27,
                delta: [0.15, -0.03, 0.06],
                seed: 0,
            },
            Vec3::new(1.5, 70.0, -2.5),
            Some(Who::Mob(7)),
        );
        p.velocity = Vec3::new(0.1, 0.2, 0.3);
        (p.left_owner, p.has_been_shot) = (true, true);
        p.owner_uuid = Some([1, 2, 3, 4]);
        assert!(saved_with_chunk(&p), "a bullet with a target saves");
        let tag = spit_or_bullet_to_nbt(
            &p,
            [1, 2, 3, 4],
            Some([1, 2, 3, 4]),
            Some(target),
            None,
        )
        .unwrap();
        assert_eq!(kind(&tag).as_deref(), Some("minecraft:shulker_bullet"));
        assert_eq!(uuid_from_tag(tag.get("Target")), Some(target));
        assert_eq!(tag.get("Dir"), Some(&Tag::Byte(3)));
        assert_eq!(number(tag.get("Steps")), Some(27));
        assert_eq!(float(tag.get("TXD")), Some(0.15));
        assert_eq!(float(tag.get("TYD")), Some(-0.03));
        assert_eq!(float(tag.get("TZD")), Some(0.06));
        assert_eq!(uuid_from_tag(tag.get("Owner")), Some([1, 2, 3, 4]));
        let back = spit_or_bullet_from_nbt_with(&tag, Some(player), |u| {
            (u == target).then_some(42)
        })
        .unwrap();
        let ProjectileKind::ShulkerBullet {
            target: got_target,
            dir,
            steps,
            delta,
            ..
        } = back.kind
        else {
            panic!("not a bullet");
        };
        assert_eq!((got_target, dir, steps), (Some(Who::Mob(42)), Some(3), 27));
        assert_eq!(delta, [0.15, -0.03, 0.06]);
        assert_eq!(back.owner_uuid, Some([1, 2, 3, 4]));
        assert!(back.left_owner && back.has_been_shot);
        assert_eq!(back.velocity, Vec3::new(0.1, 0.2, 0.3));

        // A player Target resolves without a mob resolver.
        let mut player_raw = Tag::compound([
            ("id", string("minecraft:shulker_bullet")),
            ("Pos", doubles(&[0.5, 70.0, 0.5])),
            ("Target", Tag::IntArray(player.to_vec())),
        ]);
        let back = spit_or_bullet_from_nbt(&player_raw, Some(player)).unwrap();
        assert!(matches!(
            back.kind,
            ProjectileKind::ShulkerBullet {
                target: Some(Who::Player),
                dir: None,
                steps: 0,
                ..
            }
        ));
        // `Direction.LEGACY_ID_CODEC` wraps a byte by abs(value % 6).
        for (byte, want) in [(6i8, 0u8), (-1, 1), (7, 1)] {
            put(
                &mut player_raw,
                "Dir",
                Tag::Byte(byte),
            );
            let back = spit_or_bullet_from_nbt(&player_raw, None).unwrap();
            assert!(matches!(
                back.kind,
                ProjectileKind::ShulkerBullet { dir: Some(d), .. } if d == want
            ));
        }
        // Saving without a target or direction removes them (and a target-less
        // bullet still saves).
        let tag = spit_or_bullet_to_nbt(
            &Projectile::new(
                ProjectileKind::ShulkerBullet {
                    target: None,
                    dir: None,
                    steps: 0,
                    delta: [0.0; 3],
                    seed: 0,
                },
                Vec3::ZERO,
                None,
            ),
            [1; 4],
            None,
            None,
            Some(&player_raw),
        )
        .unwrap();
        assert!(tag.get("Target").is_none());
        assert!(tag.get("Dir").is_none());
        assert_eq!(number(tag.get("Steps")), Some(0));
    }

    #[test]
    fn thrown_item_projectiles_round_trip_their_flight_item_and_owner() {
        let player = Some([5, 6, 7, 8]);
        for (kind, id) in [
            (ProjectileKind::Snowball, "minecraft:snowball"),
            (ProjectileKind::Egg, "minecraft:egg"),
            (ProjectileKind::EnderPearl, "minecraft:ender_pearl"),
        ] {
            let mut p =
                Projectile::new(kind.clone(), Vec3::new(1.5, 70.0, -2.5), Some(Who::Player));
            (p.velocity, p.left_owner, p.age) = (Vec3::new(0.3, -0.1, 1.2), true, 4);
            p.has_been_shot = true;
            [p.yaw, p.pitch] = [30.0, -10.0];
            let tag = throwable_to_nbt(&p, [1, 2, 3, 4], player, None).unwrap();
            assert_eq!(super::kind(&tag).as_deref(), Some(id));
            // ThrowableItemProjectile: the item it flies as, by its default.
            let item = tag.get("Item").and_then(item_from_nbt).unwrap();
            assert_eq!((&*item.item, item.count), (id, 1));
            assert_eq!(number(tag.get("HasBeenShot")), Some(1));
            assert_eq!(uuid_from_tag(tag.get("Owner")), player);
            let back = throwable_from_nbt(&tag, player).unwrap();
            assert_eq!((back.kind, back.owner), (kind, Some(Who::Player)));
            assert_eq!((back.position, back.velocity), (p.position, p.velocity));
            assert_eq!(
                ([back.yaw, back.pitch], back.left_owner),
                ([30.0, -10.0], true)
            );
            // an owner who is not here keeps their UUID through a moved resave.
            let mut away = throwable_from_nbt(&tag, Some([9; 4])).unwrap();
            assert_eq!((away.owner, away.owner_uuid), (None, player));
            away.position.y += 3.0;
            let resaved = throwable_to_nbt(&away, [1; 4], away.owner_uuid, None).unwrap();
            assert_eq!(uuid_from_tag(resaved.get("Owner")), player);
        }
        // the chunk saves arrows, fireballs, wind charges, tridents and these,
        // and so takes them with it.
        let kinds = [
            (ProjectileKind::SmallFireball, true),
            (ProjectileKind::Snowball, true),
            (ProjectileKind::WindCharge, true),
            (ProjectileKind::BreezeWindCharge, true),
            (ProjectileKind::Trident, true),
        ];
        for (kind, saved) in kinds {
            let p = Projectile::new(kind, Vec3::ZERO, None);
            assert_eq!(saved_with_chunk(&p), saved, "{:?}", p.kind);
        }
        // a loaded item stays, and a new projectile leaves LeftOwner out.
        let raw = Tag::compound([
            ("id", Tag::String("minecraft:egg".into())),
            ("Pos", doubles(&[0.0, 64.0, 0.0])),
            (
                "Item",
                item_to_nbt(&crate::items::ItemStack::new("minecraft:blue_egg", 1)),
            ),
        ]);
        let egg = throwable_from_nbt(&raw, None).unwrap();
        let tag = throwable_to_nbt(&egg, [1; 4], None, Some(&raw)).unwrap();
        let item = tag.get("Item").and_then(item_from_nbt).unwrap();
        assert_eq!(&*item.item, "minecraft:blue_egg");
        assert!(tag.get("LeftOwner").is_none() && tag.get("Owner").is_none());
        assert_eq!(number(tag.get("HasBeenShot")), Some(0));
        let wind = Projectile::new(ProjectileKind::WindCharge, Vec3::ZERO, None);
        assert!(throwable_to_nbt(&wind, [1; 4], None, None).is_none());
        // NoGravity is loaded and saved again (a summoned pearl that floats).
        let floating = Tag::compound([
            ("id", Tag::String("minecraft:ender_pearl".into())),
            ("Pos", doubles(&[0.0, 64.0, 0.0])),
            ("NoGravity", Tag::Byte(1)),
        ]);
        let pearl = throwable_from_nbt(&floating, None).unwrap();
        assert!(pearl.no_gravity);
        let tag = throwable_to_nbt(&pearl, [1; 4], None, None).unwrap();
        assert_eq!(number(tag.get("NoGravity")), Some(1));
        assert!(
            throwable_to_nbt(&egg, [1; 4], None, None)
                .unwrap()
                .get("NoGravity")
                .is_none()
        );
    }
    /// `WitherSkull`: Entity + Projectile + `acceleration_power` +
    /// `dangerous`; no `Item` or `ExplosionPower` (it is no `Fireball`).
    #[test]
    fn a_wither_skull_round_trips_dangerous_and_hurting_projectile_fields() {
        for dangerous in [false, true] {
            let raw = Tag::compound([
                ("id", string("minecraft:wither_skull")),
                ("Pos", doubles(&[1.0, 70.0, -2.5])),
                ("Motion", doubles(&[0.2, 0.0, -0.1])),
                ("dangerous", Tag::Byte(i8::from(dangerous))),
                ("acceleration_power", Tag::Double(0.25_f64.to_bits())),
                ("Owner", Tag::IntArray(vec![5, 6, 7, 8])),
                ("LeftOwner", Tag::Byte(1)),
                ("HasBeenShot", Tag::Byte(1)),
            ]);
            let p = fireball_from_nbt(&raw, None).unwrap();
            assert_eq!(p.kind, ProjectileKind::WitherSkull { dangerous });
            assert_eq!(p.acceleration, 0.25);
            assert!(p.item.is_none() && p.arrow.is_none());
            assert!(saved_with_chunk(&p));
            let tag =
                fireball_to_nbt(&p, [1, 2, 3, 4], Some([5, 6, 7, 8]), Some(&raw)).unwrap();
            assert_eq!(kind(&tag).as_deref(), Some("minecraft:wither_skull"));
            assert_eq!(tag.get("dangerous"), Some(&Tag::Byte(i8::from(dangerous))));
            assert_eq!(float(tag.get("acceleration_power")), Some(0.25));
            assert_eq!(tag.get("Owner"), Some(&Tag::IntArray(vec![5, 6, 7, 8])));
            assert_eq!(tag.get("LeftOwner"), Some(&Tag::Byte(1)));
            assert_eq!(number(tag.get("HasBeenShot")), Some(1));
            assert!(tag.get("Item").is_none());
            assert!(tag.get("ExplosionPower").is_none());
            let back = fireball_from_nbt(&tag, None).unwrap();
            assert_eq!(back.kind, ProjectileKind::WitherSkull { dangerous });
            assert_eq!(back.acceleration, 0.25);
            assert_eq!(back.owner_uuid, Some([5, 6, 7, 8]));
            assert!(back.left_owner && back.has_been_shot);
        }
        // A summoned/fresh skull saves `dangerous:0b` and the default 0.1.
        let plain = fireball_from_nbt(
            &Tag::compound([
                ("id", string("minecraft:wither_skull")),
                ("Pos", doubles(&[0.0, 64.0, 0.0])),
            ]),
            None,
        )
        .unwrap();
        assert_eq!(plain.kind, ProjectileKind::WitherSkull { dangerous: false });
        assert_eq!(plain.acceleration, 0.1);
        let tag = fireball_to_nbt(&plain, [1, 2, 3, 4], None, None).unwrap();
        assert_eq!(tag.get("dangerous"), Some(&Tag::Byte(0)));
        assert_eq!(float(tag.get("acceleration_power")), Some(0.1));
        assert!(tag.get("Owner").is_none() && tag.get("LeftOwner").is_none());
        assert_eq!(number(tag.get("HasBeenShot")), Some(0));
        assert!(tag.get("Item").is_none() && tag.get("ExplosionPower").is_none());
    }

    /// A loaded small fireball keeps `Fire:20s` and `Invulnerable:1b` on save
    /// even though `p.age` is 0: `Base` preserves the loaded raw values.
    #[test]
    fn a_small_fireball_keeps_loaded_fire_and_invulnerable_when_saved() {
        let raw = Tag::compound([
            ("id", string("minecraft:small_fireball")),
            ("Pos", doubles(&[1.0, 70.0, -2.5])),
            ("Fire", Tag::Short(20)),
            ("Invulnerable", Tag::Byte(1)),
        ]);
        let p = fireball_from_nbt(&raw, None).unwrap();
        assert_eq!(p.age, 0);
        let tag = fireball_to_nbt(&p, [1, 2, 3, 4], None, Some(&raw)).unwrap();
        assert_eq!(kind(&tag).as_deref(), Some("minecraft:small_fireball"));
        assert_eq!(number(tag.get("Fire")), Some(20));
        assert_eq!(number(tag.get("Invulnerable")), Some(1));
    }
}

#[cfg(test)]
mod villager_codec_tests {
    use super::*;

    fn villager_types() -> HashMap<String, Arc<MobType>> {
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let def = Arc::make_mut(&mut kind);
        def.id = "minecraft:villager".into();
        def.species = crate::mobs::Species::Villager;
        [("minecraft:villager".into(), kind)].into()
    }

    fn load_villager(snbt: &str, id: u32) -> Mob {
        let tag = horizon_world::nbt::parse_snbt(snbt).unwrap().0;
        mob_from_nbt(&tag, &villager_types(), id, None).unwrap()
    }

    /// `Entity.load` clamps a saved position to the world's limits (#18360).
    #[test]
    fn loaded_positions_are_clamped_to_the_world_limits() {
        let tag = Tag::compound([("Pos", doubles(&[40_000_000.0, -30_000_000.0, 3.0000512e7]))]);
        assert_eq!(
            position(&tag),
            Some(Vec3::new(30_000_512.0, -20_000_000.0, 30_000_512.0))
        );
        assert_eq!(
            clamp_loaded_position([-40_000_000.0, 30_000_000.0, 0.0]),
            [-30_000_512.0, 20_000_000.0, 0.0]
        );
    }

    /// `Villager.readAdditionalSaveData` reads `RestocksToday` unconditionally:
    /// a save carrying only that field keeps the day's restock count (#23332).
    #[test]
    fn a_lone_restocks_today_survives_a_load() {
        let mob = load_villager(
            r#"{id:"minecraft:villager",Pos:[0.0d,64.0d,0.0d],RestocksToday:5}"#,
            7,
        );
        let trade = mob.extra.trade.as_ref().expect("trade from RestocksToday");
        assert_eq!(trade.restocks_today, 5);
        assert!(trade.unset);
        let saved = mob_to_nbt(&mob, [0; 4], None, None);
        assert_eq!(saved.get("RestocksToday"), Some(&Tag::Int(5)));
    }

    /// `AbstractVillager.addAdditionalSaveData` writes `Offers` only when the
    /// offers are not null: a loaded compound's stale `Offers` is removed when
    /// the offers became unset.
    #[test]
    fn cleared_offers_leave_no_offers_key_on_save() {
        let loaded = horizon_world::nbt::parse_snbt(
            r#"{id:"minecraft:villager",Pos:[0.0d,64.0d,0.0d],
                Offers:{Recipes:[{buy:{id:"minecraft:emerald",count:4},sell:{id:"minecraft:glass",count:3}}]}}"#,
        )
        .unwrap()
        .0;
        let mut mob = mob_from_nbt(&loaded, &villager_types(), 7, None).unwrap();
        let trade = mob.extra.trade.as_mut().unwrap();
        assert!(!trade.unset && trade.offers.len() == 1);
        trade.offers.clear();
        trade.unset = true;
        let saved = mob_to_nbt(&mob, [0; 4], Some(&loaded), None);
        assert_eq!(saved.get("Offers"), None, "{saved:?}");
    }

    /// `MerchantOffers.CODEC`: a malformed recipe is dropped, the good ones
    /// survive; a non-list or absent `Recipes` is the empty list; only a
    /// non-compound offers tag is null.
    #[test]
    fn a_malformed_recipe_is_dropped_from_the_offers_list() {
        let valid = r#"{buy:{id:"minecraft:emerald",count:4},sell:{id:"minecraft:glass",count:3}}"#;
        let bad = r#"{buy:{id:"minecraft:emerald",count:4}}"#;
        let load = |recipes: &str| {
            load_villager(
                &format!(
                    r#"{{id:"minecraft:villager",Pos:[0.0d,64.0d,0.0d],Offers:{{Recipes:[{recipes}]}}}}"#
                ),
                7,
            )
        };
        let mob = load(&format!("{valid},{bad},{valid}"));
        let trade = mob.extra.trade.as_ref().expect("trade");
        assert!(!trade.unset, "{trade:?}");
        assert_eq!(trade.offers.len(), 2);

        let mob = load(bad);
        let trade = mob.extra.trade.as_ref().expect("trade");
        assert!(!trade.unset && trade.offers.is_empty(), "{trade:?}");
        let saved = mob_to_nbt(&mob, [0; 4], None, None);
        assert_eq!(
            saved.get("Offers"),
            Some(&Tag::Compound(Default::default()))
        );

        for tag in [
            r#"{id:"minecraft:villager",Pos:[0.0d,64.0d,0.0d],Offers:{Recipes:"many"}}"#,
            r#"{id:"minecraft:villager",Pos:[0.0d,64.0d,0.0d],Offers:{}}"#,
        ] {
            let mob = load_villager(tag, 7);
            let trade = mob.extra.trade.as_ref().expect("trade");
            assert!(!trade.unset && trade.offers.is_empty(), "{trade:?}");
        }

        let mob = load_villager(
            r#"{id:"minecraft:villager",Pos:[0.0d,64.0d,0.0d],Offers:3}"#,
            7,
        );
        assert!(mob.extra.trade.as_ref().unwrap().unset);
    }

    /// `GlobalPos.CODEC` saves the dimension with the position: a job site in
    /// the nether is written back with its own dimension, not the overworld.
    #[test]
    fn brain_memory_dimensions_round_trip() {
        let global_pos = |dimension: &str, pos: [i32; 3]| {
            Tag::compound([(
                "value",
                Tag::compound([
                    ("dimension", string(dimension)),
                    ("pos", Tag::IntArray(pos.to_vec())),
                ]),
            )])
        };
        let tag = Tag::compound([
            ("id", string("minecraft:villager")),
            ("Pos", doubles(&[0.0, 64.0, 0.0])),
            (
                "Brain",
                Tag::compound([(
                    "memories",
                    Tag::compound([(
                        "minecraft:job_site",
                        global_pos("minecraft:the_nether", [1, 2, 3]),
                    )]),
                )]),
            ),
        ]);
        let mob = mob_from_nbt(&tag, &villager_types(), 7, None).unwrap();
        assert_eq!(mob.extra.home, Some([1, 2, 3]));
        let saved = mob_to_nbt(&mob, [0; 4], None, None);
        let memories = saved.get("Brain").and_then(|b| b.get("memories")).unwrap();
        let value = memories
            .get("minecraft:job_site")
            .and_then(|j| j.get("value"))
            .unwrap();
        assert_eq!(
            value
                .get("dimension")
                .and_then(|d| text(Some(d)))
                .as_deref(),
            Some("minecraft:the_nether")
        );
        assert_eq!(value.get("pos"), Some(&Tag::IntArray(vec![1, 2, 3])));
    }

    /// A saved `angry_at` naming a UUID other than the single player is kept
    /// as an entity reference beside the `Who::Mob(0)` sentinel and written
    /// back unchanged; the single player's UUID reads as `Who::Player`.
    #[test]
    fn a_saved_neutral_target_uuid_round_trips() {
        let kinds = villager_types();
        let mut wolf_kind = crate::mobs::sensor_scan_tests::kind();
        let def = Arc::make_mut(&mut wolf_kind);
        def.id = "minecraft:wolf".into();
        def.species = crate::mobs::Species::Wolf;
        let mut kinds = kinds;
        kinds.insert("minecraft:wolf".into(), wolf_kind);

        let guest = [1, 2, 3, 4];
        let tag = Tag::compound([
            ("id", string("minecraft:wolf")),
            ("Pos", doubles(&[0.0, 64.0, 0.0])),
            ("anger_end_time", Tag::Long(500)),
            ("angry_at", Tag::IntArray(guest.to_vec())),
        ]);
        let mob = mob_from_nbt(&tag, &kinds, 7, None).unwrap();
        assert_eq!(mob.extra.angry_at, Some(Who::Mob(0)));
        assert_eq!(mob.ai.angry_at_ref, Some(guest));
        let saved = mob_to_nbt(&mob, [0; 4], Some(&tag), None);
        assert_eq!(saved.get("angry_at"), Some(&Tag::IntArray(guest.to_vec())));

        let single = Tag::compound([
            ("id", string("minecraft:wolf")),
            ("Pos", doubles(&[0.0, 64.0, 0.0])),
            ("angry_at", Tag::IntArray(player_uuid().to_vec())),
        ]);
        let mob = mob_from_nbt(&single, &kinds, 8, None).unwrap();
        assert_eq!(mob.extra.angry_at, Some(Who::Player));
        assert_eq!(mob.ai.angry_at_ref, None);

        let mut rewritten = Tag::compound([("angry_at", Tag::IntArray(player_uuid().to_vec()))]);
        set_angry_at_uuid(&mut rewritten, guest);
        assert_eq!(
            rewritten.get("angry_at"),
            Some(&Tag::IntArray(guest.to_vec()))
        );
    }

    /// Made attributes are inserted in `Attr::ALL` order (`movement_speed`
    /// before `armor`), as `AttributeMap.pack` lists them.
    #[test]
    fn made_attributes_are_packed_in_attribute_order() {
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let def = Arc::make_mut(&mut kind);
        def.id = "minecraft:zombie".into();
        def.species = crate::mobs::Species::Zombie;
        let mut types = HashMap::new();
        types.insert("minecraft:zombie".to_string(), kind.clone());
        let mob = Mob::new(1, kind, Vec3::ZERO, 0.0);
        let raw = Tag::compound([(
            "attributes",
            Tag::List(vec![Tag::compound([
                ("id", string("minecraft:armor")),
                ("base", Tag::Double(2.0f64.to_bits())),
            ])]),
        )]);
        let saved = mob_to_nbt(&mob, [0; 4], Some(&raw), None);
        let ids: Vec<String> = match saved.get("attributes") {
            Some(Tag::List(list)) => list.iter().filter_map(|t| text(t.get("id"))).collect(),
            _ => Vec::new(),
        };
        let movement = ids
            .iter()
            .position(|id| id == "minecraft:movement_speed")
            .expect("movement_speed saved");
        let armor = ids
            .iter()
            .position(|id| id == "minecraft:armor")
            .expect("armor saved");
        assert!(movement < armor, "{ids:?}");
        let _ = types;
    }
}

#[cfg(test)]
mod neutral_anger_tests {
    use super::*;

    /// #2784: a neutral mob's anger survives the save: the anger ends at an
    /// absolute game time and the target comes back with it
    /// (`NeutralMob.addPersistentAngerSaveData` / `readPersistentAngerSaveData`).
    #[test]
    fn a_neutral_mobs_anger_survives_the_save() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let types: HashMap<String, Arc<MobType>> = data
            .types
            .iter()
            .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
            .collect();
        let mut m = Mob::new(
            1,
            types["minecraft:wolf"].clone(),
            Vec3::new(0.0, 64.0, 0.0),
            0.0,
        );
        m.extra.anger = 400;
        m.extra.anger_end = 3000;
        m.extra.angry_at = Some(crate::mobs::Who::Player);
        let tag = mob_to_nbt(&m, [1, 2, 3, 4], None, None);
        assert_eq!(number(tag.get("anger_end_time")), Some(3000));
        assert!(tag.get("angry_at").is_some());
        let back = mob_from_nbt(&tag, &types, 2, None).unwrap();
        assert_eq!(back.extra.anger_end, 3000);
        assert_eq!(back.extra.angry_at, Some(crate::mobs::Who::Player));
        // A mob that is no NeutralMob writes no anger.
        let pig = Mob::new(3, types["minecraft:pig"].clone(), Vec3::ZERO, 0.0);
        let tag = mob_to_nbt(&pig, [1, 2, 3, 5], None, None);
        assert!(tag.get("anger_end_time").is_none());
        // The anger that is left when the mob comes back.
        assert_eq!(crate::mobs::anger_left(3000, 1000), 2000);
        assert_eq!(crate::mobs::anger_left(3000, 4000), 0);
    }

    /// 1.21.5 `NeutralMob.addPersistentAngerSaveData` writes nothing for a calm
    /// mob: V0 passive wolves, endermen and iron golems had no anger_end_time
    /// or angry_at. Active anger still saves both.
    #[test]
    fn a_calm_neutral_mob_omits_anger_keys_and_clears_stale_ones() {
        use crate::mobs::Species;
        for (species, id) in [
            (Species::Wolf, "minecraft:wolf"),
            (Species::Enderman, "minecraft:enderman"),
            (Species::IronGolem, "minecraft:iron_golem"),
            (Species::PolarBear, "minecraft:polar_bear"),
            (Species::ZombifiedPiglin, "minecraft:zombified_piglin"),
        ] {
            let mut kind = crate::mobs::sensor_scan_tests::kind();
            let ty = Arc::make_mut(&mut kind);
            ty.species = species;
            ty.id = id.into();
            let fresh = Mob::new(1, kind.clone(), Vec3::ZERO, 0.0);
            let stale = Tag::compound([
                ("anger_end_time", Tag::Long(-1)),
                ("angry_at", Tag::IntArray(vec![1, 2, 3, 4])),
            ]);
            for raw in [None, Some(&stale)] {
                let saved = mob_to_nbt(&fresh, [1, 2, 3, 4], raw, None);
                assert!(saved.get("anger_end_time").is_none(), "{id}");
                assert!(saved.get("angry_at").is_none(), "{id}");
            }
            let loaded = Tag::compound([
                ("id", string(id)),
                ("Pos", doubles(&[0.0, 64.0, 0.0])),
                ("anger_end_time", Tag::Long(-1)),
            ]);
            let types: HashMap<String, Arc<MobType>> = [(id.to_owned(), kind.clone())].into();
            let m = mob_from_nbt(&loaded, &types, 2, None).unwrap();
            let saved = mob_to_nbt(&m, [1, 2, 3, 4], Some(&loaded), None);
            assert!(saved.get("anger_end_time").is_none(), "{id}");
            assert!(saved.get("angry_at").is_none(), "{id}");
            let mut angry = Mob::new(3, kind, Vec3::ZERO, 0.0);
            angry.extra.anger = 400;
            angry.extra.anger_end = 900;
            angry.extra.angry_at = Some(Who::Player);
            let saved = mob_to_nbt(&angry, [1, 2, 3, 4], None, None);
            assert_eq!(number(saved.get("anger_end_time")), Some(900), "{id}");
            assert_eq!(
                uuid_from_tag(saved.get("angry_at")),
                Some(player_uuid()),
                "{id}"
            );
        }
    }

    /// `Bee.addAdditionalSaveData` through `NeutralMob`: a calm bee saves
    /// neither anger key (V0 bees had no anger_end_time); an angry one saves
    /// its end time and target.
    #[test]
    fn a_calm_bee_omits_anger_keys_and_an_angry_bee_saves_them() {
        use crate::mobs::Species;
        use crate::mobs::bee::Bee;
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let ty = Arc::make_mut(&mut kind);
        ty.species = Species::Bee;
        ty.id = "minecraft:bee".into();
        let fresh = Mob::new(1, kind.clone(), Vec3::ZERO, 0.0);
        let stale = Tag::compound([
            ("anger_end_time", Tag::Long(-1)),
            ("angry_at", Tag::IntArray(vec![1, 2, 3, 4])),
        ]);
        for raw in [None, Some(&stale)] {
            let saved = mob_to_nbt(&fresh, [1, 2, 3, 4], raw, None);
            assert!(saved.get("anger_end_time").is_none());
            assert!(saved.get("angry_at").is_none());
        }
        let mut angry = Mob::new(2, kind.clone(), Vec3::ZERO, 0.0);
        angry.extra.bee = Some(Box::new(Bee {
            anger_end: 1200,
            angry_at: Some(Who::Player),
            ..Default::default()
        }));
        let saved = mob_to_nbt(&angry, [1, 2, 3, 4], None, None);
        assert_eq!(number(saved.get("anger_end_time")), Some(1200));
        assert_eq!(uuid_from_tag(saved.get("angry_at")), Some(player_uuid()));
        let types: HashMap<String, Arc<MobType>> = [("minecraft:bee".to_owned(), kind)].into();
        let back = mob_from_nbt(&saved, &types, 3, None).unwrap();
        let bee = back.extra.bee.as_ref().unwrap();
        assert_eq!(bee.anger_end, 1200);
        assert_eq!(bee.angry_at, Some(Who::Player));
    }
}

#[cfg(test)]
mod held_item_name_tests {
    use super::*;

    #[test]
    fn a_worn_piece_keeps_its_damage_and_name_through_the_save() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let types: HashMap<_, _> = data
            .types
            .into_iter()
            .map(|(id, kind)| (id, Arc::new(kind)))
            .collect();
        let mut mob = Mob::new(1, Arc::clone(&types["minecraft:zombie"]), Vec3::ZERO, 0.0);
        let mut helmet = crate::items::ItemStack::new("minecraft:iron_helmet", 1);
        helmet.damage = 40;
        helmet.data_mut().custom_name = Some(horizon_world::nbt::Tag::String("Hat".into()));
        crate::mobs::finalize::set_item_stack(&mut mob, crate::mobs::finalize::HEAD, helmet);
        let raw = mob_to_nbt(&mob, [1, 2, 3, 4], None, None);
        let loaded = mob_from_nbt(&raw, &types, 2, None).unwrap();
        let worn = crate::mobs::finalize::item_stack(&loaded, crate::mobs::finalize::HEAD).unwrap();
        assert_eq!(worn.damage, 40);
        assert_eq!(worn.custom_name().as_deref(), Some("Hat"));
        // Replacing the item forgets the old stack.
        let mut loaded = loaded;
        crate::mobs::finalize::set_item(
            &mut loaded,
            crate::mobs::finalize::HEAD,
            "minecraft:iron_helmet",
        );
        let fresh =
            crate::mobs::finalize::item_stack(&loaded, crate::mobs::finalize::HEAD).unwrap();
        assert_eq!(fresh.damage, 0);
        assert!(fresh.custom_name().is_none());
    }

    #[test]
    fn replacing_a_named_item_does_not_restore_its_old_name_on_save() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client")
            .join(horizon_core::VANILLA_VERSION);
        if !root.join("items.json").exists() {
            return;
        }
        let data = crate::mobs::MobTypes::load(&root).unwrap();
        let types: HashMap<_, _> = data
            .types
            .into_iter()
            .map(|(id, kind)| (id, Arc::new(kind)))
            .collect();
        let mut mob = Mob::new(1, Arc::clone(&types["minecraft:zombie"]), Vec3::ZERO, 0.0);
        let mut sword = crate::items::ItemStack::new("minecraft:diamond_sword", 1);
        sword.data_mut().custom_name = Some(horizon_world::nbt::Tag::String("Old Sword".into()));
        mob.extra.set_main_hand_stack(Some(sword));
        let raw = mob_to_nbt(&mob, [1, 2, 3, 4], None, None);
        let mut loaded = mob_from_nbt(&raw, &types, 2, None).unwrap();
        assert_eq!(
            loaded
                .extra
                .main_hand_stack()
                .unwrap()
                .custom_name()
                .as_deref(),
            Some("Old Sword")
        );
        loaded
            .extra
            .set_main_hand(Some("minecraft:diamond_sword".into()));
        let saved = mob_to_nbt(&loaded, [1, 2, 3, 4], Some(&raw), None);
        let restored = mob_from_nbt(&saved, &types, 3, None).unwrap();
        assert_eq!(
            restored.extra.main_hand.as_deref(),
            Some("minecraft:diamond_sword")
        );
        assert!(
            restored
                .extra
                .main_hand_stack()
                .unwrap()
                .custom_name()
                .is_none()
        );
    }
}

#[cfg(test)]
mod mod_thrown_nbt_tests {
    use super::*;

    #[test]
    fn a_mod_thrown_type_saves_its_id_and_item_and_loads_back() {
        crate::projectiles::register_test_types();
        let bolt = crate::projectiles::thrown_type("ruby:bolt").unwrap();
        let mut p = Projectile::new(
            ProjectileKind::Thrown(bolt),
            Vec3::new(1.0, 80.0, 2.0),
            None,
        );
        p.velocity = Vec3::new(0.0, 0.5, 1.0);
        assert!(saved_with_chunk(&p));
        let tag = throwable_to_nbt(&p, [1; 4], None, None).unwrap();
        assert_eq!(super::kind(&tag).as_deref(), Some("ruby:bolt"));
        let item = tag.get("Item").and_then(item_from_nbt).unwrap();
        assert_eq!(&*item.item, "ruby:gem");
        let back = throwable_from_nbt(&tag, None).unwrap();
        assert_eq!((&back.kind, back.velocity), (&p.kind, p.velocity));
        // NoGravity comes back too, as for vanilla's (a summoned bolt that floats).
        p.no_gravity = true;
        let tag = throwable_to_nbt(&p, [1; 4], None, None).unwrap();
        assert!(throwable_from_nbt(&tag, None).unwrap().no_gravity);
        // a type no mod declares now is not a thrown kind.
        assert!(throwable_kind("gone:bolt").is_none());
    }
    fn summoned(id: &str, extra: &[(&str, Tag)]) -> Tag {
        let mut c = vec![
            ("id", Tag::String(id.into())),
            ("Pos", doubles(&[0.5, 110.0, 0.5])),
            ("Motion", doubles(&[0.0, 0.0, 0.0])),
        ];
        c.extend(extra.iter().cloned());
        Tag::compound(c)
    }

    /// Four summoned kinds had no loader and stayed inert (a spectral arrow,
    /// a shulker bullet, a llama's spit and an experience bottle never fell).
    #[test]
    fn summoned_projectiles_of_every_kind_load_and_honour_no_gravity() {
        use crate::entity_rules::EntityRules;
        let flag = ("NoGravity", Tag::Byte(1));
        let arrow = arrow_from_nbt(&summoned("minecraft:spectral_arrow", &[]), None, |_| None)
            .unwrap()
            .0;
        assert!(arrow.is_spectral_arrow() && !arrow.no_gravity);
        let held = arrow_from_nbt(
            &summoned("minecraft:spectral_arrow", std::slice::from_ref(&flag)),
            None,
            |_| None,
        )
        .unwrap()
        .0;
        assert!(held.no_gravity);
        // ...and it is saved as the entity type it is, with the default Duration.
        let saved = arrow_to_nbt(&arrow, [1; 4], None, None, None).unwrap();
        assert_eq!(kind(&saved).as_deref(), Some("minecraft:spectral_arrow"));
        assert_eq!(number(saved.get("Duration")), Some(200));
        let plain = arrow_from_nbt(&summoned("minecraft:arrow", &[]), None, |_| None)
            .unwrap()
            .0;
        let saved = arrow_to_nbt(&plain, [1; 4], None, None, None).unwrap();
        assert_eq!(kind(&saved).as_deref(), Some("minecraft:arrow"));

        for id in ["minecraft:llama_spit", "minecraft:shulker_bullet"] {
            let p = spit_or_bullet_from_nbt(&summoned(id, &[]), None).unwrap();
            assert_eq!(p.kind.id(), id);
            assert!(!p.no_gravity && p.position == Vec3::new(0.5, 110.0, 0.5));
            let held =
                spit_or_bullet_from_nbt(&summoned(id, std::slice::from_ref(&flag)), None).unwrap();
            assert!(held.no_gravity);
        }
        assert!(spit_or_bullet_from_nbt(&summoned("minecraft:arrow", &[]), None).is_none());
        // a spit and a target-less bullet are saved and selectable (`/data`, `@e`).
        let spit = spit_or_bullet_from_nbt(&summoned("minecraft:llama_spit", &[]), None).unwrap();
        assert!(saved_with_chunk(&spit));
        let saved = spit_or_bullet_to_nbt(&spit, [1; 4], None, None, None).unwrap();
        assert_eq!(kind(&saved).as_deref(), Some("minecraft:llama_spit"));

        // A summoned experience bottle flies as the bottle item, with a bottle's gravity.
        let bottle =
            throwable_from_nbt(&summoned("minecraft:experience_bottle", &[]), None).unwrap();
        assert_eq!(bottle.kind.id(), "minecraft:experience_bottle");
        assert!(!bottle.no_gravity && (bottle.get_gravity() - 0.07).abs() < 1e-12);
        let held =
            throwable_from_nbt(&summoned("minecraft:experience_bottle", &[flag]), None).unwrap();
        assert!(held.no_gravity && held.get_gravity() == 0.0);
        let saved = throwable_to_nbt(&bottle, [1; 4], None, None).unwrap();
        assert_eq!(kind(&saved).as_deref(), Some("minecraft:experience_bottle"));
        let item = saved.get("Item").and_then(item_from_nbt).unwrap();
        assert_eq!(&*item.item, "minecraft:experience_bottle");
    }

    #[test]
    fn no_gravity_survives_save_and_load_for_orbs() {
        // Entity.saveWithoutId / load: NoGravity round-trips on a kind that
        // fall by their own tick (orb, item, arrow, fireball).
        let mut orb = orbs_from_nbt(&Tag::compound([
            ("Pos", doubles(&[0.0, 10.0, 0.0])),
            ("NoGravity", Tag::Byte(1)),
        ]))
        .remove(0);
        assert!(orb.no_gravity);
        let back = orbs_from_nbt(&orb_to_nbt(&orb, [1; 4])).remove(0);
        assert!(back.no_gravity);
        orb.no_gravity = false;
        assert!(orb_to_nbt(&orb, [1; 4]).get("NoGravity").is_none());
    }
}

#[cfg(test)]
mod axolotl_memory_ttl_tests {
    use super::*;

    fn memory<'a>(tag: &'a Tag, key: &str) -> Option<&'a Tag> {
        tag.get("Brain")?.get("memories")?.get(key)
    }

    #[test]
    fn integer_memory_saves_keep_finite_ttl_and_drop_it_after_a_permanent_write() {
        for key in [
            "minecraft:play_dead_ticks",
            "minecraft:temptation_cooldown_ticks",
        ] {
            for ttl in [None, Some(0), Some(1), Some(5), Some(-1), Some(i64::MAX)] {
                let mut entry = Tag::compound([("value", Tag::Int(100))]);
                if let Some(ttl) = ttl {
                    put(&mut entry, "ttl", Tag::Long(ttl));
                }
                let raw = Tag::compound([(
                    "Brain",
                    Tag::compound([("memories", Tag::compound([(key, entry)]))]),
                )]);
                let mut kind = crate::mobs::sensor_scan_tests::kind();
                let ty = Arc::make_mut(&mut kind);
                ty.id = "minecraft:axolotl".into();
                ty.species = crate::mobs::Species::Axolotl;
                let mut mob = Mob::new(1, kind, Vec3::ZERO, 0.0);
                restore_axolotl_memories(&mut mob, &raw);
                let saved = mob_to_nbt(&mob, [0; 4], Some(&raw), None);
                let entry = memory(&saved, key).expect("loaded value must be present");
                assert_eq!(entry.get("value"), Some(&Tag::Int(100)));
                let expected = ttl.filter(|v| *v != i64::MAX).map(Tag::Long);
                assert_eq!(entry.get("ttl"), expected.as_ref(), "{key}: {ttl:?}");

                // CountDownCooldownTicks/ValidatePlayDead write ordinary permanent memories.
                let brain = mob.extra.animal_brain.as_mut().unwrap();
                if key == "minecraft:play_dead_ticks" {
                    brain.mem.play_dead_ticks.set(99);
                } else {
                    brain.mem.temptation_cooldown_ticks.set(99);
                }
                let saved = mob_to_nbt(&mob, [0; 4], Some(&raw), None);
                let entry = memory(&saved, key).unwrap();
                assert_eq!(entry.get("value"), Some(&Tag::Int(99)));
                assert!(entry.get("ttl").is_none(), "stale raw TTL must not return");
            }
        }
    }
}

#[cfg(test)]
mod generic_home_nbt_tests {
    use super::*;
    use crate::mobs::Species;

    fn mob(species: Species, id: &str) -> Mob {
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let ty = Arc::make_mut(&mut kind);
        ty.species = species;
        ty.id = id.into();
        Mob::new(1, kind, Vec3::new(3.5, 201.0, 0.5), 0.0)
    }
    fn stale() -> Tag {
        Tag::compound([
            ("home_radius", Tag::Int(99)),
            ("home_pos", Tag::IntArray(vec![90, 91, 92])),
            ("audit:unrelated", Tag::Int(7)),
        ])
    }

    #[test]
    fn generic_mobs_save_no_home_and_clear_stale_raw_fields() {
        let mut m = mob(Species::Pig, "minecraft:pig");
        let raw = stale();
        for raw in [None, Some(&raw)] {
            for home in [
                None,
                Some(([4, 5, 6], 0)),
                Some(([4, 5, 6], 5)),
                Some(([4, 5, 6], -2)),
                Some(([4, 5, 6], -1)),
            ] {
                m.ai.home = home;
                let saved = mob_to_nbt(&m, [0; 4], raw, None);
                assert!(saved.get("home_radius").is_none());
                assert!(saved.get("home_pos").is_none());
                if raw.is_some() {
                    assert_eq!(saved.get("audit:unrelated"), Some(&Tag::Int(7)));
                }
            }
        }
    }

    #[test]
    fn generic_load_and_read_mob_home_ignore_home_keys_and_keep_runtime_ai() {
        let mut m = mob(Species::Pig, "minecraft:pig");
        m.ai.home = Some(([4, 5, 6], 5));
        m.ai.jump = true;
        m.ai.speed = 0.37;
        m.ai.no_action_time = 29;
        // 1.21.5 reads no home fields: a merged compound leaves the live
        // restriction untouched (Mob.readAdditionalSaveData never touches it).
        read_mob_home(
            &mut m,
            &Tag::compound([
                ("home_radius", Tag::Int(-2)),
                ("home_pos", Tag::IntArray(vec![9, 9, 9])),
            ]),
        );
        assert_eq!(m.ai.home, Some(([4, 5, 6], 5)));
        assert_eq!(m.ai.home_position(), [4, 5, 6]);
        assert!(m.ai.jump);
        assert_eq!((m.ai.speed, m.ai.no_action_time), (0.37, 29));

        let fresh = mob(Species::Pig, "minecraft:pig");
        let types = [(fresh.kind.id.clone(), fresh.kind.clone())].into();
        for pos in [
            None,
            Some(Tag::IntArray(vec![4, 5, 6])),
            Some(Tag::IntArray(vec![4, 5])),
        ] {
            let mut raw = Tag::compound([
                ("id", string("minecraft:pig")),
                ("Pos", doubles(&[3.5, 201.0, 0.5])),
                ("home_radius", Tag::Int(5)),
            ]);
            if let Some(pos) = pos {
                put(&mut raw, "home_pos", pos);
            }
            let loaded = mob_from_nbt(&raw, &types, 1, None).unwrap();
            assert_eq!(loaded.ai.home, None);
        }
    }

    #[test]
    fn turtle_and_creaking_keep_their_own_home_position_writer_and_reader() {
        for (species, id) in [
            (Species::Turtle, "minecraft:turtle"),
            (Species::Creaking, "minecraft:creaking"),
        ] {
            let mut m = mob(species, id);
            m.extra.home = Some([4, 5, 6]);
            for raw in [None, Some(&stale())] {
                for home in [None, Some(([7, 8, 9], 5))] {
                    m.ai.home = home;
                    let saved = mob_to_nbt(&m, [0; 4], raw, None);
                    assert_eq!(saved.get("home_pos"), Some(&Tag::IntArray(vec![4, 5, 6])));
                    assert_eq!(saved.get("home_radius"), None);
                }
            }
            // Creaking writes home_pos only while bound; Turtle always writes
            // it, its current block when it has no saved home.
            m.extra.home = None;
            let saved = mob_to_nbt(&m, [0; 4], Some(&stale()), None);
            assert!(saved.get("home_radius").is_none());
            if species == Species::Turtle {
                assert_eq!(saved.get("home_pos"), Some(&Tag::IntArray(vec![3, 201, 0])));
            } else {
                assert!(saved.get("home_pos").is_none());
            }
            let types = [(id.to_string(), m.kind.clone())].into();
            let raw = Tag::compound([
                ("id", string(id)),
                ("Pos", doubles(&[3.5, 201.0, 0.5])),
                ("home_pos", Tag::IntArray(vec![4, 5, 6])),
            ]);
            let loaded = mob_from_nbt(&raw, &types, 1, None).unwrap();
            assert_eq!(loaded.extra.home, Some([4, 5, 6]));
            let bare = Tag::compound([
                ("id", string(id)),
                ("Pos", doubles(&[3.5, 201.0, 0.5])),
            ]);
            let loaded = mob_from_nbt(&bare, &types, 1, None).unwrap();
            if species == Species::Turtle {
                assert_eq!(loaded.extra.home, Some([3, 201, 0]));
            } else {
                assert_eq!(loaded.extra.home, None);
            }
        }
    }
}

#[cfg(test)]
mod parity_1_21_5_nbt_tests {
    use super::*;
    use crate::items::ItemStack;
    use crate::mobs::Species;

    fn kind_for(id: &str, species: Species) -> Arc<MobType> {
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let ty = Arc::make_mut(&mut kind);
        ty.id = id.into();
        ty.species = species;
        kind
    }

    fn types_for(kind: Arc<MobType>) -> HashMap<String, Arc<MobType>> {
        [(kind.id.clone(), kind)].into()
    }

    #[test]
    fn mob_base_keys_refresh_live_state_and_clear_26_3_and_absent_keys() {
        let kind = kind_for("minecraft:pig", Species::Pig);
        let types = types_for(kind.clone());
        let mut m = Mob::new(1, kind, Vec3::new(0.5, 64.0, 0.5), 0.0);
        m.extra.age = -37;
        m.extra.forced_age = 12;
        m.air = 300;
        m.fire_ticks = 0;
        m.invulnerable_flag = false;
        m.on_ground = false;
        m.fall_distance = 0.0;
        m.ai.last_hurt_by_time = 12;
        m.extra.pick_up_loot = false;
        m.extra.age_locked = true;
        let raw = Tag::compound([
            ("Fire", Tag::Short(100)),
            ("Air", Tag::Short(10)),
            ("Invulnerable", Tag::Byte(1)),
            ("PortalCooldown", Tag::Int(40)),
            ("OnGround", Tag::Byte(1)),
            ("fall_distance", Tag::Double(12.5f64.to_bits())),
            ("HurtByTimestamp", Tag::Int(999)),
            ("CanPickUpLoot", Tag::Byte(1)),
            ("current_impulse_context_reset_grace_time", Tag::Int(40)),
            ("AgeLocked", Tag::Byte(1)),
            ("Age", Tag::Int(3)),
            ("ForcedAge", Tag::Int(4)),
            ("NoGravity", Tag::Byte(1)),
            ("Silent", Tag::Byte(1)),
            ("Glowing", Tag::Byte(1)),
            ("CustomName", string("stale")),
            ("CustomNameVisible", Tag::Byte(1)),
            ("DeathLootTable", string("stale:table")),
            ("DeathLootTableSeed", Tag::Long(7)),
            ("LoveCause", Tag::IntArray(vec![1, 2, 3, 4])),
            ("InLove", Tag::Int(0)),
            ("last_hurt_by_mob", Tag::IntArray(vec![9, 9, 9, 9])),
            ("ticks_since_last_hurt_by_mob", Tag::Int(0)),
            ("last_hurt_by_player", Tag::IntArray(vec![8, 8, 8, 8])),
            ("last_hurt_by_player_memory_time", Tag::Int(50)),
        ]);
        let saved = mob_to_nbt(&m, [0; 4], Some(&raw), None);
        assert_eq!(saved.get("Fire"), Some(&Tag::Short(0)));
        assert_eq!(saved.get("Air"), Some(&Tag::Short(300)));
        assert_eq!(saved.get("Invulnerable"), Some(&Tag::Byte(0)));
        // Base preserves a loaded PortalCooldown (Entity.load reads it and
        // saveWithoutId writes it back); the test mob's live field is absent.
        assert_eq!(saved.get("PortalCooldown"), Some(&Tag::Int(40)));
        assert_eq!(saved.get("OnGround"), Some(&Tag::Byte(0)));
        assert_eq!(float(saved.get("fall_distance")), Some(0.0));
        assert_eq!(saved.get("HurtByTimestamp"), Some(&Tag::Int(12)));
        assert_eq!(saved.get("CanPickUpLoot"), Some(&Tag::Byte(0)));
        assert_eq!(saved.get("Age"), Some(&Tag::Int(-37)));
        assert_eq!(saved.get("ForcedAge"), Some(&Tag::Int(12)));
        for key in [
            "current_impulse_context_reset_grace_time",
            "AgeLocked",
            "NoGravity",
            "Silent",
            "Glowing",
            "CustomName",
            "CustomNameVisible",
            "DeathLootTable",
            "DeathLootTableSeed",
            "LoveCause",
            "last_hurt_by_mob",
            "ticks_since_last_hurt_by_mob",
            "last_hurt_by_player",
            "last_hurt_by_player_memory_time",
        ] {
            assert!(saved.get(key).is_none(), "{key} must be cleared");
        }
        let back = mob_from_nbt(&saved, &types, 2, None).unwrap();
        assert_eq!(
            (
                back.extra.age,
                back.extra.forced_age,
                back.extra.pick_up_loot,
                back.extra.death_loot_table.is_none(),
                back.extra.death_loot_seed,
                back.extra.love_cause
            ),
            (-37, 12, false, true, 0, None)
        );
        assert_eq!(back.ai.last_hurt_by_time, 12);

        // Live values win when set.
        m.no_gravity = true;
        m.silent = true;
        m.glowing = true;
        m.custom_name = Some("Ada".into());
        m.name_visible = true;
        m.extra.death_loot_table = Some("mymod:entities/boss".into());
        m.extra.death_loot_seed = 42;
        m.extra.love_cause = Some([4, 3, 2, 1]);
        m.extra.pick_up_loot = true;
        m.fire_ticks = 20;
        m.air = 120;
        m.invulnerable_flag = true;
        m.on_ground = true;
        m.fall_distance = 4.5;
        let saved = mob_to_nbt(&m, [0; 4], None, None);
        assert_eq!(saved.get("Fire"), Some(&Tag::Short(20)));
        assert_eq!(saved.get("Air"), Some(&Tag::Short(120)));
        assert_eq!(saved.get("Invulnerable"), Some(&Tag::Byte(1)));
        assert_eq!(saved.get("OnGround"), Some(&Tag::Byte(1)));
        assert_eq!(float(saved.get("fall_distance")), Some(4.5));
        assert_eq!(saved.get("NoGravity"), Some(&Tag::Byte(1)));
        assert_eq!(saved.get("Silent"), Some(&Tag::Byte(1)));
        assert_eq!(saved.get("Glowing"), Some(&Tag::Byte(1)));
        assert_eq!(text(saved.get("CustomName")).as_deref(), Some("Ada"));
        assert_eq!(saved.get("CustomNameVisible"), Some(&Tag::Byte(1)));
        assert_eq!(saved.get("CanPickUpLoot"), Some(&Tag::Byte(1)));
        assert_eq!(text(saved.get("DeathLootTable")).as_deref(), Some("mymod:entities/boss"));
        assert_eq!(number(saved.get("DeathLootTableSeed")), Some(42));
        assert_eq!(saved.get("LoveCause"), Some(&Tag::IntArray(vec![4, 3, 2, 1])));
    }

    #[test]
    fn last_hurt_by_keys_round_trip_and_clear_when_unset() {
        let kind = kind_for("minecraft:pig", Species::Pig);
        let types = types_for(kind);
        let raw = Tag::compound([
            ("id", string("minecraft:pig")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            ("HurtByTimestamp", Tag::Int(50)),
            ("last_hurt_by_mob", Tag::IntArray(vec![1, 2, 3, 4])),
            ("ticks_since_last_hurt_by_mob", Tag::Int(7)),
        ]);
        let mut m = mob_from_nbt(&raw, &types, 1, None).unwrap();
        assert_eq!(m.ai.last_hurt_by, Some(Who::Mob(0)));
        assert_eq!(m.ai.last_hurt_by_time, -7);
        assert_eq!(m.ai.last_hurt_by_player, 0);
        let saved = mob_to_nbt(&m, [0; 4], Some(&raw), None);
        assert_eq!(
            uuid_from_tag(saved.get("last_hurt_by_mob")),
            Some([1, 2, 3, 4])
        );
        assert_eq!(number(saved.get("ticks_since_last_hurt_by_mob")), Some(7));
        assert!(saved.get("last_hurt_by_player").is_none());

        // A player hit writes the player memory and clears the mob keys.
        m.ai.last_hurt_by = Some(Who::Player);
        m.ai.last_hurt_by_time = 3;
        m.ai.last_hurt_by_player = 100;
        let saved = mob_to_nbt(&m, [0; 4], Some(&saved), None);
        assert_eq!(
            uuid_from_tag(saved.get("last_hurt_by_player")),
            Some(player_uuid())
        );
        assert_eq!(
            number(saved.get("last_hurt_by_player_memory_time")),
            Some(100)
        );
        assert!(saved.get("last_hurt_by_mob").is_none());
        assert!(saved.get("ticks_since_last_hurt_by_mob").is_none());
        let back = mob_from_nbt(&saved, &types, 2, None).unwrap();
        assert_eq!(back.ai.last_hurt_by, Some(Who::Player));
        assert_eq!(back.ai.last_hurt_by_player, 100);

        // Forgotten last-hurt-by state clears the raw memory.
        m.ai.last_hurt_by = None;
        m.ai.last_hurt_by_player = 0;
        let cleared = mob_to_nbt(&m, [0; 4], Some(&saved), None);
        for key in [
            "last_hurt_by_mob",
            "ticks_since_last_hurt_by_mob",
            "last_hurt_by_player",
            "last_hurt_by_player_memory_time",
        ] {
            assert!(cleared.get(key).is_none(), "{key}");
        }
        let back = mob_from_nbt(&cleared, &types, 3, None).unwrap();
        assert_eq!(back.ai.last_hurt_by, None);
        assert_eq!(back.ai.last_hurt_by_player, 0);
    }

    #[test]
    fn sleeping_pos_saves_loads_and_clears_for_villagers_and_traders() {
        let villager = kind_for("minecraft:villager", Species::Villager);
        let types = types_for(villager.clone());
        let mut m = Mob::new(1, villager, Vec3::new(0.5, 64.0, 0.5), 0.0);
        let bed = [3, 64, -7];
        crate::mobs::villager::ext_mut(&mut m).sleeping_pos = Some(bed);
        m.extra.ints[1] = crate::mobs::villager::bed_facing_code(None);
        let raw = Tag::compound([("sleeping_pos", Tag::IntArray(vec![9, 90, 9]))]);
        let saved = mob_to_nbt(&m, [0; 4], Some(&raw), None);
        assert_eq!(saved.get("sleeping_pos"), Some(&Tag::IntArray(bed.to_vec())));
        let back = mob_from_nbt(&saved, &types, 2, None).unwrap();
        assert_eq!(crate::mobs::villager::sleeping_pos(&back), Some(bed));

        m.extra.villager.as_mut().unwrap().sleeping_pos = None;
        m.extra.ints[1] = 0;
        let cleared = mob_to_nbt(&m, [0; 4], Some(&saved), None);
        assert!(cleared.get("sleeping_pos").is_none());
        let back = mob_from_nbt(&cleared, &types, 3, None).unwrap();
        assert_eq!(crate::mobs::villager::sleeping_pos(&back), None);

        let trader = kind_for("minecraft:wandering_trader", Species::WanderingTrader);
        let trader_types = types_for(trader);
        let raw = Tag::compound([
            ("id", string("minecraft:wandering_trader")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            ("sleeping_pos", Tag::IntArray(bed.to_vec())),
        ]);
        let trader = mob_from_nbt(&raw, &trader_types, 4, None).unwrap();
        assert_eq!(crate::mobs::villager::sleeping_pos(&trader), Some(bed));
        let saved = mob_to_nbt(&trader, [0; 4], Some(&raw), None);
        assert_eq!(saved.get("sleeping_pos"), Some(&Tag::IntArray(bed.to_vec())));
    }

    #[test]
    fn trident_saves_and_loads_all_1_21_5_fields_and_clears_stale_ones() {
        let trident = ItemStack::new("minecraft:trident", 1);
        let weapon = ItemStack::new("minecraft:iron_sword", 1);
        let save = TridentSave {
            position: Vec3::new(2.0, 64.0, 2.0),
            motion: Vec3::new(0.0, -0.25, 0.0),
            yaw: 10.0,
            pitch: 20.0,
            in_ground: true,
            life: 9,
            shake: 3,
            dealt_damage: true,
            pickup: Pickup::CreativeOnly,
            no_gravity: true,
            fire_ticks: 20,
            item: &trident,
        };
        let extra = TridentSaveExtra {
            owner: Some([4, 3, 2, 1]),
            damage: 4.5,
            critical: true,
            pierce_level: 2,
            weapon: Some(&weapon),
            sound_event: Some("minecraft:custom.hit"),
            has_been_shot: true,
            left_owner: true,
        };
        let raw = Tag::compound([
            ("Owner", Tag::IntArray(vec![9, 9, 9, 9])),
            ("LeftOwner", Tag::Byte(0)),
            ("weapon", item_to_nbt(&ItemStack::new("minecraft:stick", 1))),
        ]);
        let tag = trident_to_nbt_full(&save, &extra, [1, 2, 3, 4], Some(&raw));
        assert_eq!(uuid_from_tag(tag.get("Owner")), Some([4, 3, 2, 1]));
        assert_eq!(tag.get("LeftOwner"), Some(&Tag::Byte(1)));
        assert_eq!(float(tag.get("damage")), Some(4.5));
        assert_eq!(number(tag.get("crit")), Some(1));
        assert_eq!(number(tag.get("PierceLevel")), Some(2));
        assert_eq!(
            text(tag.get("SoundEvent")).as_deref(),
            Some("minecraft:custom.hit")
        );
        assert_eq!(
            tag.get("weapon").and_then(|w| text(w.get("id"))).as_deref(),
            Some("minecraft:iron_sword")
        );
        assert_eq!(number(tag.get("HasBeenShot")), Some(1));
        assert_eq!(number(tag.get("DealtDamage")), Some(1));
        assert_eq!(number(tag.get("NoGravity")), Some(1));
        assert_eq!(number(tag.get("Fire")), Some(20));
        let n = trident_from_nbt(&tag).unwrap();
        assert_eq!(n.owner, Some([4, 3, 2, 1]));
        assert_eq!(n.damage, 4.5);
        assert!(n.critical && n.has_been_shot && n.left_owner && n.dealt_damage);
        assert_eq!(n.pierce_level, 2);
        assert_eq!(n.sound_event, "minecraft:custom.hit");
        assert_eq!(
            &*n.weapon.as_ref().unwrap().item,
            "minecraft:iron_sword"
        );
        assert_eq!((n.life, n.in_ground, n.shake), (9, true, 3));

        // Defaults clear every optional stale raw key.
        let plain = trident_to_nbt(&save, [1, 2, 3, 4], Some(&tag));
        assert!(plain.get("Owner").is_none());
        assert!(plain.get("weapon").is_none());
        assert!(plain.get("LeftOwner").is_none());
        assert_eq!(number(plain.get("HasBeenShot")), Some(0));
        assert_eq!(number(plain.get("crit")), Some(0));
        assert_eq!(number(plain.get("PierceLevel")), Some(0));
        assert_eq!(float(plain.get("damage")), Some(2.0));
        assert_eq!(
            text(plain.get("SoundEvent")).as_deref(),
            Some("minecraft:item.trident.hit_ground")
        );
    }

    #[test]
    fn trident_shake_reads_the_unsigned_byte() {
        let tag = |shake: Tag| {
            Tag::compound([
                ("Pos", doubles(&[0.0, 64.0, 0.0])),
                ("shake", shake),
            ])
        };
        // NBT stores the byte signed (-1 is 0xff); vanilla reads it unsigned.
        assert_eq!(trident_from_nbt(&tag(Tag::Byte(-1))).unwrap().shake, 255);
        assert_eq!(trident_from_nbt(&tag(Tag::Byte(7))).unwrap().shake, 7);
        assert_eq!(trident_from_nbt(&tag(Tag::Int(0xff))).unwrap().shake, 255);
    }

    #[test]
    fn spectral_arrow_duration_and_stale_projectile_keys() {
        let raw = Tag::compound([
            ("id", string("minecraft:spectral_arrow")),
            ("Pos", doubles(&[0.0, 64.0, 0.0])),
            ("Duration", Tag::Int(77)),
            ("Owner", Tag::IntArray(vec![5, 6, 7, 8])),
            ("LeftOwner", Tag::Byte(0)),
            ("NoGravity", Tag::Byte(1)),
            ("HasBeenShot", Tag::Byte(1)),
            ("DealtDamage", Tag::Byte(1)),
            ("pickup", Tag::Byte(1)),
        ]);
        let (mut p, _) = arrow_from_nbt(&raw, None, |_| None).unwrap();
        assert!(p.is_spectral_arrow() && p.no_gravity);
        assert_eq!(p.owner_uuid, Some([5, 6, 7, 8]));
        // The loaded Duration becomes the live SpectralArrow duration and its
        // Glowing effect, whatever the caller's tipper closure returns.
        assert_eq!(p.arrow.as_ref().unwrap().duration, 77);
        match &p.kind {
            ProjectileKind::Arrow { effect, .. } => {
                assert_eq!(*effect, Some(("minecraft:glowing", 77)));
            }
            other => panic!("expected an arrow, got {other:?}"),
        }
        let overridden = arrow_from_nbt(&raw, None, |_| Some(("minecraft:poison", 100)))
            .unwrap()
            .0;
        match &overridden.kind {
            ProjectileKind::Arrow { effect, .. } => {
                assert_eq!(*effect, Some(("minecraft:glowing", 77)));
            }
            other => panic!("expected an arrow, got {other:?}"),
        }
        let tag = arrow_to_nbt(&p, [1, 2, 3, 4], Some([5, 6, 7, 8]), None, Some(&raw)).unwrap();
        assert_eq!(kind(&tag).as_deref(), Some("minecraft:spectral_arrow"));
        assert_eq!(number(tag.get("Duration")), Some(77));
        assert_eq!(number(tag.get("HasBeenShot")), Some(1));
        assert_eq!(uuid_from_tag(tag.get("Owner")), Some([5, 6, 7, 8]));
        assert!(tag.get("LeftOwner").is_none());
        assert!(tag.get("DealtDamage").is_none());

        p.owner_uuid = None;
        p.no_gravity = false;
        // The live Duration is authoritative over any raw compound value.
        p.arrow.as_mut().unwrap().duration = 55;
        let tag = arrow_to_nbt(&p, [1, 2, 3, 4], None, None, Some(&tag)).unwrap();
        assert!(tag.get("Owner").is_none());
        assert!(tag.get("NoGravity").is_none());
        assert_eq!(number(tag.get("Duration")), Some(55));

        let normal_raw = Tag::compound([
            ("id", string("minecraft:arrow")),
            ("Pos", doubles(&[0.0, 64.0, 0.0])),
            ("Duration", Tag::Int(55)),
            ("DealtDamage", Tag::Byte(1)),
        ]);
        let normal = arrow_from_nbt(&normal_raw, None, |_| None).unwrap().0;
        assert_eq!(normal.arrow.as_ref().unwrap().duration, 200);
        let tag = arrow_to_nbt(&normal, [1, 2, 3, 4], None, None, Some(&normal_raw)).unwrap();
        assert_eq!(kind(&tag).as_deref(), Some("minecraft:arrow"));
        assert!(tag.get("Duration").is_none());
        assert!(tag.get("DealtDamage").is_none());

        // A normal arrow keeps its caller's effect (tipped/stray) and still
        // never saves a Duration.
        let tipped = arrow_from_nbt(&normal_raw, None, |_| Some(("minecraft:poison", 100)))
            .unwrap()
            .0;
        match &tipped.kind {
            ProjectileKind::Arrow { effect, .. } => {
                assert_eq!(*effect, Some(("minecraft:poison", 100)));
            }
            other => panic!("expected an arrow, got {other:?}"),
        }
        let tag = arrow_to_nbt(&tipped, [1, 2, 3, 4], None, None, Some(&normal_raw)).unwrap();
        assert!(tag.get("Duration").is_none());
    }

    #[test]
    fn firework_rocket_writes_1_21_5_projectile_keys_for_any_owner() {
        let item = ItemStack::new("minecraft:firework_rocket", 1);
        let owner = [7, 7, 7, 7];
        let raw = Tag::compound([
            ("Owner", Tag::IntArray(vec![1, 1, 1, 1])),
            ("LeftOwner", Tag::Byte(1)),
            ("HasBeenShot", Tag::Byte(1)),
            ("AttachedToEntity", Tag::IntArray(vec![2, 2, 2, 2])),
        ]);
        let save = RocketSave {
            rotation: [0.0, 0.0],
            position: Vec3::new(1.0, 64.0, 1.0),
            motion: Vec3::ZERO,
            life: 0,
            lifetime: 40,
            item: &item,
            angled: true,
            owner: Some(owner),
            left_owner: false,
            has_been_shot: false,
        };
        let tag = firework_rocket_to_nbt(&save, [1, 2, 3, 4], Some(&raw));
        assert_eq!(number(tag.get("Life")), Some(0));
        assert_eq!(number(tag.get("LifeTime")), Some(40));
        assert_eq!(number(tag.get("ShotAtAngle")), Some(1));
        assert_eq!(number(tag.get("HasBeenShot")), Some(0));
        assert_eq!(uuid_from_tag(tag.get("Owner")), Some(owner));
        assert!(tag.get("LeftOwner").is_none());
        assert!(tag.get("AttachedToEntity").is_none());
        let loaded = firework_rocket_from_nbt(&tag, Some(owner)).unwrap();
        assert_eq!(loaded.owner, Some(Who::Player));
        assert_eq!(loaded.owner_uuid, Some(owner));
        assert!(!loaded.has_been_shot);
        assert!(loaded.angled);
        let loaded_other = firework_rocket_from_nbt(&tag, Some([9; 4])).unwrap();
        assert_eq!(loaded_other.owner, None);
        assert_eq!(loaded_other.owner_uuid, Some(owner));

        let flying = RocketSave {
            rotation: [0.0, 0.0],
            position: Vec3::new(1.0, 64.0, 1.0),
            motion: Vec3::ZERO,
            life: 7,
            lifetime: 40,
            item: &item,
            angled: false,
            owner: None,
            left_owner: true,
            has_been_shot: true,
        };
        let tag = firework_rocket_to_nbt(&flying, [1, 2, 3, 4], Some(&tag));
        assert_eq!(number(tag.get("HasBeenShot")), Some(1));
        assert_eq!(number(tag.get("LeftOwner")), Some(1));
        assert!(tag.get("Owner").is_none());
        assert!(tag.get("AttachedToEntity").is_none());
    }

    #[test]
    fn tnt_power_reads_any_numeric_tag_and_defaults_to_4() {
        let tag = |v: Tag| Tag::compound([("explosion_power", v)]);
        assert_eq!(tnt_power(&tag(Tag::Int(10))), 10.0);
        assert_eq!(tnt_power(&tag(Tag::Short(5))), 5.0);
        assert_eq!(tnt_power(&tag(Tag::Double(6.5f64.to_bits()))), 6.5);
        assert_eq!(tnt_power(&tag(Tag::Byte(-1))), 0.0);
        assert_eq!(tnt_power(&tag(Tag::Float(200.0f32.to_bits()))), 128.0);
        assert_eq!(tnt_power(&tag(Tag::String("x".into()))), 4.0);
        assert_eq!(tnt_power(&Tag::Compound(Compound::new())), 4.0);
    }

    #[test]
    fn eye_of_ender_preserves_its_item_and_painting_defaults_kebab() {
        let custom = ItemStack {
            item: Arc::from("minecraft:ender_eye"),
            count: 3,
            damage: 0,
            extra: None,
        };
        let raw = Tag::compound([("Item", item_to_nbt(&custom))]);
        let tag = eye_of_ender_to_nbt(Vec3::ZERO, Vec3::ZERO, [0.0; 2], [1; 4], Some(&raw));
        assert_eq!(eye_of_ender_item(&tag).count, 3);
        let plain = eye_of_ender_to_nbt(Vec3::ZERO, Vec3::ZERO, [0.0; 2], [1; 4], None);
        let item = eye_of_ender_item(&plain);
        assert_eq!((&*item.item, item.count), ("minecraft:ender_eye", 1));

        let painting = Tag::compound([
            ("Pos", doubles(&[28.5, 80.0, 6.5])),
            ("facing", Tag::Byte(3)),
        ]);
        assert_eq!(
            painting_from_nbt(&painting),
            Some(([28, 80, 6], 3, "minecraft:kebab".to_string()))
        );
    }

    #[test]
    fn cloud_builder_writes_base_owner_particle_and_potion_contents() {
        let particle = Tag::compound([("type", string("minecraft:dragon_breath"))]);
        let potion = Tag::compound([("potion", string("minecraft:healing"))]);
        let raw = Tag::compound([
            ("custom_particle", particle.clone()),
            ("Owner", Tag::IntArray(vec![9, 9, 9, 9])),
            ("Particle", string("minecraft:old_string_particle")),
            ("Fire", Tag::Short(9)),
        ]);
        let save = CloudSave {
            position: Vec3::new(1.0, 64.0, 2.0),
            motion: Vec3::new(0.0, 0.1, 0.0),
            rotation: [10.0, 20.0],
            on_ground: true,
            fall_distance: 2.5,
            uuid: [1, 2, 3, 4],
            owner: Some([5, 6, 7, 8]),
            particle: Some(&particle),
            potion_contents: Some(&potion),
        };
        let tag = area_effect_cloud_to_nbt(&save, Some(&raw));
        assert_eq!(kind(&tag).as_deref(), Some("minecraft:area_effect_cloud"));
        assert_eq!(uuid(&tag), Some([1, 2, 3, 4]));
        assert_eq!(rotation(&tag), [10.0, 20.0]);
        assert_eq!(number(tag.get("OnGround")), Some(1));
        assert_eq!(float(tag.get("fall_distance")), Some(2.5));
        // A loaded Fire passes through; a fresh cloud saves Fire:-1s.
        assert_eq!(number(tag.get("Fire")), Some(9));
        assert_eq!(number(tag.get("Air")), Some(300));
        assert_eq!(number(tag.get("Invulnerable")), Some(0));
        assert_eq!(number(tag.get("PortalCooldown")), Some(0));
        assert_eq!(number(tag.get("Age")), Some(0));
        assert_eq!(number(tag.get("Duration")), Some(-1));
        assert_eq!(number(tag.get("WaitTime")), Some(20));
        assert_eq!(number(tag.get("ReapplicationDelay")), Some(20));
        assert_eq!(number(tag.get("DurationOnUse")), Some(0));
        assert_eq!(float(tag.get("Radius")), Some(3.0));
        assert_eq!(float(tag.get("RadiusPerTick")), Some(0.0));
        assert_eq!(float(tag.get("RadiusOnUse")), Some(0.0));
        assert_eq!(uuid_from_tag(tag.get("Owner")), Some([5, 6, 7, 8]));
        assert_eq!(tag.get("Particle"), Some(&particle));
        assert_eq!(tag.get("potion_contents"), Some(&potion));
        assert!(tag.get("custom_particle").is_none());
        let back = area_effect_cloud_from_nbt(&tag).unwrap();
        assert_eq!(back.position, save.position);
        assert_eq!(back.motion, save.motion);
        assert_eq!(back.rotation, save.rotation);
        assert!(back.on_ground);
        assert_eq!(back.fall_distance, 2.5);
        assert_eq!(back.owner, Some([5, 6, 7, 8]));
        assert_eq!(back.particle, Some(particle.clone()));
        assert_eq!(back.potion_contents, Some(potion.clone()));

        let cleared = CloudSave {
            position: save.position,
            motion: save.motion,
            rotation: save.rotation,
            on_ground: false,
            fall_distance: 0.0,
            uuid: save.uuid,
            owner: None,
            particle: None,
            potion_contents: None,
        };
        let tag = area_effect_cloud_to_nbt(&cleared, Some(&tag));
        assert_eq!(number(tag.get("OnGround")), Some(0));
        assert_eq!(float(tag.get("fall_distance")), Some(0.0));
        assert!(tag.get("Owner").is_none());
        assert!(tag.get("potion_contents").is_none());
        assert!(tag.get("custom_particle").is_none());
        assert_eq!(
            tag.get("Particle").and_then(|p| text(p.get("type"))).as_deref(),
            Some("minecraft:entity_effect")
        );
        assert_eq!(number(tag.get("Fire")), Some(9));

        // A fresh cloud (no loaded compound) has the 1.21.5 defaults: Fire:-1s,
        // Air 300, Duration -1, and the default entity_effect particle -1.
        let fresh = area_effect_cloud_to_nbt(&cleared, None);
        assert_eq!(number(fresh.get("Fire")), Some(-1));
        assert_eq!(number(fresh.get("Air")), Some(300));
        assert_eq!(number(fresh.get("Invulnerable")), Some(0));
        assert_eq!(number(fresh.get("PortalCooldown")), Some(0));
        assert_eq!(number(fresh.get("Duration")), Some(-1));
        assert!(fresh.get("Owner").is_none());
        assert!(fresh.get("potion_contents").is_none());
        assert_eq!(
            fresh.get("Particle"),
            Some(&Tag::compound([
                ("type", string("minecraft:entity_effect")),
                ("color", Tag::Int(-1)),
            ]))
        );
    }

    #[test]
    fn cloud_reader_defaults_missing_position_and_wraps_bare_potion_ids() {
        let bare = Tag::compound([("potion_contents", string("minecraft:poison"))]);
        let back = area_effect_cloud_from_nbt(&bare).unwrap();
        assert_eq!(back.position, Vec3::ZERO);
        assert_eq!(
            back.potion_contents,
            Some(Tag::compound([("potion", string("minecraft:poison"))]))
        );
        assert!(back.particle.is_none());
        assert!(back.owner.is_none());
    }

    #[test]
    fn falling_block_full_round_trip_keeps_rotation_on_ground_and_tile_entity_data() {
        let tile = Tag::compound([
            ("id", string("minecraft:chest")),
            ("LootTable", string("minecraft:chests/simple_dungeon")),
        ]);
        let save = FallingBlockSave {
            state: Tag::compound([("Name", string("minecraft:chest"))]),
            position: Vec3::new(1.5, 70.0, -2.5),
            motion: Vec3::new(0.0, -0.5, 0.0),
            rotation: [45.0, 15.0],
            on_ground: true,
            time: 12,
            drop_item: false,
            damage: crate::falling_block::Damage::anvil(),
            fall_distance: 3.5,
            tile_entity_data: Some(&tile),
            uuid: [1, 2, 3, 4],
        };
        let tag = falling_block_to_nbt_full(&save);
        assert_eq!(rotation(&tag), [45.0, 15.0]);
        assert_eq!(number(tag.get("OnGround")), Some(1));
        assert_eq!(tag.get("TileEntityData"), Some(&tile));
        assert_eq!(number(tag.get("Time")), Some(12));
        assert_eq!(number(tag.get("DropItem")), Some(0));
        assert_eq!(uuid(&tag), Some([1, 2, 3, 4]));
        let back = falling_block_from_nbt_full(&tag).unwrap();
        assert_eq!(back.state, save.state);
        assert_eq!(back.position, save.position);
        assert_eq!(back.motion, save.motion);
        assert_eq!(back.rotation, [45.0, 15.0]);
        assert!(back.on_ground);
        assert_eq!((back.time, back.fall_distance), (12, 3.5));
        assert!(!back.drop_item);
        assert_eq!(back.tile_entity_data, Some(tile));
        let mut cleaned = tag.clone();
        falling_block_set_tile_entity_data(&mut cleaned, None);
        assert!(cleaned.get("TileEntityData").is_none());
    }

    #[test]
    fn falling_block_defaults_a_missing_block_state_to_sand() {
        let tag = Tag::compound([
            ("Pos", doubles(&[1.5, 70.0, -2.5])),
            ("Time", Tag::Int(4)),
        ]);
        let back = falling_block_from_nbt_full(&tag).unwrap();
        assert_eq!(
            back.state,
            Tag::compound([("Name", string("minecraft:sand"))])
        );
        assert_eq!(back.position, Vec3::new(1.5, 70.0, -2.5));
        assert_eq!(back.time, 4);

        // A saved BlockState loads as-is.
        let raw = Tag::compound([
            ("Pos", doubles(&[1.5, 70.0, -2.5])),
            ("BlockState", Tag::compound([("Name", string("minecraft:gravel"))])),
        ]);
        let back = falling_block_from_nbt_full(&raw).unwrap();
        assert_eq!(
            back.state,
            Tag::compound([("Name", string("minecraft:gravel"))])
        );

        // Position is still required.
        assert!(
            falling_block_from_nbt_full(&Tag::compound([("Time", Tag::Int(1))])).is_none()
        );
    }

    #[test]
    fn other_entity_base_keys_and_interaction_display_defaults() {
        let raw = Tag::compound([("Pos", doubles(&[1.5, 64.0, 2.5]))]);
        let tag = other_entity_to_nbt(
            "minecraft:interaction",
            Vec3::new(1.5, 64.0, 2.5),
            [10.0, 20.0],
            [1, 2, 3, 4],
            Some(&raw),
        );
        assert_eq!(kind(&tag).as_deref(), Some("minecraft:interaction"));
        assert_eq!(uuid(&tag), Some([1, 2, 3, 4]));
        assert_eq!(rotation(&tag), [10.0, 20.0]);
        assert_eq!(float(tag.get("width")), Some(1.0));
        assert_eq!(float(tag.get("height")), Some(1.0));
        assert_eq!(number(tag.get("response")), Some(0));
        // A fresh 1.21.5 entity saves Fire:-1s; loaded values pass through
        // (checked in `other_entity_fresh_displays_and_loaded_base_keys`).
        assert_eq!(number(tag.get("Fire")), Some(-1));
        assert_eq!(number(tag.get("Air")), Some(300));
        assert_eq!(number(tag.get("Invulnerable")), Some(0));
        assert_eq!(number(tag.get("PortalCooldown")), Some(0));

        let display = other_entity_to_nbt(
            "minecraft:text_display",
            Vec3::ZERO,
            [0.0, 0.0],
            [1; 4],
            None,
        );
        assert_eq!(text(display.get("billboard")).as_deref(), Some("fixed"));
        assert_eq!(float(display.get("width")), Some(0.0));
        assert_eq!(float(display.get("view_range")), Some(1.0));
        assert_eq!(number(display.get("line_width")), Some(200));
        assert_eq!(number(display.get("background")), Some(0x4000_0000));
        assert_eq!(number(display.get("text_opacity")), Some(-1));
        assert_eq!(text(display.get("alignment")).as_deref(), Some("center"));
        assert_eq!(
            display.get("transformation"),
            Some(&Tag::compound([
                ("left_rotation", floats(&[0.0_f32, 0.0, 0.0, 1.0])),
                ("right_rotation", floats(&[0.0_f32, 0.0, 0.0, 1.0])),
                ("scale", floats(&[1.0_f32, 1.0, 1.0])),
                ("translation", floats(&[0.0_f32, 0.0, 0.0])),
            ]))
        );
        assert_eq!(number(display.get("teleport_duration")), Some(0));
        // Display.Brightness is nullable: absent unless the raw tag set it.
        assert!(display.get("brightness").is_none());
        let brightness = Tag::compound([
            ("block", Tag::Int(5)),
            ("sky", Tag::Int(10)),
        ]);
        let raw = Tag::compound([("brightness", brightness.clone())]);
        let display = other_entity_to_nbt(
            "minecraft:block_display",
            Vec3::ZERO,
            [0.0, 0.0],
            [1; 4],
            Some(&raw),
        );
        assert_eq!(display.get("brightness"), Some(&brightness));
        assert_eq!(
            display.get("block_state"),
            Some(&Tag::compound([("Name", string("minecraft:air"))]))
        );
        assert_eq!(
            display.get("transformation"),
            Some(&Tag::compound([
                ("left_rotation", floats(&[0.0_f32, 0.0, 0.0, 1.0])),
                ("right_rotation", floats(&[0.0_f32, 0.0, 0.0, 1.0])),
                ("scale", floats(&[1.0_f32, 1.0, 1.0])),
                ("translation", floats(&[0.0_f32, 0.0, 0.0])),
            ]))
        );
    }

    #[test]
    fn other_entity_fresh_displays_and_loaded_base_keys() {
        let identity = Tag::compound([
            ("left_rotation", floats(&[0.0_f32, 0.0, 0.0, 1.0])),
            ("right_rotation", floats(&[0.0_f32, 0.0, 0.0, 1.0])),
            ("scale", floats(&[1.0_f32, 1.0, 1.0])),
            ("translation", floats(&[0.0_f32, 0.0, 0.0])),
        ]);
        for (id, key, value) in [
            ("minecraft:item_display", "item_display", string("none")),
            (
                "minecraft:block_display",
                "block_state",
                Tag::compound([("Name", string("minecraft:air"))]),
            ),
            ("minecraft:text_display", "alignment", string("center")),
        ] {
            let tag = other_entity_to_nbt(id, Vec3::ZERO, [0.0, 0.0], [1; 4], None);
            assert_eq!(tag.get("Fire"), Some(&Tag::Short(-1)), "{id}");
            assert_eq!(tag.get("Air"), Some(&Tag::Short(300)), "{id}");
            assert_eq!(tag.get("Invulnerable"), Some(&Tag::Byte(0)), "{id}");
            assert_eq!(tag.get("PortalCooldown"), Some(&Tag::Int(0)), "{id}");
            assert_eq!(tag.get("OnGround"), Some(&Tag::Byte(0)), "{id}");
            assert_eq!(float(tag.get("fall_distance")), Some(0.0), "{id}");
            assert_eq!(tag.get("transformation"), Some(&identity), "{id}");
            assert_eq!(tag.get(key), Some(&value), "{id}");
            assert_eq!(number(tag.get("teleport_duration")), Some(0), "{id}");
        }
        // A marker gets the base defaults and no display fields.
        let marker = other_entity_to_nbt(
            "minecraft:marker",
            Vec3::new(1.0, 2.0, 3.0),
            [5.0, 6.0],
            [1; 4],
            None,
        );
        assert_eq!(marker.get("Fire"), Some(&Tag::Short(-1)));
        assert_eq!(marker.get("transformation"), None);
        assert!(
            marker.get("item_display").is_none()
                && marker.get("block_state").is_none()
                && marker.get("alignment").is_none()
        );

        // A loaded compound's base values and custom keys survive; the
        // display's teleport_duration is clamped to 0..=59.
        let raw = Tag::compound([
            ("Fire", Tag::Short(5)),
            ("Air", Tag::Short(40)),
            ("Invulnerable", Tag::Byte(1)),
            ("PortalCooldown", Tag::Int(12)),
            ("teleport_duration", Tag::Int(100)),
            ("block_state", Tag::compound([("Name", string("minecraft:stone"))])),
            ("custom:key", Tag::Int(7)),
        ]);
        let tag = other_entity_to_nbt(
            "minecraft:block_display",
            Vec3::ZERO,
            [0.0, 0.0],
            [1; 4],
            Some(&raw),
        );
        assert_eq!(tag.get("Fire"), Some(&Tag::Short(5)));
        assert_eq!(tag.get("Air"), Some(&Tag::Short(40)));
        assert_eq!(tag.get("Invulnerable"), Some(&Tag::Byte(1)));
        assert_eq!(tag.get("PortalCooldown"), Some(&Tag::Int(12)));
        assert_eq!(tag.get("teleport_duration"), Some(&Tag::Int(59)));
        assert_eq!(
            tag.get("block_state"),
            Some(&Tag::compound([("Name", string("minecraft:stone"))]))
        );
        assert_eq!(tag.get("custom:key"), Some(&Tag::Int(7)));
        let raw = Tag::compound([("teleport_duration", Tag::Int(-5))]);
        let tag = other_entity_to_nbt(
            "minecraft:text_display",
            Vec3::ZERO,
            [0.0, 0.0],
            [1; 4],
            Some(&raw),
        );
        assert_eq!(tag.get("teleport_duration"), Some(&Tag::Int(0)));
        let raw = Tag::compound([("teleport_duration", Tag::Byte(7))]);
        let tag = other_entity_to_nbt(
            "minecraft:item_display",
            Vec3::ZERO,
            [0.0, 0.0],
            [1; 4],
            Some(&raw),
        );
        assert_eq!(tag.get("teleport_duration"), Some(&Tag::Int(7)));
    }

    #[test]
    fn armor_stand_loads_and_saves_its_full_rotation() {
        let tag = Tag::compound([
            ("Pos", doubles(&[0.0, 64.0, 0.0])),
            ("Rotation", floats(&[30.0, -15.0])),
        ]);
        let stand = armor_stand_from_nbt(&tag, 7).unwrap();
        assert_eq!((stand.yaw, stand.pitch), (30.0, -15.0));
        let saved = armor_stand_to_nbt(&stand, [0; 4], Some(&tag));
        assert_eq!(rotation(&saved), [30.0, -15.0]);
        let back = armor_stand_from_nbt(&saved, 7).unwrap();
        assert_eq!((back.yaw, back.pitch), (30.0, -15.0));
    }

    #[test]
    fn armor_stand_clears_absent_optional_keys() {
        let stand = ArmorStand::new(1, Vec3::ZERO, 0.0);
        let raw = Tag::compound([
            ("CustomName", string("Old")),
            ("current_impulse_context_reset_grace_time", Tag::Int(40)),
            ("Silent", Tag::Byte(1)),
        ]);
        let saved = armor_stand_to_nbt(&stand, [0; 4], Some(&raw));
        assert!(saved.get("CustomName").is_none());
        assert!(saved.get("current_impulse_context_reset_grace_time").is_none());
        // Unmodelled raw fields still survive.
        assert_eq!(saved.get("Silent"), Some(&Tag::Byte(1)));
    }

    /// `LivingEntity.addAdditionalSaveData` always writes `HurtByTimestamp`;
    /// an armor stand keeps a loaded value and defaults to zero.
    #[test]
    fn armor_stand_saves_hurt_by_timestamp() {
        let stand = ArmorStand::new(1, Vec3::ZERO, 0.0);
        let fresh = armor_stand_to_nbt(&stand, [0; 4], None);
        assert_eq!(fresh.get("HurtByTimestamp"), Some(&Tag::Int(0)));
        let raw = Tag::compound([("HurtByTimestamp", Tag::Int(99))]);
        let saved = armor_stand_to_nbt(&stand, [0; 4], Some(&raw));
        assert_eq!(saved.get("HurtByTimestamp"), Some(&Tag::Int(99)));
    }
}

#[cfg(test)]
mod item_frame_and_painting_nbt_tests {
    use super::*;

    #[test]
    fn item_frame_facing_uses_the_3d_legacy_byte_codec() {
        let frame = |facing: Option<Tag>| {
            let mut fields = vec![
                ("id", string("minecraft:item_frame")),
                ("Pos", doubles(&[0.5, 64.0, 0.5])),
            ];
            if let Some(f) = facing {
                fields.push(("Facing", f));
            }
            item_frame_from_nbt(&Tag::compound(fields), 1).unwrap()
        };
        assert_eq!(frame(None).facing, 0, "missing Facing is DOWN");
        assert_eq!(frame(Some(Tag::Byte(-1))).facing, 1, "-1 wraps to UP");
        assert_eq!(frame(Some(Tag::Byte(7))).facing, 1);
        assert_eq!(frame(Some(Tag::Int(300))).facing, 2, "Int 300 -> byte 44 -> 2");
        assert_eq!(frame(Some(Tag::Byte(6))).facing, 0);
        assert_eq!(frame(Some(Tag::Byte(3))).facing, 3);
        assert_eq!(frame(Some(Tag::Int(-1))).facing, 1);
        // Saving writes the live 3D direction as a byte.
        let loaded = frame(Some(Tag::Int(300)));
        let saved = item_frame_to_nbt(&loaded, [1; 4], None);
        assert_eq!(saved.get("Facing"), Some(&Tag::Byte(2)));
    }

    #[test]
    fn item_frame_rotation_follows_its_facing() {
        for (facing, yaw) in [
            (0u8, 0.0_f32),
            (1, 0.0),
            (2, 180.0),
            (3, 0.0),
            (4, 90.0),
            (5, 270.0),
        ] {
            for id in ["minecraft:item_frame", "minecraft:glow_item_frame"] {
                let raw = Tag::compound([
                    ("id", string(id)),
                    ("Pos", doubles(&[0.5, 64.0, 0.5])),
                    ("Facing", Tag::Byte(facing as i8)),
                ]);
                let frame = item_frame_from_nbt(&raw, 1).unwrap();
                let saved = item_frame_to_nbt(&frame, [1; 4], Some(&raw));
                assert_eq!(rotation(&saved), [yaw, 0.0], "{id} facing={facing}");
                assert_eq!(saved.get("Facing"), Some(&Tag::Byte(facing as i8)));
            }
        }
        // A V0 glow item frame with Facing:2b and Rotation:[180,0] stays
        // canonical, and keeps its loaded Invulnerable.
        let raw = Tag::compound([
            ("id", string("minecraft:glow_item_frame")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            ("Facing", Tag::Byte(2)),
            ("Rotation", floats(&[180.0, 0.0])),
            ("Invulnerable", Tag::Byte(1)),
        ]);
        let frame = item_frame_from_nbt(&raw, 1).unwrap();
        let saved = item_frame_to_nbt(&frame, [1; 4], Some(&raw));
        assert_eq!(rotation(&saved), [180.0, 0.0]);
        assert_eq!(saved.get("Invulnerable"), Some(&Tag::Byte(1)));
    }

    #[test]
    fn painting_facing_uses_the_2d_legacy_byte_codec() {
        let painting = |facing: Option<Tag>| {
            let mut fields = vec![("Pos", doubles(&[28.5, 80.0, 6.5]))];
            if let Some(f) = facing {
                fields.push(("facing", f));
            }
            painting_from_nbt(&Tag::compound(fields)).unwrap().1
        };
        assert_eq!(painting(None), 0, "missing facing is SOUTH");
        assert_eq!(painting(Some(Tag::Byte(-1))), 1, "-1 wraps to WEST");
        assert_eq!(painting(Some(Tag::Int(255))), 1);
        assert_eq!(painting(Some(Tag::Byte(2))), 2);
        assert_eq!(painting(Some(Tag::Byte(4))), 0);
        assert_eq!(painting(Some(Tag::Int(6))), 2);
    }

    #[test]
    fn attached_block_pos_is_strictly_under_sixteen_blocks_from_pos() {
        let frame_pos = |block_pos: Option<Tag>, pos: Option<Tag>| {
            let mut fields = vec![("id", string("minecraft:item_frame"))];
            if let Some(p) = pos {
                fields.push(("Pos", p));
            }
            if let Some(b) = block_pos {
                fields.push(("block_pos", b));
            }
            item_frame_from_nbt(&Tag::compound(fields), 1).unwrap().pos
        };
        let pos = || doubles(&[0.5, 64.5, 0.5]);
        // The block position derives from floor(Pos): [0, 64, 0].
        assert_eq!(
            frame_pos(Some(Tag::IntArray(vec![15, 64, 0])), Some(pos())),
            [15, 64, 0]
        );
        assert_eq!(
            frame_pos(Some(Tag::IntArray(vec![16, 64, 0])), Some(pos())),
            [0, 64, 0]
        );
        assert_eq!(
            frame_pos(Some(Tag::IntArray(vec![0, 64, -16])), Some(pos())),
            [0, 64, 0]
        );
        assert_eq!(
            frame_pos(Some(Tag::IntArray(vec![0, 80, 0])), Some(pos())),
            [0, 64, 0],
            "16 vertically is not closer"
        );
        assert_eq!(
            frame_pos(Some(Tag::IntArray(vec![0, 79, 0])), Some(pos())),
            [0, 79, 0]
        );
        assert_eq!(
            frame_pos(Some(Tag::IntArray(vec![1, 2])), Some(pos())),
            [0, 64, 0],
            "malformed block_pos"
        );
        assert_eq!(
            frame_pos(Some(string("far")), Some(pos())),
            [0, 64, 0]
        );
        assert_eq!(frame_pos(None, Some(pos())), [0, 64, 0]);
        // Missing Pos defaults to Vec3.ZERO, so the derived block is [0, 0, 0].
        assert_eq!(frame_pos(None, None), [0, 0, 0]);
        assert_eq!(
            frame_pos(Some(Tag::IntArray(vec![1, 2, 3])), None),
            [1, 2, 3]
        );
        assert_eq!(
            frame_pos(Some(Tag::IntArray(vec![16, 0, 0])), None),
            [0, 0, 0]
        );
        // A painting applies the same validation.
        let painting = Tag::compound([
            ("Pos", doubles(&[0.5, 64.5, 0.5])),
            ("block_pos", Tag::IntArray(vec![20, 64, 0])),
            ("variant", string("minecraft:kebab")),
        ]);
        assert_eq!(painting_from_nbt(&painting).unwrap().0, [0, 64, 0]);
    }

    #[test]
    fn a_frames_item_is_kept_at_count_one() {
        let raw = Tag::compound([
            ("id", string("minecraft:item_frame")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            (
                "Item",
                Tag::compound([
                    ("id", string("minecraft:stone")),
                    ("count", Tag::Int(3)),
                ]),
            ),
        ]);
        let frame = item_frame_from_nbt(&raw, 1).unwrap();
        assert_eq!(frame.item.as_ref().unwrap().count, 1);
        let saved = item_frame_to_nbt(&frame, [1; 4], Some(&raw));
        assert_eq!(
            number(saved.get("Item").unwrap().get("count")),
            Some(1)
        );
    }
}

#[cfg(test)]
mod active_effect_codec_tests {
    use super::*;
    use crate::mobs::Species;

    fn pig() -> (Mob, HashMap<String, Arc<MobType>>) {
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        let ty = Arc::make_mut(&mut kind);
        ty.id = "minecraft:pig".into();
        ty.species = Species::Pig;
        let types: HashMap<String, Arc<MobType>> = [(kind.id.clone(), kind.clone())].into();
        (Mob::new(1, kind, Vec3::ZERO, 0.0), types)
    }

    #[test]
    fn active_effects_omit_zero_duration_and_amplifier_and_always_write_show_icon() {
        let (mut m, _) = pig();
        m.extra.effects = vec![
            ("minecraft:speed", 0, 0),
            ("minecraft:slowness", 200, 2),
            ("minecraft:poison", 100, 0),
        ];
        m.extra.ambient_effects = vec!["minecraft:poison"];
        m.extra.hidden_effects = vec!["minecraft:slowness"];
        let tag = mob_to_nbt(&m, [0; 4], None, None);
        let Some(Tag::List(effects)) = tag.get("active_effects") else {
            panic!("no active_effects");
        };
        assert_eq!(effects.len(), 3);
        // speed: duration 0 and amplifier 0 are both omitted; show_icon is 1b.
        assert_eq!(
            text(effects[0].get("id")).as_deref(),
            Some("minecraft:speed")
        );
        assert!(effects[0].get("duration").is_none());
        assert!(effects[0].get("amplifier").is_none());
        assert_eq!(effects[0].get("show_icon"), Some(&Tag::Byte(1)));
        assert!(effects[0].get("show_particles").is_none());
        // slowness: duration/amplifier written with a Byte amplifier, hidden.
        assert_eq!(number(effects[1].get("duration")), Some(200));
        assert_eq!(effects[1].get("amplifier"), Some(&Tag::Byte(2)));
        assert_eq!(effects[1].get("show_particles"), Some(&Tag::Byte(0)));
        assert_eq!(effects[1].get("show_icon"), Some(&Tag::Byte(0)));
        // poison: duration 100, amplifier omitted, ambient true, icon shown.
        assert_eq!(number(effects[2].get("duration")), Some(100));
        assert!(effects[2].get("amplifier").is_none());
        assert_eq!(effects[2].get("ambient"), Some(&Tag::Byte(1)));
        assert_eq!(effects[2].get("show_icon"), Some(&Tag::Byte(1)));
    }

    #[test]
    fn active_effect_defaults_and_byte_amplifier_load() {
        let (_, types) = pig();
        let raw = Tag::compound([
            ("id", string("minecraft:pig")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            (
                "active_effects",
                Tag::List(vec![
                    Tag::compound([("id", string("minecraft:speed"))]),
                    Tag::compound([
                        ("id", string("minecraft:slowness")),
                        ("show_particles", Tag::Byte(0)),
                    ]),
                    Tag::compound([
                        ("id", string("minecraft:poison")),
                        ("show_icon", Tag::Byte(0)),
                    ]),
                    Tag::compound([
                        ("id", string("minecraft:regeneration")),
                        ("amplifier", Tag::Byte(-1)),
                        ("duration", Tag::Int(50)),
                    ]),
                    Tag::compound([
                        ("id", string("minecraft:haste")),
                        ("show_particles", Tag::Byte(0)),
                        ("show_icon", Tag::Byte(1)),
                    ]),
                ]),
            ),
        ]);
        let loaded = mob_from_nbt(&raw, &types, 1, None).unwrap();
        assert_eq!(
            loaded.extra.effects,
            vec![
                ("minecraft:speed", 0, 0),
                ("minecraft:slowness", 0, 0),
                ("minecraft:poison", 0, 0),
                ("minecraft:regeneration", 50, 255),
                ("minecraft:haste", 0, 0),
            ]
        );
        assert!(!loaded.extra.hidden_effects.contains(&"minecraft:speed"));
        assert!(loaded.extra.hidden_effects.contains(&"minecraft:slowness"));
        // Explicit show_icon:0b with show_particles defaulting true is modelled
        // as hidden too (the single flag also hides particles on re-save).
        assert!(loaded.extra.hidden_effects.contains(&"minecraft:poison"));
        assert!(!loaded.extra.hidden_effects.contains(&"minecraft:regeneration"));
        // Explicit show_particles:0b wins even with show_icon:1b.
        assert!(loaded.extra.hidden_effects.contains(&"minecraft:haste"));
    }
}

#[cfg(test)]
mod arrow_effect_component_tests {
    use super::*;
    use crate::items::ItemStack;

    fn arrow(effect: Option<(&'static str, i32)>) -> Projectile {
        Projectile::new(
            ProjectileKind::Arrow {
                base_damage: 2.0,
                critical: false,
                effect,
            },
            Vec3::new(0.5, 64.0, 0.5),
            Some(Who::Mob(7)),
        )
    }

    #[test]
    fn stray_and_bogged_arrows_save_the_effect_in_potion_contents() {
        for (effect, duration) in [("minecraft:slowness", 600), ("minecraft:poison", 100)] {
            let mut p = arrow(Some((effect, duration)));
            {
                let a = p.arrow.as_mut().unwrap();
                a.pickup_item = ItemStack::new("minecraft:arrow", 1);
                a.pickup_item.data_mut().set_other(
                    "minecraft:custom_name",
                    Some(Tag::String("Fletched".into())),
                );
            }
            let tag = arrow_to_nbt(&p, [1, 2, 3, 4], Some([5, 6, 7, 8]), None, None).unwrap();
            assert_eq!(kind(&tag).as_deref(), Some("minecraft:arrow"));
            let item = tag.get("item").unwrap();
            assert_eq!(text(item.get("id")).as_deref(), Some("minecraft:arrow"));
            assert_eq!(number(item.get("count")), Some(1));
            let components = item.get("components").unwrap();
            assert_eq!(
                components.get("minecraft:custom_name"),
                Some(&string("Fletched"))
            );
            let potion = components.get("minecraft:potion_contents").unwrap();
            assert_eq!(potion, &custom_effect_potion_contents(effect, duration));
            let Some(Tag::List(effects)) = potion.get("custom_effects") else {
                panic!("custom_effects");
            };
            assert_eq!(effects.len(), 1);
            assert_eq!(text(effects[0].get("id")).as_deref(), Some(effect));
            assert_eq!(
                number(effects[0].get("duration")),
                Some(i64::from(duration))
            );
            assert_eq!(effects[0].get("amplifier"), None);
            assert_eq!(effects[0].get("show_icon"), Some(&Tag::Byte(1)));
            assert_eq!(effects[0].get("show_particles"), None);
            // Loading reads the first custom effect back even without a
            // caller-supplied tipper closure.
            let (back, _) = arrow_from_nbt(&tag, None, |_| None).unwrap();
            match &back.kind {
                ProjectileKind::Arrow {
                    effect: loaded, ..
                } => {
                    assert_eq!(*loaded, Some((effect, duration)));
                }
                other => panic!("expected an arrow, got {other:?}"),
            }
            let back_item = &back.arrow.as_ref().unwrap().pickup_item;
            assert_eq!(
                back_item.custom_potion_effects(),
                vec![(effect.to_string(), duration, 0)]
            );
            let resaved =
                arrow_to_nbt(&back, [1, 2, 3, 4], None, None, Some(&tag)).unwrap();
            assert_eq!(
                resaved
                    .get("item")
                    .and_then(|i| i.get("components"))
                    .and_then(|c| c.get("minecraft:potion_contents")),
                Some(&custom_effect_potion_contents(effect, duration))
            );
        }
    }

    #[test]
    fn arrow_to_nbt_keeps_existing_potion_contents() {
        let mut p = arrow(Some(("minecraft:slowness", 600)));
        let mut tipped = ItemStack::new("minecraft:tipped_arrow", 1).with_potion("minecraft:poison");
        tipped
            .data_mut()
            .set_other("minecraft:custom_name", Some(Tag::String("Tipped".into())));
        p.arrow.as_mut().unwrap().pickup_item = tipped;
        let tag = arrow_to_nbt(&p, [1; 4], None, None, None).unwrap();
        let item = tag.get("item").and_then(item_from_nbt).unwrap();
        assert_eq!(&*item.item, "minecraft:tipped_arrow");
        assert_eq!(item.potion(), Some("minecraft:poison"));
        assert!(item.custom_potion_effects().is_empty());
        assert_eq!(item.custom_name().as_deref(), Some("Tipped"));
    }

    #[test]
    fn arrow_effect_from_item_scales_tipped_arrows_and_components() {
        let plain = ItemStack::new("minecraft:arrow", 1);
        assert_eq!(item_arrow_effect(&plain), None);
        let mut stray = plain.clone();
        set_item_custom_effect(&mut stray, "minecraft:slowness", 600);
        assert_eq!(
            item_arrow_effect(&stray),
            Some(("minecraft:slowness", 600))
        );
        let tipped =
            ItemStack::new("minecraft:tipped_arrow", 1).with_potion("minecraft:long_poison");
        assert_eq!(item_arrow_effect(&tipped), Some(("minecraft:poison", 225)));
        let mut custom_tipped = ItemStack::new("minecraft:tipped_arrow", 1);
        set_item_custom_effect(&mut custom_tipped, "minecraft:poison", 600);
        assert_eq!(
            item_arrow_effect(&custom_tipped),
            Some(("minecraft:poison", 75))
        );
        custom_tipped.data_mut().set_other(
            "minecraft:potion_duration_scale",
            Some(Tag::Float(0.5f32.to_bits())),
        );
        assert_eq!(
            item_arrow_effect(&custom_tipped),
            Some(("minecraft:poison", 300))
        );
        // Instant-only effects yield no lasting arrow effect.
        let healing = ItemStack::new("minecraft:tipped_arrow", 1).with_potion("minecraft:healing");
        assert_eq!(item_arrow_effect(&healing), None);
        // A saved tipped arrow still loads its potion's effect at an eighth.
        let item = ItemStack::new("minecraft:tipped_arrow", 1).with_potion("minecraft:poison");
        let tag = Tag::compound([
            ("id", string("minecraft:arrow")),
            ("Pos", doubles(&[0.5, 64.0, 0.5])),
            ("item", item_to_nbt(&item)),
        ]);
        let (back, _) = arrow_from_nbt(&tag, None, |_| None).unwrap();
        match &back.kind {
            ProjectileKind::Arrow { effect, .. } => {
                assert_eq!(*effect, Some(("minecraft:poison", 112)));
            }
            other => panic!("expected an arrow, got {other:?}"),
        }
    }

    #[test]
    fn arrow_potion_color_reads_custom_effects_and_custom_color() {
        let mut state = crate::arrows::ArrowState::new(horizon_core::random::LegacyRandom::new(1));
        assert_eq!(state.potion_color(), None);
        set_item_custom_effect(&mut state.pickup_item, "minecraft:slowness", 600);
        assert_eq!(
            state.potion_color(),
            Some(crate::brewing::effect("slowness").unwrap().color)
        );
        state.pickup_item = ItemStack::new("minecraft:arrow", 1);
        set_item_custom_effect(&mut state.pickup_item, "minecraft:slowness", 600);
        // A custom colour on the potion contents wins over the effects' mix.
        state.pickup_item.data_mut().potion_extra.push((
            "custom_color".to_owned(),
            Tag::Int(0x123456),
        ));
        assert_eq!(state.potion_color(), Some(0x123456));
        state.pickup_item = ItemStack::new("minecraft:arrow", 1);
        assert_eq!(state.potion_color(), None);
    }

    #[test]
    fn drowned_trident_projectile_saves_and_round_trips_disallowed_pickup() {
        let start = Vec3::new(1.5, 64.0, 2.5);
        let mut p = Projectile::new(ProjectileKind::Trident, start, Some(Who::Mob(7)));
        let trident = ItemStack::new("minecraft:trident", 1);
        {
            let a = p.arrow.as_mut().unwrap();
            a.set_item(&trident);
            assert_eq!(a.pickup, Pickup::Disallowed);
        }
        p.velocity = Vec3::new(0.2, 0.1, -0.3);
        p.left_owner = true;
        p.arrow.as_mut().unwrap().dealt_damage = true;
        p.arrow.as_mut().unwrap().has_been_shot = true;
        assert!(saved_with_chunk(&p));
        let tag = arrow_to_nbt(&p, [1, 2, 3, 4], Some([5, 6, 7, 8]), None, None).unwrap();
        assert_eq!(kind(&tag).as_deref(), Some("minecraft:trident"));
        assert_eq!(tag.get("pickup"), Some(&Tag::Byte(0)));
        assert_eq!(tag.get("DealtDamage"), Some(&Tag::Byte(1)));
        assert_eq!(tag.get("LeftOwner"), Some(&Tag::Byte(1)));
        assert_eq!(number(tag.get("HasBeenShot")), Some(1));
        assert_eq!(uuid_from_tag(tag.get("Owner")), Some([5, 6, 7, 8]));
        assert_eq!(float(tag.get("damage")), Some(2.0));
        assert_eq!(number(tag.get("crit")), Some(0));
        assert_eq!(number(tag.get("PierceLevel")), Some(0));
        assert_eq!(
            text(tag.get("SoundEvent")).as_deref(),
            Some("minecraft:item.trident.hit_ground")
        );
        assert_eq!(
            text(tag.get("item").unwrap().get("id")).as_deref(),
            Some("minecraft:trident")
        );
        assert!(tag.get("NoGravity").is_none());
        let n = trident_from_nbt(&tag).unwrap();
        assert_eq!(n.pickup, Pickup::Disallowed);
        assert_eq!(&*n.item.item, "minecraft:trident");
        assert!(n.dealt_damage && n.has_been_shot && n.left_owner);
        for (pickup, byte) in [
            (Pickup::Disallowed, 0_i8),
            (Pickup::Allowed, 1),
            (Pickup::CreativeOnly, 2),
        ] {
            let saved = trident_to_nbt(
                &TridentSave {
                    position: start,
                    motion: p.velocity,
                    yaw: 0.0,
                    pitch: 0.0,
                    in_ground: false,
                    life: 0,
                    shake: 0,
                    dealt_damage: true,
                    pickup,
                    no_gravity: false,
                    fire_ticks: 0,
                    item: &trident,
                },
                [1, 2, 3, 4],
                None,
            );
            assert_eq!(saved.get("pickup"), Some(&Tag::Byte(byte)));
            assert_eq!(trident_from_nbt(&saved).unwrap().pickup, pickup);
        }
        let mut bare = Projectile::new(ProjectileKind::Trident, Vec3::ZERO, None);
        assert!(saved_with_chunk(&bare));
        bare.arrow = None;
        assert!(!saved_with_chunk(&bare));
        assert!(arrow_to_nbt(&bare, [1; 4], None, None, None).is_none());
    }
}
