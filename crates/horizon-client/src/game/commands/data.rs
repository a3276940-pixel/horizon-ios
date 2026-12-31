//! `/data` (DataCommands), `/tag` (TagCommand) and `/summon` with NBT: entity,
//! block entity and storage data accessors over the game state.
use super::{Arg, Context, Game, R, Target, err};
use horizon_client::{
    data_cmd::{self, Op, path_error},
    entity_nbt,
    mobs::Who,
    nbt_path::NbtPath,
    projectiles::ProjectileKind,
    save,
    scoreboard_cmd::{Holder, Tracker, format_list},
    snbt,
    text::Text,
};
use horizon_core::geometry::Vec3;
use horizon_world::nbt::{Compound, JavaString, Tag, parse_snbt};

/// A `DataAccessor`.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::game) enum DataRef {
    Entity(Target),
    Block([i32; 3]),
    Storage(String),
}

fn empty() -> Tag {
    Tag::Compound(Compound::new())
}
fn set_key(tag: &mut Tag, key: &str, value: Tag) {
    if let Tag::Compound(c) = tag {
        c.insert(JavaString::from(key), value);
    }
}
/// The entity id of a target that has one (not a player).
fn target_entity_id(t: Target) -> Option<u32> {
    match t {
        Target::Mob(id)
        | Target::Item(id)
        | Target::Orb(id)
        | Target::Projectile(id)
        | Target::Stand(id)
        | Target::Frame(id)
        | Target::Painting(id)
        | Target::Boat(id)
        | Target::Cart(id)
        | Target::Other(id)
        | Target::Fangs(id)
        | Target::Crystal(id)
        | Target::Dragon(id)
        | Target::Tnt(id)
        | Target::Falling(id)
        | Target::Rocket(id)
        | Target::Trident(id)
        | Target::Spawner(id)
        | Target::Cloud(id) => Some(id),
        Target::Player | Target::Guest(_) => None,
    }
}
/// `EntityType.loadEntityRecursive` snaps every entity of the stack,
/// passengers included, to the position (`/summon`, `native_summon`).
pub(in crate::game) fn place_summoned(tag: &mut Tag, pos: [f64; 3]) {
    let p = pos.map(|v| Tag::Double(v.to_bits()));
    set_key(tag, "Pos", Tag::List(p.to_vec()));
    // Entity.load: an absent Fire reads as 0 (until the entity moves).
    if tag.get("Fire").is_none() {
        set_key(tag, "Fire", Tag::Short(0));
    }
    if tag.get("Rotation").is_none() {
        set_key(
            tag,
            "Rotation",
            Tag::List(vec![
                Tag::Float(0.0f32.to_bits()),
                Tag::Float(0.0f32.to_bits()),
            ]),
        );
    }
    if let Tag::Compound(c) = tag
        && let Some(Tag::List(riders)) = c.get_mut(&"Passengers".into())
    {
        for r in riders {
            if matches!(r, Tag::Compound(_)) {
                place_summoned(r, pos);
            }
        }
    }
}

/// `Entity.load`'s `Motion`: a component whose magnitude exceeds 10 is zeroed.
fn loaded_motion(tag: &Tag) -> Vec3 {
    let m = entity_nbt::motion(tag);
    Vec3::new(
        if m.x.abs() > 10.0 { 0.0 } else { m.x },
        if m.y.abs() > 10.0 { 0.0 } else { m.y },
        if m.z.abs() > 10.0 { 0.0 } else { m.z },
    )
}
fn doubles3(v: Vec3) -> Tag {
    Tag::List(vec![
        Tag::Double(v.x.to_bits()),
        Tag::Double(v.y.to_bits()),
        Tag::Double(v.z.to_bits()),
    ])
}
/// `Entity.load` defaults an absent or malformed `Pos` to `Vec3.ZERO`; parsers
/// that require coordinates get that default before decoding.
fn with_default_pos(tag: &mut Tag) {
    if entity_nbt::position(tag).is_none() {
        set_key(tag, "Pos", doubles3(Vec3::ZERO));
    }
}
/// `ItemEntity.readAdditionalSaveData`'s `setItem(ItemStack.parseOptional)`:
/// `None` when the merged stack is absent, air, an invalid identifier or its
/// count is outside the codec's 1..=99 range (the entity is discarded).
fn non_empty_item_stack(tag: &Tag) -> Option<horizon_client::items::ItemStack> {
    let item = tag.get("Item")?;
    if !matches!(item, Tag::Compound(_)) {
        return None;
    }
    if let Some(count) = item.get("count").or_else(|| item.get("Count"))
        && save::number(Some(count)).is_none_or(|v| !(1..=99).contains(&v))
    {
        return None;
    }
    save::item_from_nbt(item)
}
/// `Entity.load` plus `TextDisplay.readAdditionalSaveData` for an unsimulated
/// entity's merged compound: the loaded position/rotation are normalized into
/// the stored compound with the `Entity.load` base defaults (`Fire`, `Air`,
/// `Motion`, `OnGround`, `Invulnerable`, `PortalCooldown`, `fall_distance`)
/// and the entity keeps its existing `id` and `UUID`. A `text_display` whose
/// merged compound lacks `text` keeps the previous raw text (vanilla only sets
/// the text when the key is present).
fn load_other_entity(
    kind: &str,
    mut tag: Tag,
    previous_raw: Option<&Tag>,
    uuid: [i32; 4],
) -> (Tag, Vec3, [f32; 2]) {
    let short = kind.strip_prefix("minecraft:").unwrap_or(kind);
    let position = entity_nbt::position(&tag).unwrap_or(Vec3::ZERO);
    let [yaw, pitch] = entity_nbt::rotation(&tag);
    let motion = loaded_motion(&tag);
    let on_ground = entity_nbt::flag(&tag, "OnGround");
    let invulnerable = entity_nbt::flag(&tag, "Invulnerable");
    let fire = save::number(tag.get("Fire")).unwrap_or(0);
    let air = save::number(tag.get("Air")).unwrap_or(300);
    let portal = save::number(tag.get("PortalCooldown")).unwrap_or(0) as i32;
    let fall_distance = save::float(tag.get("fall_distance")).unwrap_or(0.0);
    if short == "text_display"
        && tag.get("text").is_none()
        && let Some(text) = previous_raw.and_then(|raw| raw.get("text")).cloned()
    {
        set_key(&mut tag, "text", text);
    }
    if matches!(short, "item_display" | "block_display" | "text_display")
        && tag.get("teleport_duration").is_some()
    {
        let duration = save::number(tag.get("teleport_duration"))
            .unwrap_or(0)
            .clamp(0, 59) as i32;
        set_key(&mut tag, "teleport_duration", Tag::Int(duration));
    }
    let short_i16 = |v: i64| v.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16;
    set_key(&mut tag, "id", Tag::String(kind.into()));
    set_key(&mut tag, "UUID", Tag::IntArray(uuid.to_vec()));
    set_key(&mut tag, "Pos", doubles3(position));
    set_key(&mut tag, "Motion", doubles3(motion));
    set_key(
        &mut tag,
        "Rotation",
        Tag::List(vec![
            Tag::Float(yaw.to_bits()),
            Tag::Float(pitch.to_bits()),
        ]),
    );
    set_key(&mut tag, "OnGround", Tag::Byte(i8::from(on_ground)));
    set_key(
        &mut tag,
        "Invulnerable",
        Tag::Byte(i8::from(invulnerable)),
    );
    set_key(&mut tag, "Fire", Tag::Short(short_i16(fire)));
    set_key(&mut tag, "Air", Tag::Short(short_i16(air)));
    set_key(&mut tag, "PortalCooldown", Tag::Int(portal));
    set_key(
        &mut tag,
        "fall_distance",
        Tag::Double(fall_distance.to_bits()),
    );
    (tag, position, [yaw, pitch])
}
/// The `Entity.load` base fields of a projectile, written over the live one.
fn apply_projectile_base(
    p: &mut horizon_client::projectiles::Projectile,
    tag: &Tag,
    owner: Option<Who>,
    guest: Option<u32>,
) {
    let position = entity_nbt::position(tag).unwrap_or(Vec3::ZERO);
    p.position = position;
    p.previous = position;
    p.velocity = loaded_motion(tag);
    let [yaw, pitch] = entity_nbt::rotation(tag);
    p.yaw = yaw;
    p.pitch = pitch;
    p.previous_yaw = yaw;
    p.previous_pitch = pitch;
    p.left_owner = entity_nbt::flag(tag, "LeftOwner");
    p.has_been_shot = entity_nbt::flag(tag, "HasBeenShot");
    p.no_gravity = entity_nbt::flag(tag, "NoGravity");
    p.owner_uuid = entity_nbt::owner_uuid(tag);
    p.owner = owner;
    p.guest = guest;
    p.fire_ticks = save::number(tag.get("Fire")).unwrap_or(0) as i32;
}

impl Game<'_> {
    /// Resolve a loaded projectile's `Owner` UUID the way the load paths do
    /// (`persist::claim_owner`, `load_rocket`, `load_trident`): a connected
    /// guest, this game's player, else a loaded mob; an unresolved player
    /// keeps the parser's `Who::Player` from `player_uuid`.
    fn resolve_owner_pair(
        &self,
        owner: Option<Who>,
        owner_uuid: Option<[i32; 4]>,
    ) -> (Option<Who>, Option<u32>) {
        let Some(uuid) = owner_uuid else {
            return (None, None);
        };
        if let Some(conn) = self.guest_conn_by_uuid(uuid) {
            return (Some(Who::Player), Some(conn));
        }
        if self.is_local_player_uuid(uuid) {
            return (Some(Who::Player), None);
        }
        if let Some(mob) = self.mob_by_uuid(uuid) {
            return (Some(Who::Mob(mob)), None);
        }
        (owner, None)
    }
    // ---- entity data ---------------------------------------------------

    /// `NbtPredicate.getEntityTagToCompare`: the entity as saved. An entity
    /// in another level is read in the level that holds it.
    pub(in crate::game) fn entity_nbt(&mut self, t: Target) -> Option<Tag> {
        self.in_target_level(t, |g| g.entity_nbt_in_level(t))
            .flatten()
    }
    /// The acting player's own UUID: a guest's turn (the window's player on
    /// the server thread) keeps the world owner's in `level`.
    fn saved_player_uuid(&self) -> Option<[i32; 4]> {
        self.lan_acting_uuid
            .map(horizon_client::lan::playerdata::uuid_ints)
            .or(self.level.player_uuid)
    }
    /// [`Self::entity_nbt`] of the player whose turn it is.
    pub(in crate::game) fn player_nbt(&mut self) -> Option<Tag> {
        self.player.as_ref()?;
        self.sync_level();
        let mut tag = self.level.player_tag();
        if let Some(u) = self.saved_player_uuid() {
            set_key(&mut tag, "UUID", Tag::IntArray(u.to_vec()));
        }
        // NbtPredicate.getEntityTagToCompare: a player's held stack.
        let selected = self.level.selected_slot;
        let held = match tag.get("Inventory") {
            Some(Tag::List(items)) => items
                .iter()
                .find(|i| matches!(i.get("Slot"), Some(Tag::Byte(b)) if i32::from(*b) == selected))
                .cloned(),
            _ => None,
        };
        if let Some(mut stack) = held {
            if let Tag::Compound(c) = &mut stack {
                c.remove(&"Slot".into());
            }
            set_key(&mut tag, "SelectedItem", stack);
        }
        Some(tag)
    }
    fn entity_nbt_in_level(&mut self, t: Target) -> Option<Tag> {
        let player_uuid = self.saved_player_uuid();
        let mut tag = match t {
            Target::Guest(_) => {
                return self
                    .for_player(t, |g| g.entity_nbt(Target::Player))
                    .flatten();
            }
            Target::Player => return self.player_nbt(),
            Target::Mob(id) => {
                // `saveWithoutId` writes the entity as saved, riders under
                // `Passengers`: `/data get` reads the same tree persistence does (#1519).
                let i = self.mobs.iter().position(|m| m.id == id)?;
                self.mob_tree_nbt(i)
            }
            Target::Item(id) => {
                let uuid = self.uuid_for(id);
                let e = self.dropped.iter().find(|e| e.id == id)?;
                entity_nbt::item_entity_to_nbt(e, uuid, self.persist.raw.get(&id))
            }
            Target::Stand(id) => {
                let uuid = self.uuid_for(id);
                let a = self.armor_stands.iter().find(|a| a.id == id)?;
                entity_nbt::armor_stand_to_nbt(a, uuid, self.persist.raw.get(&id))
            }
            Target::Frame(id) => {
                let uuid = self.uuid_for(id);
                let f = self.item_frames.iter().find(|f| f.id == id)?;
                entity_nbt::item_frame_to_nbt(f, uuid, self.persist.raw.get(&id))
            }
            Target::Painting(id) => {
                let uuid = self.uuid_for(id);
                let p = self.paintings.iter().find(|p| p.id == id)?;
                entity_nbt::painting_to_nbt(p, uuid, self.persist.raw.get(&id))
            }
            Target::Boat(id) => {
                let i = self.boats.iter().position(|b| b.id == id)?;
                let uuid = self.uuid_for(id);
                let mut tag = {
                    let b = &self.boats[i];
                    self.boat_save_tag(b, uuid)
                };
                self.put_mob_passengers(&mut tag, id);
                self.write_boat_leash(&mut tag, i);
                tag
            }
            Target::Cart(id) => {
                let uuid = self.uuid_for(id);
                let mut tag = {
                    let c = self.carts.iter().find(|c| c.id == id)?;
                    let raw = self.persist.raw.get(&id);
                    let tag = c.to_nbt(uuid, raw);
                    let mut tag = crate::game::persist::with_raw(tag, raw);
                    crate::game::persist::stamp_no_gravity(&mut tag, c.no_gravity);
                    tag
                };
                self.put_mob_passengers(&mut tag, id);
                tag
            }
            Target::Fangs(id) => {
                let uuid = self.uuid_for(id);
                let f = self.fangs.list.iter().find(|f| f.id == id)?;
                self.fangs_to_nbt(f, uuid)
            }
            Target::Other(id) => {
                let uuid = self.uuid_for(id);
                let o = self.others.iter().find(|o| o.id == id)?.clone();
                self.other_to_nbt(&o, uuid)
            }
            Target::Orb(id) => {
                if !self.orbs.iter().any(|o| o.id == id) {
                    return None;
                }
                let uuid = self.uuid_for(id);
                let o = self.orbs.iter().find(|o| o.id == id)?;
                let raw = self
                    .persist_anon("minecraft:experience_orb", o.position)
                    .cloned()
                    .or_else(|| self.persist.raw.get(&id).cloned());
                let tag = entity_nbt::orb_to_nbt_loaded(o, uuid, raw.as_ref());
                crate::game::persist::with_raw(tag, self.persist.raw.get(&id))
            }
            Target::Projectile(id) => {
                let uuid = self.uuid_for(id);
                let bullet_target = match &self
                    .creatures
                    .projectiles
                    .iter()
                    .find(|p| p.id == id)?
                    .kind
                {
                    horizon_client::projectiles::ProjectileKind::ShulkerBullet { target, .. } => {
                        *target
                    }
                    _ => None,
                };
                let target_uuid = self.shulker_target_uuid(bullet_target, player_uuid);
                let p = self.creatures.projectiles.iter().find(|p| p.id == id)?;
                let owner = p.owner_uuid.or_else(|| {
                    (p.owner == Some(horizon_client::mobs::Who::Player))
                        .then_some(player_uuid)
                        .flatten()
                });
                let in_block = p
                    .arrow
                    .as_ref()
                    .and_then(|a| a.last_state)
                    .map(|s| self.state_to_nbt(s));
                let raw = self.persist.raw.get(&id);
                let tag = entity_nbt::arrow_to_nbt(p, uuid, owner, in_block, raw)
                    .or_else(|| entity_nbt::fireball_to_nbt(p, uuid, owner, raw))
                    .or_else(|| entity_nbt::throwable_to_nbt(p, uuid, owner, raw))
                    .or_else(|| {
                        entity_nbt::spit_or_bullet_to_nbt(
                            p,
                            uuid,
                            owner,
                            target_uuid,
                            raw,
                        )
                    })?;
                crate::game::persist::with_raw(tag, raw)
            }
            Target::Crystal(id) => {
                if !self.crystals.iter().any(|c| c.id == id) {
                    return None;
                }
                let uuid = self.uuid_for(id);
                let c = self.crystals.iter().find(|c| c.id == id)?;
                let raw = self.persist_anon("minecraft:end_crystal", c.position);
                let tag = c.to_nbt(uuid, raw);
                crate::game::persist::with_raw(tag, self.persist.raw.get(&id))
            }
            Target::Dragon(id) => {
                if !self.dragon.as_ref().is_some_and(|d| d.id == id) {
                    return None;
                }
                let uuid = self.uuid_for(id);
                let d = self.dragon.as_ref().filter(|d| d.id == id)?;
                let raw = self
                    .persist
                    .raw
                    .get(&id)
                    .or_else(|| self.persist_anon("minecraft:ender_dragon", d.position));
                d.to_nbt(uuid, raw)
            }
            Target::Tnt(id) => {
                let uuid = self.uuid_for(id);
                let mut tag = {
                    let t = self.tnts.iter().find(|t| t.id == id)?;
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
                tag
            }
            Target::Falling(id) => {
                let f = self.falling.iter().find(|f| f.id == id)?.clone();
                let (uuid, raw) = match &f.saved {
                    Some(saved) => (saved.0, Some(&saved.1)),
                    None => (self.uuid_for(id), None),
                };
                self.falling_to_nbt(&f, uuid, raw)
            }
            Target::Rocket(id) => {
                let uuid = self.uuid_for(id);
                let r = self.rockets.iter().find(|r| r.id == id)?;
                r.to_nbt(uuid, player_uuid, self.persist.raw.get(&id))
            }
            Target::Cloud(id) => {
                let c = self.breath_clouds.iter().find(|c| c.id == id)?.clone();
                let uuid = self.uuid_for(id);
                let raw = self.persist.raw.get(&id).cloned();
                let (owner_who, owner_guest) = c
                    .potion
                    .as_ref()
                    .map_or((None, None), |p| (p.owner, p.guest));
                let owner = self.cloud_owner_uuid(owner_who, owner_guest, c.owner_uuid);
                crate::game::dragon::cloud_to_nbt(&c, uuid, owner, raw.as_ref())
            }
            Target::Trident(id) => {
                let uuid = self.uuid_for(id);
                let t = self.tridents.iter().find(|t| t.id == id)?;
                t.to_nbt(uuid, self.persist.raw.get(&id))
            }
            Target::Spawner(id) => {
                let s = self.ominous_spawners.iter().find(|s| s.id == id)?;
                let [x, y, z] = s.position;
                entity_nbt::ominous_item_spawner_to_nbt(
                    &s.item,
                    horizon_core::geometry::Vec3::new(x, y, z),
                    s.spawn_item_after,
                    s.uuid,
                    s.raw.as_deref(),
                )
            }
        };
        if let Some(id) = target_entity_id(t) {
            self.stamp_portal_cooldown(&mut tag, id);
        }
        Some(tag)
    }
    /// `Entity.load` of new data (`EntityDataAccessor.setData`): the entity is
    /// rebuilt from its compound, keeping its id and UUID. Also what
    /// `TypedEntityData.loadInto` is: a spawn egg's data on the mob it spawned.
    pub(in crate::game) fn apply_entity_nbt(&mut self, t: Target, mut tag: Tag) -> R<()> {
        let stale = || err("commands.data.merge.failed", &[]);
        match t {
            // EntityDataAccessor.setData: players can't be modified, guests neither.
            Target::Player | Target::Guest(_) => {
                return Err(err("commands.data.entity.invalid", &[]));
            }
            Target::Mob(id) => {
                let uuid = self.uuid_for(id);
                let kind = self
                    .mobs
                    .iter()
                    .find(|m| m.id == id)
                    .map(|m| m.kind.id.clone());
                set_key(&mut tag, "UUID", Tag::IntArray(uuid.to_vec()));
                if let Some(k) = kind {
                    set_key(&mut tag, "id", Tag::String(k.as_str().into()));
                }
                let mut new = entity_nbt::mob_from_nbt(
                    &tag,
                    self.res.mob_types(),
                    id,
                    Some(self.pack.assets.registry),
                )
                .ok_or_else(stale)?;
                // LivingEntity.setHealth clamps to the loaded max health (the
                // max_health attribute, at least 1); absorption is unclamped.
                let max_health =
                    horizon_client::mobs::finalize::max_health(&new).max(1.0);
                new.health = if new.health.is_finite() {
                    new.health.clamp(0.0, max_health)
                } else if new.health > 0.0 {
                    max_health
                } else {
                    0.0
                };
                // `NeutralMob.readPersistentAngerSaveData` after `Entity.load`:
                // the loaded anger runs until its end time and names a guest
                // or a loaded mob again, as `load_mob` does.
                new.extra.anger =
                    horizon_client::mobs::anger_left(new.extra.anger_end, self.world.game_time);
                self.resolve_mob_anger_after_load(&mut new);
                if let Some(slot) = self.mobs.iter_mut().find(|m| m.id == id) {
                    // LivingEntity.readAdditionalSaveData only replaces a decoded
                    // Brain. Keep the Allay's modeled LIKED_PLAYER when the
                    // Brain does not decode as a compound; a decoded Brain, even
                    // without a valid memories map, replaces it.
                    let keep_liked_player = slot.species() == horizon_client::mobs::Species::Allay
                        && !matches!(tag.get("Brain"), Some(Tag::Compound(_)));
                    // Runtime-only state (AI, animation) carries over.
                    let old = std::mem::replace(slot, new);
                    if keep_liked_player {
                        slot.extra.tame = old.extra.tame;
                        slot.extra.owner = old.extra.owner;
                    }
                    // Entity.load mutates the existing living entity; its damage
                    // cooldown and previous-hit amount are not read from saved NBT.
                    slot.invulnerable = old.invulnerable;
                    slot.last_hurt = old.last_hurt;
                    // `LivingEntity.readAdditionalSaveData` / `PersistentAnger`:
                    // what the compound decoded for last-hurt and anger replaces
                    // the live values; the rest of the AI/runtime state stays.
                    let mut ai = old.ai;
                    ai.last_hurt_by = slot.ai.last_hurt_by;
                    ai.last_hurt_by_time = slot.ai.last_hurt_by_time;
                    ai.last_hurt_by_player = slot.ai.last_hurt_by_player;
                    ai.angry_at_ref = slot.ai.angry_at_ref;
                    slot.ai = ai;
                    // Mob.readAdditionalSaveData updates persistent home fields,
                    // while retaining the rest of the live AI/runtime state.
                    entity_nbt::read_mob_home(slot, &tag);
                    slot.extra.armor_attributes = old.extra.armor_attributes;
                    slot.age = old.age;
                    slot.previous = slot.position;
                }
            }
            Target::Item(id) => {
                if !self.dropped.iter().any(|e| e.id == id) {
                    return Err(stale());
                }
                if non_empty_item_stack(&tag).is_none() {
                    // ItemEntity.readAdditionalSaveData: a missing, air or
                    // invalid stack (or a count outside 1..=99) is EMPTY and
                    // discards the entity; the command itself succeeds.
                    self.forget_entity(id);
                    self.dropped.retain(|e| e.id != id);
                    return Ok(());
                }
                set_key(&mut tag, "id", Tag::String("minecraft:item".into()));
                // Entity.load defaults an absent Pos to Vec3.ZERO.
                with_default_pos(&mut tag);
                let new = entity_nbt::item_entity_from_nbt(&tag, id, 0.0).ok_or_else(stale)?;
                if let Some(slot) = self.dropped.iter_mut().find(|e| e.id == id) {
                    let bob = slot.bob_offset;
                    *slot = new;
                    slot.bob_offset = bob;
                }
            }
            Target::Fangs(id) => {
                let owner = self.loaded_fangs_owner(&tag);
                let at = entity_nbt::position(&tag).ok_or_else(stale)?;
                if let Some(f) = self.fangs.list.iter_mut().find(|f| f.id == id) {
                    f.pos = [at.x, at.y, at.z];
                    f.yaw = entity_nbt::rotation(&tag)[0];
                    f.warmup = horizon_client::save::number(tag.get("Warmup")).unwrap_or(0) as i32;
                    f.owner = owner;
                }
            }
            Target::Stand(id) => {
                let new = entity_nbt::armor_stand_from_nbt(&tag, id).ok_or_else(stale)?;
                if let Some(slot) = self.armor_stands.iter_mut().find(|a| a.id == id) {
                    *slot = new;
                }
            }
            Target::Frame(id) => {
                let kind = self
                    .item_frames
                    .iter()
                    .find(|f| f.id == id)
                    .map(|f| f.kind())
                    .ok_or_else(stale)?;
                // The frame's entity type (frame or glow frame) never changes.
                set_key(&mut tag, "id", Tag::String(kind.into()));
                let new = entity_nbt::item_frame_from_nbt(&tag, id).ok_or_else(stale)?;
                if let Some(slot) = self.item_frames.iter_mut().find(|f| f.id == id) {
                    // checkInterval is runtime-only: Entity.load does not reset it.
                    let interval = slot.check_interval;
                    *slot = new;
                    slot.check_interval = interval;
                }
            }
            Target::Boat(id) => {
                // AbstractBoat.readAdditionalSaveData over Entity.load: the
                // position, rotation, motion, NoGravity and a chest boat's items.
                let (position, velocity, yaw) =
                    entity_nbt::boat_from_nbt(&tag).ok_or_else(stale)?;
                let uuid = self.uuid_for(id);
                let i = self
                    .boats
                    .iter()
                    .position(|b| b.id == id)
                    .ok_or_else(stale)?;
                let mut b = self.boats[i].clone();
                b.position = position;
                b.previous = position;
                b.velocity = velocity;
                b.yaw = yaw;
                b.previous_yaw = yaw;
                b.pitch = entity_nbt::rotation(&tag)[1];
                b.no_gravity = entity_nbt::flag(&tag, "NoGravity");
                if b.chest {
                    b.items =
                        save::decode_items(tag.get("Items"), crate::game::boats::CHEST_SLOTS);
                }
                b.loot = None;
                self.roll_boat_loot(&mut b, &tag);
                // AbstractBoat.readAdditionalSaveData: the lead's holder; an
                // absent leash clears any lead the boat had.
                b.leash = None;
                b.leash_player = None;
                b.leash_pending =
                    horizon_client::mobs::leash::pending_from_nbt(tag.get("leash"));
                self.boats[i] = b;
                set_key(&mut tag, "UUID", Tag::IntArray(uuid.to_vec()));
            }
            Target::Cart(id) => {
                let uuid = self.uuid_for(id);
                let i = self
                    .carts
                    .iter()
                    .position(|c| c.id == id)
                    .ok_or_else(stale)?;
                let mut cart = self.carts[i].clone();
                cart.loot = None;
                cart.load(&tag).ok_or_else(stale)?;
                crate::game::minecarts::forget_unreadable_display(&mut cart, |t| {
                    self.state_from_nbt(t).is_some()
                });
                self.roll_cart_loot(&mut cart, &tag);
                self.carts[i] = cart;
                set_key(&mut tag, "UUID", Tag::IntArray(uuid.to_vec()));
            }
            Target::Other(id) => {
                // Entity.load for any unsimulated entity: marker, display,
                // interaction or otherwise; the kind never changes.
                let uuid = self.uuid_for(id);
                let index = self
                    .others
                    .iter()
                    .position(|o| o.id == id)
                    .ok_or_else(stale)?;
                let kind = self.others[index].kind.clone();
                let prior = self.persist.raw.get(&id).cloned();
                let (loaded, position, [yaw, pitch]) =
                    load_other_entity(&kind, tag, prior.as_ref(), uuid);
                tag = loaded;
                let o = &mut self.others[index];
                o.position = position;
                o.yaw = yaw;
                o.pitch = pitch;
            }
            Target::Orb(id) => {
                let index = self
                    .orbs
                    .iter()
                    .position(|o| o.id == id)
                    .ok_or_else(stale)?;
                let position = entity_nbt::position(&tag).unwrap_or(Vec3::ZERO);
                let velocity = loaded_motion(&tag);
                let rotation = entity_nbt::rotation(&tag);
                let on_ground = entity_nbt::flag(&tag, "OnGround");
                let no_gravity = entity_nbt::flag(&tag, "NoGravity");
                // ExperienceOrb.readAdditionalSaveData: Health 5, Age 0,
                // Value 0 and Count 1; negative ages/values clamp to 0 and a
                // non-positive Count becomes one.
                let health = save::number(tag.get("Health")).unwrap_or(5) as i32;
                let age = save::number(tag.get("Age")).unwrap_or(0).max(0) as u32;
                let value = save::number(tag.get("Value")).unwrap_or(0).max(0) as u32;
                let count = save::number(tag.get("Count")).unwrap_or(1).max(1) as u32;
                set_key(
                    &mut tag,
                    "id",
                    Tag::String("minecraft:experience_orb".into()),
                );
                let o = &mut self.orbs[index];
                o.position = position;
                o.previous = position;
                o.velocity = velocity;
                o.rotation = rotation;
                o.on_ground = on_ground;
                o.no_gravity = no_gravity;
                o.health = health;
                o.age = age;
                o.value = value;
                o.count = count;
            }
            Target::Painting(id) => {
                let index = self
                    .paintings
                    .iter()
                    .position(|p| p.id == id)
                    .ok_or_else(stale)?;
                let Some((pos, facing, _)) = entity_nbt::painting_from_nbt(&tag) else {
                    return Err(stale());
                };
                // Painting.readAdditionalSaveData: an absent or unknown variant
                // leaves the current variant (and its dimensions) in place.
                let resolved = save::text(tag.get("variant"))
                    .and_then(|name| self.painting_variants.get(&name).cloned());
                let p = &mut self.paintings[index];
                p.pos = pos;
                p.facing = facing;
                if let Some(v) = resolved {
                    p.variant = v.id;
                    p.width = v.width;
                    p.height = v.height;
                }
            }
            Target::Projectile(id) => {
                let index = self
                    .creatures
                    .projectiles
                    .iter()
                    .position(|p| p.id == id)
                    .ok_or_else(stale)?;
                let existing_kind = self.creatures.projectiles[index].kind.clone();
                // Entity.load ignores a changed id: parse as the live kind.
                let projectile_id: &'static str = match &existing_kind {
                    ProjectileKind::Arrow { .. } => {
                        if self.creatures.projectiles[index]
                            .arrow
                            .as_ref()
                            .is_some_and(|a| a.spectral)
                        {
                            "minecraft:spectral_arrow"
                        } else {
                            "minecraft:arrow"
                        }
                    }
                    other => other.id(),
                };
                set_key(&mut tag, "id", Tag::String(projectile_id.into()));
                with_default_pos(&mut tag);
                let player_uuid = self.saved_player_uuid();
                if matches!(
                    &existing_kind,
                    ProjectileKind::Arrow { .. } | ProjectileKind::Trident
                ) {
                    let Some((parsed, in_block)) = entity_nbt::arrow_from_nbt(
                        &tag,
                        player_uuid,
                        crate::game::dispenser::tipped_effect,
                    ) else {
                        return Err(stale());
                    };
                    let (owner, guest) = self.resolve_owner_pair(parsed.owner, parsed.owner_uuid);
                    let in_block_state = in_block.as_ref().and_then(|t| self.state_from_nbt(t));
                    let keep_trident = matches!(&existing_kind, ProjectileKind::Trident);
                    let loaded_kind = if keep_trident {
                        None
                    } else {
                        Some(parsed.kind.clone())
                    };
                    let loaded_arrow = parsed.arrow;
                    let p = &mut self.creatures.projectiles[index];
                    apply_projectile_base(p, &tag, owner, guest);
                    if let Some(kind) = loaded_kind {
                        p.kind = kind;
                    }
                    if let Some(src) = loaded_arrow {
                        match p.arrow.as_deref_mut() {
                            Some(a) => {
                                a.life = src.life;
                                a.shake = src.shake;
                                a.in_ground = src.in_ground;
                                a.pickup = src.pickup;
                                a.pierce = src.pierce;
                                a.duration = src.duration;
                                a.spectral = src.spectral;
                                a.pickup_item = src.pickup_item;
                                a.fired_from_weapon = src.fired_from_weapon;
                                a.dealt_damage = src.dealt_damage;
                                a.fall_distance = src.fall_distance;
                                a.fire_ticks = src.fire_ticks;
                                a.has_been_shot = src.has_been_shot;
                                a.last_state = in_block_state;
                            }
                            None => {
                                let mut src = src;
                                src.last_state = in_block_state;
                                p.arrow = Some(src);
                            }
                        }
                    }
                    p.stuck = p.arrow.as_ref().is_some_and(|a| a.in_ground);
                } else if matches!(
                    &existing_kind,
                    ProjectileKind::LargeFireball { .. }
                        | ProjectileKind::SmallFireball
                        | ProjectileKind::WindCharge
                        | ProjectileKind::BreezeWindCharge
                        | ProjectileKind::WitherSkull { .. }
                ) {
                    let Some(parsed) = entity_nbt::fireball_from_nbt(&tag, player_uuid) else {
                        return Err(stale());
                    };
                    let (owner, guest) = self.resolve_owner_pair(parsed.owner, parsed.owner_uuid);
                    let p = &mut self.creatures.projectiles[index];
                    apply_projectile_base(p, &tag, owner, guest);
                    // The live kind stays; its saved variant fields update.
                    match (&mut p.kind, &parsed.kind) {
                        (
                            ProjectileKind::LargeFireball { power },
                            ProjectileKind::LargeFireball { power: loaded },
                        ) => *power = *loaded,
                        (
                            ProjectileKind::WitherSkull { dangerous },
                            ProjectileKind::WitherSkull { dangerous: loaded },
                        ) => *dangerous = *loaded,
                        _ => {}
                    }
                    p.acceleration = parsed.acceleration;
                    p.item = parsed.item;
                } else if matches!(
                    &existing_kind,
                    ProjectileKind::Snowball
                        | ProjectileKind::Egg
                        | ProjectileKind::EnderPearl
                        | ProjectileKind::Potion(..)
                        | ProjectileKind::ExperienceBottle
                        | ProjectileKind::Thrown(_)
                ) {
                    let Some(parsed) = entity_nbt::throwable_from_nbt(&tag, player_uuid) else {
                        return Err(stale());
                    };
                    let (owner, guest) = self.resolve_owner_pair(parsed.owner, parsed.owner_uuid);
                    let loaded_potion = match parsed.kind {
                        ProjectileKind::Potion(stack, _) => Some(stack),
                        _ => None,
                    };
                    let p = &mut self.creatures.projectiles[index];
                    apply_projectile_base(p, &tag, owner, guest);
                    // A potion keeps its entity type's bool and takes the
                    // loaded item stack; other kinds keep their kind (the raw
                    // compound keeps any Item their save reads).
                    if let ProjectileKind::Potion(stack, _) = &mut p.kind
                        && let Some(loaded) = loaded_potion
                    {
                        **stack = *loaded;
                    }
                } else if matches!(
                    &existing_kind,
                    ProjectileKind::LlamaSpit | ProjectileKind::ShulkerBullet { .. }
                ) {
                    let parsed = {
                        let ints = horizon_client::lan::playerdata::uuid_ints;
                        let lan = self.lan.as_ref();
                        entity_nbt::spit_or_bullet_from_nbt_with(
                            &tag,
                            player_uuid,
                            |uuid| {
                                let guest = lan.and_then(|host| {
                                    host.hub
                                        .guests
                                        .iter()
                                        .find(|g| ints(g.uuid) == uuid)
                                        .map(|g| g.entity_id as u32)
                                });
                                guest.or_else(|| self.mob_by_uuid(uuid))
                            },
                        )
                    };
                    let Some(parsed) = parsed else {
                        return Err(stale());
                    };
                    let (owner, guest) = self.resolve_owner_pair(parsed.owner, parsed.owner_uuid);
                    let p = &mut self.creatures.projectiles[index];
                    apply_projectile_base(p, &tag, owner, guest);
                    if let (
                        ProjectileKind::ShulkerBullet {
                            target,
                            dir,
                            steps,
                            delta,
                            ..
                        },
                        ProjectileKind::ShulkerBullet {
                            target: loaded_target,
                            dir: loaded_dir,
                            steps: loaded_steps,
                            delta: loaded_delta,
                            ..
                        },
                    ) = (&mut p.kind, &parsed.kind)
                    {
                        // Keep the live bullet's seed; the other saved fields load.
                        *target = *loaded_target;
                        *dir = *loaded_dir;
                        *steps = *loaded_steps;
                        *delta = *loaded_delta;
                    }
                } else {
                    // Any other projectile kind: the base Entity/Projectile
                    // fields load and the kind stays.
                    let owner_uuid = entity_nbt::owner_uuid(&tag);
                    let (owner, guest) = self.resolve_owner_pair(None, owner_uuid);
                    let p = &mut self.creatures.projectiles[index];
                    apply_projectile_base(p, &tag, owner, guest);
                }
            }
            Target::Crystal(id) => {
                let index = self
                    .crystals
                    .iter()
                    .position(|c| c.id == id)
                    .ok_or_else(stale)?;
                let position = entity_nbt::position(&tag).unwrap_or(Vec3::ZERO);
                // EndCrystal.readAdditionalSaveData: ShowBottom absent is true.
                let show_bottom = save::number(tag.get("ShowBottom")).map_or(true, |v| v != 0);
                let beam = match tag.get("beam_target") {
                    Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
                    _ => None,
                };
                let invulnerable = entity_nbt::flag(&tag, "Invulnerable");
                let c = &mut self.crystals[index];
                c.position = position;
                c.show_bottom = show_bottom;
                c.beam = beam;
                c.invulnerable = invulnerable;
            }
            Target::Dragon(id) => {
                if !self.dragon.as_ref().is_some_and(|d| d.id == id) {
                    return Err(stale());
                }
                set_key(&mut tag, "id", Tag::String("minecraft:ender_dragon".into()));
                if let Some(d) = self.dragon.as_mut() {
                    d.apply_nbt(&tag);
                }
            }
            Target::Tnt(id) => {
                let index = self
                    .tnts
                    .iter()
                    .position(|t| t.id == id)
                    .ok_or_else(stale)?;
                let position = entity_nbt::position(&tag).unwrap_or(Vec3::ZERO);
                let rotation = entity_nbt::rotation(&tag);
                let velocity = loaded_motion(&tag);
                // PrimedTnt.readAdditionalSaveData: the fuse codec accepts any
                // numeric tag and defaults to 80.
                let fuse = save::number(tag.get("fuse")).unwrap_or(80) as i32;
                let on_ground = entity_nbt::flag(&tag, "OnGround");
                let no_gravity = entity_nbt::flag(&tag, "NoGravity");
                let power = entity_nbt::tnt_power(&tag);
                let block_state = tag.get("block_state").and_then(|v| {
                    entity_nbt::state_from_nbt(self.pack.assets.registry, v)
                });
                set_key(&mut tag, "id", Tag::String("minecraft:tnt".into()));
                let tn = &mut self.tnts[index];
                tn.rotation = rotation;
                tn.position = position;
                tn.previous = position;
                tn.velocity = velocity;
                tn.fuse = fuse;
                tn.on_ground = on_ground;
                tn.no_gravity = no_gravity;
                tn.power = power;
                tn.block_state = block_state;
                // owner, guest and used_portal are runtime-only: They stay.
            }
            Target::Falling(id) => {
                let index = self
                    .falling
                    .iter()
                    .position(|f| f.id == id)
                    .ok_or_else(stale)?;
                let uuid = self.uuid_for(id);
                set_key(
                    &mut tag,
                    "id",
                    Tag::String("minecraft:falling_block".into()),
                );
                set_key(&mut tag, "UUID", Tag::IntArray(uuid.to_vec()));
                with_default_pos(&mut tag);
                let Some(nbt) = entity_nbt::falling_block_from_nbt_full(&tag) else {
                    return Err(stale());
                };
                // FallingBlockEntity.readAdditionalSaveData: a missing or
                // unknown BlockState falls back to sand.
                let state = self
                    .state_from_nbt(&nbt.state)
                    .or_else(|| self.pack.assets.registry.default_state("minecraft:sand"))
                    .ok_or_else(stale)?;
                let anvil = self.res.facts().get(state).name.ends_with("anvil");
                let damage = horizon_client::falling_block::Damage::from_nbt(&tag, anvil);
                let velocity = loaded_motion(&tag);
                let portal_cooldown = save::number(tag.get("PortalCooldown")).unwrap_or(0) as i32;
                let f = &mut self.falling[index];
                f.state = state;
                f.position = nbt.position;
                f.previous = nbt.position;
                f.velocity = velocity;
                f.rotation = nbt.rotation;
                f.age = nbt.time;
                f.no_gravity = nbt.no_gravity;
                f.on_ground = nbt.on_ground;
                f.drop_item = nbt.drop_item;
                f.fall_distance = nbt.fall_distance;
                f.damage = damage;
                f.tile_entity_data = nbt.tile_entity_data;
                f.portal.cooldown = portal_cooldown;
                // The stored compound lives in `saved` (not persist.raw), and
                // runtime stuck/start_pos/join/id stay.
                f.saved = Some(Box::new((uuid, tag.clone())));
            }
            Target::Rocket(id) => {
                let index = self
                    .rockets
                    .iter()
                    .position(|r| r.id == id)
                    .ok_or_else(stale)?;
                set_key(
                    &mut tag,
                    "id",
                    Tag::String("minecraft:firework_rocket".into()),
                );
                with_default_pos(&mut tag);
                let player_uuid = self.saved_player_uuid();
                let Some(loaded) = entity_nbt::firework_rocket_from_nbt(&tag, player_uuid)
                else {
                    return Err(stale());
                };
                let (owner, guest) = self.resolve_owner_pair(loaded.owner, loaded.owner_uuid);
                let r = &mut self.rockets[index];
                r.apply_nbt(loaded);
                // Recompute owner/guest from owner_uuid as load_rocket does.
                r.owner = owner;
                r.guest = guest;
            }
            Target::Trident(id) => {
                let index = self
                    .tridents
                    .iter()
                    .position(|t| t.id == id)
                    .ok_or_else(stale)?;
                set_key(&mut tag, "id", Tag::String("minecraft:trident".into()));
                with_default_pos(&mut tag);
                let Some(loaded) = entity_nbt::trident_from_nbt(&tag) else {
                    return Err(stale());
                };
                // Resolve owner/guest as persist::load_trident does: a guest's
                // throw is theirs, this player's is host-owned, a mob's is that
                // mob; none keeps owner 0 and no guest.
                let mut owner_id = 0;
                let mut guest = None;
                if let Some(uuid) = loaded.owner {
                    if let Some(conn) = self.guest_conn_by_uuid(uuid) {
                        guest = Some(conn);
                    } else if self.is_local_player_uuid(uuid) {
                        guest = None;
                    } else if let Some(mob) = self.mob_by_uuid(uuid) {
                        owner_id = mob;
                        guest = None;
                    }
                }
                let t = &mut self.tridents[index];
                t.apply_nbt(loaded);
                t.owner = owner_id;
                t.guest = guest;
            }
            Target::Spawner(id) => {
                let index = self
                    .ominous_spawners
                    .iter()
                    .position(|s| s.id == id)
                    .ok_or_else(stale)?;
                let uuid = self.ominous_spawners[index].uuid;
                set_key(
                    &mut tag,
                    "id",
                    Tag::String("minecraft:ominous_item_spawner".into()),
                );
                set_key(&mut tag, "UUID", Tag::IntArray(uuid.to_vec()));
                with_default_pos(&mut tag);
                let Some((item, pos, after)) =
                    entity_nbt::ominous_item_spawner_from_nbt(&tag)
                else {
                    return Err(stale());
                };
                let s = &mut self.ominous_spawners[index];
                s.item = item;
                s.position = [pos.x, pos.y, pos.z];
                s.spawn_item_after = after;
                // Its raw compound lives in `s.raw`; id, uuid and tick_count
                // stay runtime values.
                s.raw = Some(Box::new(tag.clone()));
            }
            Target::Cloud(id) => {
                if !self.breath_clouds.iter().any(|c| c.id == id) {
                    return Err(stale());
                }
                set_key(
                    &mut tag,
                    "id",
                    Tag::String("minecraft:area_effect_cloud".into()),
                );
                if !self.apply_potion_cloud(id, &tag) {
                    return Err(stale());
                }
            }
        }
        if let Target::Mob(id)
        | Target::Item(id)
        | Target::Stand(id)
        | Target::Frame(id)
        | Target::Boat(id)
        | Target::Cart(id)
        | Target::Other(id)
        | Target::Fangs(id)
        | Target::Orb(id)
        | Target::Painting(id)
        | Target::Projectile(id)
        | Target::Crystal(id)
        | Target::Dragon(id)
        | Target::Tnt(id)
        | Target::Rocket(id)
        | Target::Trident(id)
        | Target::Cloud(id) = t
        {
            // EntityDataAccessor.setData restores the entity's old UUID.
            let uuid = self.uuid_for(id);
            set_key(&mut tag, "UUID", Tag::IntArray(uuid.to_vec()));
            self.persist.raw.insert(id, tag);
        }
        Ok(())
    }
    pub(in crate::game) fn data_block_name(&self, p: [i32; 3]) -> String {
        let state = self.world.block(p[0], p[1], p[2]);
        self.pack
            .assets
            .registry
            .state(state)
            .map_or_else(|| "minecraft:air".into(), |s| s.name.to_string())
    }
    fn raw_mut(&mut self, t: Target) -> Option<&mut Tag> {
        match t {
            Target::Player => Some(self.level.player_extra.get_or_insert_with(empty)),
            Target::Guest(conn) => self
                .lan
                .as_mut()?
                .hub
                .guests
                .iter_mut()
                .find(|g| g.conn == conn)
                .map(|g| g.saved.get_or_insert_with(empty)),
            Target::Mob(id)
            | Target::Item(id)
            | Target::Stand(id)
            | Target::Frame(id)
            | Target::Painting(id)
            | Target::Boat(id)
            | Target::Cart(id)
            // `tags_of` reads a primed TNT's compound; without this arm
            // `/tag` wrote nothing and still reported success.
            | Target::Tnt(id)
            | Target::Orb(id)
            | Target::Projectile(id)
            | Target::Crystal(id)
            | Target::Dragon(id)
            | Target::Other(id)
            | Target::Fangs(id)
            | Target::Cloud(id) => Some(self.persist.raw.entry(id).or_insert_with(empty)),
            // `tags_of` reads these two from the same map and a falling
            // block from its saved compound; without these arms `/tag`
            // wrote nothing and still reported success.
            Target::Rocket(id) | Target::Trident(id) => {
                Some(self.persist.raw.entry(id).or_insert_with(empty))
            }
            Target::Spawner(id) => {
                let s = self.ominous_spawners.iter_mut().find(|s| s.id == id)?;
                if s.raw.is_none() {
                    s.raw = Some(Box::new(empty()));
                }
                s.raw.as_deref_mut()
            }
            Target::Falling(id) => {
                let uuid = self.uuid_for(id);
                let f = self.falling.iter_mut().find(|f| f.id == id)?;
                Some(&mut f.saved.get_or_insert_with(|| Box::new((uuid, empty()))).1)
            }
        }
    }
    /// Writes `t`'s `Tags`; false when its kind keeps no saved compound to
    /// write them to.
    pub(in crate::game) fn set_entity_tags(&mut self, t: Target, tags: &[String]) -> bool {
        let Some(raw) = self.raw_mut(t) else {
            return false;
        };
        let list = tags
            .iter()
            .map(|s| Tag::String(s.as_str().into()))
            .collect();
        set_key(raw, "Tags", Tag::List(list));
        true
    }

    /// `ComparatorBlockEntity.saveAdditional`: expose the circuit's live output,
    /// rather than keeping a second copy in the ordinary block entity map.
    fn comparator_data(&self, p: [i32; 3]) -> Option<Tag> {
        if self.data_block_name(p) != "minecraft:comparator" {
            return None;
        }
        let pos = horizon_core::position::BlockPos::new(p[0], p[1], p[2]);
        let output = self
            .block_ticks
            .comparator_outputs
            .get(&pos)
            .copied()
            .unwrap_or(0);
        Some(Tag::compound([
            ("id", Tag::String("minecraft:comparator".into())),
            ("x", Tag::Int(p[0])),
            ("y", Tag::Int(p[1])),
            ("z", Tag::Int(p[2])),
            ("OutputSignal", Tag::Int(output)),
        ]))
    }

    // ---- accessors -----------------------------------------------------

    /// The `role`th provider of the command (`entity`, `block` or `storage`).
    pub(in crate::game) fn data_ref(&mut self, ctx: &Context, role: usize) -> R<DataRef> {
        let prefix = if role == 0 { "target" } else { "source" };
        self.data_ref_named(ctx, role, prefix)
    }
    /// `BedBlockEntity`: 1.21.5 keeps one per bed half, saving only its type and position.
    fn bed_data(&self, p: [i32; 3]) -> Option<Tag> {
        if !self.data_block_name(p).ends_with("_bed") {
            return None;
        }
        Some(Tag::compound([
            ("id", Tag::String("minecraft:bed".into())),
            ("x", Tag::Int(p[0])),
            ("y", Tag::Int(p[1])),
            ("z", Tag::Int(p[2])),
        ]))
    }
    /// `PistonMovingBlockEntity.saveAdditional`, with full command metadata.
    fn moving_piston_data(&self, p: [i32; 3]) -> Option<Tag> {
        let pos = horizon_core::position::BlockPos::new(p[0], p[1], p[2]);
        let (_, piston) = self
            .block_ticks
            .moving_pistons
            .iter()
            .find(|(at, _)| *at == pos)?;
        let tag = self.moving_piston_to_nbt(pos, piston);
        // The component map is not saved when empty (1.21.5).
        Some(tag)
    }
    pub(in crate::game) fn data_ref_named(
        &mut self,
        ctx: &Context,
        role: usize,
        prefix: &str,
    ) -> R<DataRef> {
        let kind = ctx
            .literals
            .iter()
            .filter(|l| matches!(l.as_str(), "entity" | "block" | "storage"))
            .nth(role)
            .cloned()
            .unwrap_or_default();
        match kind.as_str() {
            "entity" => {
                let Some(Arg::Entity(sel)) = ctx.get(prefix).cloned() else {
                    return Err(err("argument.entity.notfound.entity", &[]));
                };
                let found = self.select(&sel);
                found
                    .first()
                    .map(|t| DataRef::Entity(*t))
                    .ok_or_else(|| err("argument.entity.notfound.entity", &[]))
            }
            "block" => {
                let p = self.block_pos_arg(ctx, &format!("{prefix}Pos"))?;
                if !self.world.block_entities.contains_key(&(p[0], p[1], p[2]))
                    && self.comparator_data(p).is_none()
                    && self.pot_data(p).is_none()
                    && self.bed_data(p).is_none()
                    && self.moving_piston_data(p).is_none()
                {
                    return Err(err("commands.data.block.invalid", &[]));
                }
                Ok(DataRef::Block(p))
            }
            _ => match ctx.get(prefix) {
                Some(Arg::Resource(id)) => Ok(DataRef::Storage(id.clone())),
                _ => Err(err("command.failed", &[])),
            },
        }
    }
    pub(in crate::game) fn data_of(&mut self, r: &DataRef) -> R<Tag> {
        match r {
            // EntityDataAccessor.getData: Entity.saveWithoutId.
            DataRef::Entity(t) => {
                let mut tag = self
                    .entity_nbt(*t)
                    .ok_or_else(|| err("argument.entity.notfound.entity", &[]))?;
                if let Tag::Compound(c) = &mut tag {
                    c.remove(&"id".into());
                }
                Ok(tag)
            }
            DataRef::Block(p) => self
                .block_entity_nbt(*p)
                .ok_or_else(|| err("commands.data.block.invalid", &[])),
            DataRef::Storage(id) => Ok(self.score.storage.get(id)),
        }
    }
    /// `BlockEntity.saveWithFullMetadata` of the block entity at `p`: no
    /// chunk-only keepPacked, and the lock and custom name the model does
    /// not hold. `None` where there is no block entity.
    pub(in crate::game) fn block_entity_nbt(&self, p: [i32; 3]) -> Option<Tag> {
        // A live moving piston is the level's block entity there (#9617).
        if let Some(tag) = self.moving_piston_data(p) {
            return Some(tag);
        }
        if let Some(tag) = self
            .comparator_data(p)
            .or_else(|| self.pot_data(p))
            .or_else(|| self.bed_data(p))
        {
            return Some(tag);
        }
        let key = (p[0], p[1], p[2]);
        let name = self.data_block_name(p);
        let e = self.world.block_entities.get(&key)?;
        let mut tag = save::block_entity_data(key, e, &name, self.world.block_lock(key));
        if name == "minecraft:hopper" {
            set_key(
                &mut tag,
                "TransferCooldown",
                Tag::Int(self.hopper_cooldown(key)),
            );
        }
        if let (Some(custom), Tag::Compound(map)) = (self.world.block_names.get(&key), &mut tag) {
            map.entry("CustomName".into())
                .or_insert_with(|| Tag::String(custom.as_str().into()));
        }
        self.restore_loot_table(key, &mut tag);
        Some(tag)
    }
    pub(in crate::game) fn set_data_of(&mut self, r: &DataRef, tag: Tag) -> R<()> {
        match r {
            DataRef::Entity(t) => self.apply_entity_nbt(*t, tag),
            DataRef::Block(p) => {
                // This view is read-only: never decode a live piston into a
                // second, detached entry in world.block_entities.
                if self.moving_piston_data(*p).is_some() {
                    return Err(err("commands.data.block.invalid", &[]));
                }
                if self.set_pot_data(*p, &tag).is_some() {
                    return Ok(());
                }
                // BedBlockEntity.loadAdditional reads nothing.
                if self.bed_data(*p).is_some() {
                    return Ok(());
                }
                let key = (p[0], p[1], p[2]);
                if let Some(mut input) = self.comparator_data(*p) {
                    // ComparatorBlockEntity.loadAdditional reads getIntOr(0).
                    // Reuse the existing codec, with the block's own metadata.
                    if let Some(value) = tag.get("OutputSignal") {
                        set_key(&mut input, "OutputSignal", value.clone());
                    } else if let Tag::Compound(map) = &mut input {
                        map.remove(&"OutputSignal".into());
                    }
                    let normalized = horizon_client::block_entity_nbt::canonical(&input)
                        .ok_or_else(|| err("commands.data.block.invalid", &[]))?;
                    if let Some(Tag::Int(output)) = normalized.get("OutputSignal") {
                        self.block_ticks.comparator_outputs.insert(
                            horizon_core::position::BlockPos::new(p[0], p[1], p[2]),
                            *output,
                        );
                    }
                    self.mark_block_entity_updated(key);
                    return Ok(());
                }
                if let Some((_, mut new)) = self.decode_block_entity_at(*p, &tag) {
                    let hopper = self.data_block_name(*p) == "minecraft:hopper";
                    let hopper_cooldown =
                        horizon_client::block_entity_nbt::int_or(&tag, "TransferCooldown", 0);
                    self.take_loot_table(key, &tag, &mut new);
                    self.load_block_name(key, &new, &tag);
                    self.world.block_entities.insert(key, new);
                    self.world.set_block_lock(key, &tag);
                    if hopper {
                        self.set_hopper_cooldown(key, hopper_cooldown);
                    }
                    self.update_spawner_display(key);
                    // BlockDataAccessor.setData: setChanged and sendBlockUpdated(3),
                    // even when the block state itself stays the same.
                    self.mark_block_entity_updated(key);
                    let state = self.world.block(p[0], p[1], p[2]);
                    // Redraw what shows the block entity (signs, banners).
                    let _ = self.world.set(p[0], p[1], p[2], state);
                }
                Ok(())
            }
            DataRef::Storage(id) => {
                self.score.storage.set(id, tag);
                Ok(())
            }
        }
    }
    fn data_name(&self, r: &DataRef) -> Text {
        match r {
            DataRef::Entity(t) => self.target_name(*t),
            DataRef::Block(p) => Text::literal(format!("{}, {}, {}", p[0], p[1], p[2])),
            DataRef::Storage(id) => Text::literal(id.clone()),
        }
    }
    fn modified_text(&self, r: &DataRef) -> Text {
        match r {
            DataRef::Entity(_) => {
                Text::translate("commands.data.entity.modified", &[self.data_name(r)])
            }
            DataRef::Block(p) => Text::translate(
                "commands.data.block.modified",
                &[
                    Text::literal(p[0].to_string()),
                    Text::literal(p[1].to_string()),
                    Text::literal(p[2].to_string()),
                ],
            ),
            DataRef::Storage(id) => Text::translate(
                "commands.data.storage.modified",
                &[Text::literal(id.clone())],
            ),
        }
    }
    fn query_text(&self, r: &DataRef, data: &Tag, path: Option<&NbtPath>) -> Text {
        // Only the live piston writer supplies this provenance. The same
        // compound in storage, an entity, or another block keeps default order.
        let piston = if let DataRef::Block(p) = r
            && self.moving_piston_data(*p).is_some()
        {
            match path {
                None => Some(snbt::PistonPart::Entity),
                Some(p) if p.is_field_path(&[]) => Some(snbt::PistonPart::Entity),
                Some(p) if p.is_field_path(&["blockState"]) => Some(snbt::PistonPart::State),
                Some(p) if p.is_field_path(&["blockState", "properties"]) => {
                    Some(snbt::PistonPart::Properties)
                }
                _ => None,
            }
        } else {
            None
        };
        let pretty = piston.map_or_else(|| snbt::pretty(data), |p| snbt::pretty_piston(data, p));
        match r {
            DataRef::Entity(_) => {
                Text::translate("commands.data.entity.query", &[self.data_name(r), pretty])
            }
            DataRef::Block(p) => Text::translate(
                "commands.data.block.query",
                &[
                    Text::literal(p[0].to_string()),
                    Text::literal(p[1].to_string()),
                    Text::literal(p[2].to_string()),
                    pretty,
                ],
            ),
            DataRef::Storage(id) => Text::translate(
                "commands.data.storage.query",
                &[Text::literal(id.clone()), pretty],
            ),
        }
    }
    fn get_text(&self, r: &DataRef, path: &NbtPath, scale: f64, value: i32) -> Text {
        let p = Text::literal(path.as_str());
        let (s, v) = (
            data_cmd::scale_text(scale),
            Text::literal(value.to_string()),
        );
        match r {
            DataRef::Entity(_) => {
                Text::translate("commands.data.entity.get", &[p, self.data_name(r), s, v])
            }
            DataRef::Block(b) => Text::translate(
                "commands.data.block.get",
                &[
                    p,
                    Text::literal(b[0].to_string()),
                    Text::literal(b[1].to_string()),
                    Text::literal(b[2].to_string()),
                    s,
                    v,
                ],
            ),
            DataRef::Storage(id) => Text::translate(
                "commands.data.storage.get",
                &[p, Text::literal(id.clone()), s, v],
            ),
        }
    }

    // ---- /data -----------------------------------------------------------

    fn path_arg(&self, ctx: &Context, name: &str) -> R<NbtPath> {
        let Some(Arg::Str(text)) = ctx.get(name) else {
            return Err(err("command.failed", &[]));
        };
        NbtPath::parse(text).map_err(path_error)
    }
    pub(super) fn cmd_data(&mut self, id: &str, ctx: &Context) -> R<i32> {
        let target = self.data_ref(ctx, 0)?;
        // An entity in another level is read and written in the level that
        // holds it.
        if let DataRef::Entity(t) = &target {
            let t = *t;
            let target = target.clone();
            return match self.in_target_level(t, |g| g.cmd_data_in(id, ctx, target)) {
                Some(r) => r,
                None => Err(err("argument.entity.notfound.entity", &[])),
            };
        }
        self.cmd_data_in(id, ctx, target)
    }
    fn cmd_data_in(&mut self, id: &str, ctx: &Context, target: DataRef) -> R<i32> {
        match id {
            "data.merge" => {
                let Some(Arg::Str(nbt)) = ctx.get("nbt") else {
                    return Ok(0);
                };
                let (nbt, _) = parse_snbt(nbt).map_err(|e| err("argument.nbt.invalid", &[&e]))?;
                let old = self.data_of(&target)?;
                if horizon_client::nbt_path::too_deep(&nbt, 0) {
                    return Err(err("arguments.nbtpath.too_deep", &[]));
                }
                let result = data_cmd::merged(&old, &nbt);
                if old == result {
                    return Err(err("commands.data.merge.failed", &[]));
                }
                self.set_data_of(&target, result)?;
                let message = self.modified_text(&target);
                self.feedback(message);
                Ok(1)
            }
            "data.get" => {
                let data = self.data_of(&target)?;
                if ctx.get("path").is_none() {
                    let message = self.query_text(&target, &data, None);
                    self.system_feedback(message);
                    return Ok(1);
                }
                let path = self.path_arg(ctx, "path")?;
                let tag = data_cmd::single_tag(&path, &data)?;
                if let Some(Arg::Double(scale)) = ctx.get("scale") {
                    let value = data_cmd::scaled_value(&tag, &path, *scale)?;
                    let message = self.get_text(&target, &path, *scale, value);
                    self.system_feedback(message);
                    return Ok(value);
                }
                let value = data_cmd::get_value(&tag, &path)?;
                let message = self.query_text(&target, &tag, Some(&path));
                self.system_feedback(message);
                Ok(value)
            }
            "data.remove" => {
                let path = self.path_arg(ctx, "path")?;
                let mut data = self.data_of(&target)?;
                let count = path.remove(&mut data);
                if count == 0 {
                    return Err(err("commands.data.merge.failed", &[]));
                }
                self.set_data_of(&target, data)?;
                let message = self.modified_text(&target);
                self.feedback(message);
                Ok(count as i32)
            }
            "data.modify" => self.cmd_data_modify(ctx, target),
            _ => Err(err("command.failed", &[])),
        }
    }
    /// A message sent without the feedback gamerule check (`sendSuccess(.., false)`).
    fn system_feedback(&mut self, message: Text) {
        self.feedback(message);
    }
    fn cmd_data_modify(&mut self, ctx: &Context, target: DataRef) -> R<i32> {
        let target_path = self.path_arg(ctx, "targetPath")?;
        let after_modify: Vec<&String> = ctx
            .literals
            .iter()
            .skip_while(|l| l.as_str() != "modify")
            .collect();
        let op = after_modify
            .iter()
            .find_map(|l| match l.as_str() {
                "prepend" => Some(Op::Prepend),
                "append" => Some(Op::Append),
                "set" => Some(Op::Set),
                "merge" => Some(Op::Merge),
                "insert" => Some(Op::Insert(match ctx.get("index") {
                    Some(Arg::Int(i)) => *i,
                    _ => 0,
                })),
                _ => None,
            })
            .unwrap_or(Op::Set);
        let sources: Vec<Tag> = if ctx.has("value") {
            let Some(Arg::Str(text)) = ctx.get("value") else {
                return Ok(0);
            };
            vec![
                parse_snbt(text)
                    .map_err(|e| err("argument.nbt.invalid", &[&e]))?
                    .0,
            ]
        } else {
            let source = self.data_ref(ctx, 1)?;
            let data = self.data_of(&source)?;
            let tags = if ctx.get("sourcePath").is_some() {
                self.path_arg(ctx, "sourcePath")?
                    .get(&data)
                    .map_err(path_error)?
            } else {
                vec![data]
            };
            if ctx.has("string") {
                let start = match ctx.get("start") {
                    Some(Arg::Int(i)) => Some(*i),
                    _ => None,
                };
                let end = match ctx.get("end") {
                    Some(Arg::Int(i)) => Some(*i),
                    _ => None,
                };
                let mut out = Vec::new();
                for t in &tags {
                    let text = data_cmd::as_text(t)?;
                    let text = match start {
                        Some(s) => data_cmd::substring(&text, s, end)?,
                        None => text,
                    };
                    out.push(Tag::String(text.as_str().into()));
                }
                out
            } else {
                tags
            }
        };
        let mut data = self.data_of(&target)?;
        let changed = data_cmd::modify(op, &mut data, &target_path, &sources)?;
        if changed == 0 {
            return Err(err("commands.data.merge.failed", &[]));
        }
        self.set_data_of(&target, data)?;
        let message = self.modified_text(&target);
        self.feedback(message);
        Ok(changed as i32)
    }

    // ---- /tag ------------------------------------------------------------

    pub(super) fn cmd_tag(&mut self, id: &str, ctx: &Context) -> R<i32> {
        let targets = self.entities(ctx, "targets", false)?;
        let name = match ctx.get("name") {
            Some(Arg::Str(n)) => n.clone(),
            _ => String::new(),
        };
        let mut tracker = Tracker::default();
        let holder = |g: &Self, t: Target| Holder {
            name: String::new(),
            text: g.target_name(t),
            display: None,
        };
        let mut all: Vec<String> = Vec::new();
        for &t in &targets {
            let mut tags = self.tags_of(t);
            let h = holder(self, t);
            match id {
                "tag.add" => {
                    let added = tags.len() < 1024 && !tags.contains(&name);
                    if added {
                        tags.push(name.clone());
                        self.set_entity_tags(t, &tags);
                    }
                    tracker.track(&h, i32::from(added));
                }
                "tag.remove" => {
                    let before = tags.len();
                    tags.retain(|x| x != &name);
                    let removed = tags.len() != before;
                    if removed {
                        self.set_entity_tags(t, &tags);
                    }
                    tracker.track(&h, i32::from(removed));
                }
                _ => {
                    tracker.track(&h, tags.len() as i32);
                    for tag in tags {
                        if !all.contains(&tag) {
                            all.push(tag);
                        }
                    }
                }
            }
        }
        let num = |n: usize| Text::literal(n.to_string());
        let n = name.clone();
        let (message, total) = match id {
            "tag.add" => tracker.message(
                false,
                Some(err("commands.tag.add.failed", &[])),
                |h, _| {
                    Text::translate(
                        "commands.tag.add.success.single",
                        &[Text::literal(n.clone()), h.text.clone()],
                    )
                },
                |c, _| {
                    Text::translate(
                        "commands.tag.add.success.multiple",
                        &[Text::literal(n.clone()), num(c)],
                    )
                },
            ),
            "tag.remove" => tracker.message(
                false,
                Some(err("commands.tag.remove.failed", &[])),
                |h, _| {
                    Text::translate(
                        "commands.tag.remove.success.single",
                        &[Text::literal(n.clone()), h.text.clone()],
                    )
                },
                |c, _| {
                    Text::translate(
                        "commands.tag.remove.success.multiple",
                        &[Text::literal(n.clone()), num(c)],
                    )
                },
            ),
            _ => {
                let count = all.len();
                let message = if all.is_empty() {
                    tracker
                        .message(
                            false,
                            None,
                            |h, _| {
                                Text::translate(
                                    "commands.tag.list.single.empty",
                                    std::slice::from_ref(&h.text),
                                )
                            },
                            |c, _| Text::translate("commands.tag.list.multiple.empty", &[num(c)]),
                        )?
                        .0
                } else {
                    let list = {
                        let mut sorted = all.clone();
                        sorted.sort();
                        format_list(
                            sorted
                                .into_iter()
                                .map(|s| Text::literal(s).with_color(horizon_client::text::GREEN))
                                .collect(),
                        )
                    };
                    tracker
                        .message(
                            true,
                            None,
                            |h, _| {
                                Text::translate(
                                    "commands.tag.list.single.success",
                                    &[h.text.clone(), num(count), list.clone()],
                                )
                            },
                            |c, _| {
                                Text::translate(
                                    "commands.tag.list.multiple.success",
                                    &[num(c), num(count), list.clone()],
                                )
                            },
                        )?
                        .0
                };
                self.feedback(message);
                return Ok(count as i32);
            }
        }?;
        self.feedback(message);
        Ok(total)
    }

    // ---- /summon ---------------------------------------------------------

    /// Spawn an entity from its compound (`EntityType.loadEntityRecursive`);
    /// returns what was created.
    pub(in crate::game) fn spawn_entity_from_nbt(&mut self, tag: Tag) -> Option<Target> {
        let key = {
            let p = entity_nbt::position(&tag)?;
            ((p.x.floor() as i32) >> 4, (p.z.floor() as i32) >> 4)
        };
        // Only this stack spawns now: the entities of chunks that finished
        // loading wait for the level's entity tick, as in vanilla
        // (PersistentEntitySectionManager.processPendingLoads), and must not
        // take the ids counted as this stack's.
        let mut waiting = std::mem::take(&mut self.world.loaded_entities);
        let before = self.next_entity.get();
        let mut tag = tag;
        crate::game::persist::mark_fresh(&mut tag);
        self.world.loaded_entities.push((key, vec![tag]));
        self.spawn_loaded_entities();
        waiting.append(&mut self.world.loaded_entities);
        self.world.loaded_entities = waiting;
        if self.next_entity.get() == before {
            return None;
        }
        // The root of the stack is the first entity spawned.
        let id = before + 1;
        if self.mobs.iter().any(|m| m.id == id) {
            Some(Target::Mob(id))
        } else if self.dropped.iter().any(|e| e.id == id) {
            Some(Target::Item(id))
        } else if self.armor_stands.iter().any(|a| a.id == id) {
            Some(Target::Stand(id))
        } else if self.item_frames.iter().any(|f| f.id == id) {
            Some(Target::Frame(id))
        } else if self.paintings.iter().any(|p| p.id == id) {
            Some(Target::Painting(id))
        } else if self.boats.iter().any(|b| b.id == id) {
            Some(Target::Boat(id))
        } else if self.carts.iter().any(|c| c.id == id) {
            Some(Target::Cart(id))
        } else if self.others.iter().any(|o| o.id == id) {
            Some(Target::Other(id))
        } else if self.tnts.iter().any(|t| t.id == id) {
            Some(Target::Tnt(id))
        } else if self.falling.iter().any(|f| f.id == id) {
            Some(Target::Falling(id))
        } else if self.rockets.iter().any(|r| r.id == id) {
            Some(Target::Rocket(id))
        } else if self.tridents.iter().any(|t| t.id == id) {
            Some(Target::Trident(id))
        } else if self.ominous_spawners.iter().any(|s| s.id == id) {
            Some(Target::Spawner(id))
        } else {
            None
        }
    }
    /// The `summon <entity> <pos> <nbt>` form.
    pub(in crate::game) fn summon_with_nbt(
        &mut self,
        kind: &str,
        pos: [f64; 3],
        nbt: &str,
    ) -> R<Option<Target>> {
        let (mut tag, _) = parse_snbt(nbt).map_err(|e| err("argument.nbt.invalid", &[&e]))?;
        if !matches!(tag, Tag::Compound(_)) {
            return Err(err("argument.nbt.expected.compound", &[]));
        }
        set_key(&mut tag, "id", Tag::String(kind.into()));
        // Turtle.readAdditionalSaveData chooses its home before SummonCommand's snapTo.
        // Preserve that load-stage default while the shared loader receives the final Pos.
        if kind == "minecraft:turtle"
            && !matches!(tag.get("home_pos"), Some(Tag::IntArray(home)) if home.len() == 3)
        {
            let home = entity_nbt::position(&tag).map_or([0; 3], |p| {
                [p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32]
            });
            set_key(&mut tag, "home_pos", Tag::IntArray(home.to_vec()));
        }
        place_summoned(&mut tag, pos);
        crate::game::server_mods::lifetime::mark_command_spawn(&mut tag);
        let from = self.mobs.len();
        let canceled = self.persist.joins_canceled;
        let target = self.spawn_entity_from_nbt(tag);
        self.native_mobs_joined(from, false);
        // A mod kept the entity out: tryAddFreshEntityWithPassengers is false.
        if self.persist.joins_canceled != canceled
            && target.is_none_or(|t| self.target_position(t).is_none())
        {
            return Err(err("commands.summon.failed.uuid", &[]));
        }
        Ok(target)
    }
}

#[cfg(test)]
mod loot_table_tests {
    use crate::game::{Audio, Game, Options, Progress, Settings, load_resources};
    use horizon_client::{
        chunk::Chunk,
        containers::BlockEntity,
        items::ItemStack,
        save::{self, ChunkExtras, RolledLoot},
    };
    use horizon_world::nbt::Tag;
    use std::sync::Arc;

    const TABLE: &str = "minecraft:chests/simple_dungeon";

    /// The chest as a chunk save writes it, and its slots when that save loads.
    fn saved_and_reloaded(game: &Game<'_>, pos: (i32, i32, i32)) -> (Tag, Vec<Option<ItemStack>>) {
        let live = game.world.chunks.get(&(0, 0)).unwrap().clone();
        let chunk = game.with_entities([&live]).remove(0);
        let registry = game.pack.assets.registry;
        let encoded = save::encode(&chunk, registry, game.res.biomes());
        let Some(Tag::List(list)) = encoded.tag.get("block_entities") else {
            panic!("no block entities");
        };
        let saved = list
            .iter()
            .find(|t| save::number(t.get("x")) == Some(i64::from(pos.0)))
            .unwrap()
            .clone();
        let reloaded = save::decode(&encoded, registry, game.res.biomes()).unwrap();
        let (_, BlockEntity::Chest(slots)) = reloaded
            .block_entities
            .iter()
            .find(|(p, _)| *p == pos)
            .unwrap()
        else {
            panic!("chest");
        };
        (saved, slots.clone())
    }

    /// RandomizableContainer.tryLoadLootTable: a tag without a table loads an
    /// empty chest that stays so, and one with a table keeps it.
    #[test]
    #[ignore = "needs prepared resources in HORIZON_TEST_RESOURCES"]
    fn data_commands_on_an_unopened_loaded_chest_survive_a_save_and_reload() {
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
            &mut |_, _| unreachable!(),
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
        game.build_registries();
        game.set_allow_commands(true);

        // Two chests as a load leaves them: rolled, with the table in their source.
        let removed = (1, 64, 2);
        let merged = (2, 64, 2);
        let chest = game
            .pack
            .assets
            .registry
            .default_state("minecraft:chest")
            .unwrap();
        let mut chunk = Chunk::empty(0, 0);
        let mut extras = ChunkExtras::default();
        for pos in [removed, merged] {
            let mut slots = vec![None; 27];
            slots[0] = Some(ItemStack::new("minecraft:gold_ingot", 2));
            chunk.set(pos.0, pos.1, pos.2, chest.0);
            extras.rolled_loot.push(RolledLoot {
                pos,
                table: TABLE.into(),
                seed: Some(42),
                items: save::encode_items(&slots),
            });
            extras.block_entity_sources.push((
                pos,
                Tag::compound([
                    ("id", Tag::String("minecraft:chest".into())),
                    ("x", Tag::Int(pos.0)),
                    ("y", Tag::Int(pos.1)),
                    ("z", Tag::Int(pos.2)),
                    ("LootTable", Tag::String(TABLE.into())),
                    ("LootTableSeed", Tag::Long(42)),
                ]),
            ));
            game.world
                .block_entities
                .insert(pos, BlockEntity::Chest(slots));
        }
        chunk.saved = Some(Arc::new(extras));
        game.world.chunks.insert((0, 0), Arc::new(chunk));

        assert!(game.run_command("data remove block 1 64 2 LootTable"));
        let (saved, slots) = saved_and_reloaded(&game, removed);
        assert!(
            saved.get("LootTable").is_none(),
            "the emptied chest rolls again on load: {saved:?}"
        );
        assert!(saved.get("LootTableSeed").is_none());
        assert!(slots.iter().all(Option::is_none));

        assert!(game.run_command("data merge block 2 64 2 {LootTableSeed:7L}"));
        let (saved, _) = saved_and_reloaded(&game, merged);
        assert_eq!(save::text(saved.get("LootTable")).as_deref(), Some(TABLE));
        assert_eq!(save::number(saved.get("LootTableSeed")), Some(7));
        assert!(saved.get("Items").is_none());
    }
}

#[cfg(test)]
mod block_entity_persist_tests {
    use crate::game::native_machines::tests::server_game;
    use horizon_client::{
        containers::{BlockEntity, HOPPER_SLOTS},
        save,
    };
    use horizon_core::position::BlockPos;
    use horizon_world::nbt::Tag;
    use std::sync::Arc;

    fn saved_and_loaded(game: &crate::game::Game<'_>) -> (Tag, horizon_client::chunk::Chunk) {
        let live = game.world.chunks.get(&(0, 0)).unwrap().clone();
        let chunk = game.with_entities([&live]).remove(0);
        let registry = game.pack.assets.registry;
        let encoded = save::encode(&chunk, registry, game.res.biomes());
        let Some(Tag::List(list)) = encoded.tag.get("block_entities") else {
            panic!("no block entities");
        };
        let saved = list
            .iter()
            .find(|t| {
                let p = [t.get("x"), t.get("y"), t.get("z")]
                    .map(|v| save::number(v).unwrap_or(0) as i32);
                p == [2, 70, 3] || p == [3, 70, 4]
            })
            .cloned()
            .expect("saved block entity");
        let loaded = save::decode(&encoded, registry, game.res.biomes()).expect("chunk decodes");
        (saved, loaded)
    }

    #[test]
    fn a_hoppers_transfer_cooldown_survives_save_and_reload() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut game = server_game();
        let pos = (2, 70, 3);
        let state = game
            .pack
            .assets
            .registry
            .default_state("minecraft:hopper")
            .unwrap();
        game.world.set(pos.0, pos.1, pos.2, state).unwrap();
        game.world
            .block_entities
            .insert(pos, BlockEntity::Chest(vec![None; HOPPER_SLOTS]));
        game.set_hopper_cooldown(pos, 5);
        assert_eq!(game.hopper_cooldown(pos), 5);
        let tag = game.block_entity_nbt([pos.0, pos.1, pos.2]).unwrap();
        assert_eq!(save::number(tag.get("TransferCooldown")), Some(5));

        let (saved, mut loaded) = saved_and_loaded(&game);
        assert_eq!(
            save::text(saved.get("id")).as_deref(),
            Some("minecraft:hopper")
        );
        assert_eq!(save::number(saved.get("TransferCooldown")), Some(5));

        let mut reloaded = server_game();
        let entities = std::mem::take(&mut loaded.block_entities);
        reloaded.world.block_entities.load_chunk(entities);
        reloaded.world.chunks.insert((0, 0), Arc::new(loaded));
        reloaded.register_chunk_ticks((0, 0));
        assert_eq!(reloaded.hopper_cooldown(pos), 5);
        let tag = reloaded.block_entity_nbt([pos.0, pos.1, pos.2]).unwrap();
        assert_eq!(save::number(tag.get("TransferCooldown")), Some(5));

        reloaded.set_allow_commands(true);
        assert!(reloaded.run_command("data modify block 2 70 3 TransferCooldown set value 9"));
        assert_eq!(reloaded.hopper_cooldown(pos), 9);
        let tag = reloaded.block_entity_nbt([pos.0, pos.1, pos.2]).unwrap();
        assert_eq!(save::number(tag.get("TransferCooldown")), Some(9));
    }

    #[test]
    fn a_comparators_output_signal_survives_save_and_reload() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut game = server_game();
        let pos = (3, 70, 4);
        let state = game
            .pack
            .assets
            .registry
            .default_state("minecraft:comparator")
            .unwrap();
        let state = game
            .with_props(state, &[("facing", "east"), ("powered", "true")])
            .unwrap();
        game.world.set(pos.0, pos.1, pos.2, state).unwrap();
        let at = BlockPos::new(pos.0, pos.1, pos.2);
        game.block_ticks.comparator_outputs.insert(at, 11);

        let (saved, mut loaded) = saved_and_loaded(&game);
        assert_eq!(
            save::text(saved.get("id")).as_deref(),
            Some("minecraft:comparator")
        );
        assert_eq!(save::number(saved.get("OutputSignal")), Some(11));

        let mut reloaded = server_game();
        let entities = std::mem::take(&mut loaded.block_entities);
        reloaded.world.block_entities.load_chunk(entities);
        reloaded.world.chunks.insert((0, 0), Arc::new(loaded));
        reloaded.register_chunk_ticks((0, 0));
        assert_eq!(reloaded.block_ticks.comparator_outputs.get(&at), Some(&11));
        let tag = reloaded.block_entity_nbt([pos.0, pos.1, pos.2]).unwrap();
        assert_eq!(save::number(tag.get("OutputSignal")), Some(11));

        // The restored output drives the comparator's signal to its front.
        let front = BlockPos::new(pos.0 - 1, pos.1, pos.2);
        let signal =
            reloaded.with_level(|b, level, ticks| b.best_neighbor_signal(level, ticks, front));
        assert_eq!(signal, 11);
    }
}

#[cfg(test)]
mod entity_apply_helper_tests {
    use super::*;

    #[test]
    fn loaded_motion_zeroes_components_over_ten() {
        let tag = Tag::compound([(
            "Motion",
            Tag::List(vec![
                Tag::Double(1.5f64.to_bits()),
                Tag::Double(10.0f64.to_bits()),
                Tag::Double((-10.0001f64).to_bits()),
            ]),
        )]);
        assert_eq!(loaded_motion(&tag), Vec3::new(1.5, 10.0, 0.0));
        assert_eq!(loaded_motion(&Tag::Compound(Compound::new())), Vec3::ZERO);
    }

    #[test]
    fn with_default_pos_fills_only_an_absent_or_invalid_position() {
        let mut tag = Tag::Compound(Compound::new());
        with_default_pos(&mut tag);
        assert_eq!(entity_nbt::position(&tag), Some(Vec3::ZERO));
        let pos = Tag::List(vec![
            Tag::Double(4.0f64.to_bits()),
            Tag::Double(64.0f64.to_bits()),
            Tag::Double((-2.0f64).to_bits()),
        ]);
        let mut tag = Tag::compound([("Pos", pos.clone())]);
        with_default_pos(&mut tag);
        assert_eq!(tag.get("Pos"), Some(&pos));
        // A malformed Pos also reads as ZERO and is normalized to it.
        let mut bad = Tag::compound([("Pos", Tag::String("nope".into()))]);
        with_default_pos(&mut bad);
        assert_eq!(entity_nbt::position(&bad), Some(Vec3::ZERO));
    }

    #[test]
    fn a_merged_item_stack_that_is_empty_invalid_or_out_of_range_discards_the_item() {
        let stack = |body: &str| {
            let (tag, _) = parse_snbt(&format!("{{{body}}}")).unwrap();
            non_empty_item_stack(&tag)
        };
        assert_eq!(
            stack(r#"Item:{id:"minecraft:stone",count:3}"#)
                .map(|s| (s.item.to_string(), s.count)),
            Some(("minecraft:stone".into(), 3))
        );
        assert_eq!(
            stack(r#"Item:{id:"minecraft:diamond"}"#).map(|s| s.count),
            Some(1)
        );
        assert_eq!(
            stack(r#"Item:{id:"minecraft:stone",count:99}"#).map(|s| s.count),
            Some(99)
        );
        for body in [
            "",
            r#"Item:{id:"minecraft:air",count:1}"#,
            r#"Item:{id:"minecraft:stone",count:0}"#,
            r#"Item:{id:"minecraft:stone",count:-1}"#,
            r#"Item:{id:"minecraft:stone",count:100}"#,
            r#"Item:{id:"minecraft:stone",count:"2"}"#,
            r#"Item:"minecraft:stone""#,
            r#"Item:{id:"not an id",count:1}"#,
        ] {
            assert!(stack(body).is_none(), "{body}");
        }
    }

    #[test]
    fn other_entity_load_normalizes_entity_load_fields_and_keeps_text() {
        let prior = Tag::compound([("text", Tag::String("old".into()))]);
        // A text_display whose merged tag dropped `text` keeps the previous
        // raw text; the display's saved base fields are normalized with
        // Entity.load defaults and its teleport_duration clamped to 0..59.
        let merged = Tag::compound([
            ("id", Tag::String("minecraft:marker".into())),
            ("UUID", Tag::IntArray(vec![9, 9, 9, 9])),
            (
                "Pos",
                Tag::List(
                    [1.5_f64, 70.0, -2.5]
                        .map(|v| Tag::Double(v.to_bits()))
                        .to_vec(),
                ),
            ),
            (
                "Motion",
                Tag::List(
                    [0.5_f64, 50.0, -0.25]
                        .map(|v| Tag::Double(v.to_bits()))
                        .to_vec(),
                ),
            ),
            (
                "Rotation",
                Tag::List(vec![
                    Tag::Float(30.0f32.to_bits()),
                    Tag::Float((-12.0f32).to_bits()),
                ]),
            ),
            ("teleport_duration", Tag::Int(100)),
            ("OnGround", Tag::Byte(1)),
            ("Invulnerable", Tag::Byte(1)),
            ("Fire", Tag::Int(5)),
            ("PortalCooldown", Tag::Int(7)),
        ]);
        let (tag, position, rotation) = load_other_entity(
            "minecraft:text_display",
            merged,
            Some(&prior),
            [1, 2, 3, 4],
        );
        assert_eq!(position, Vec3::new(1.5, 70.0, -2.5));
        assert_eq!(rotation, [30.0, -12.0]);
        assert_eq!(
            save::text(tag.get("id")).as_deref(),
            Some("minecraft:text_display")
        );
        assert_eq!(entity_nbt::uuid(&tag), Some([1, 2, 3, 4]));
        assert_eq!(save::text(tag.get("text")).as_deref(), Some("old"));
        assert_eq!(save::number(tag.get("teleport_duration")), Some(59));
        assert_eq!(save::number(tag.get("OnGround")), Some(1));
        assert_eq!(save::number(tag.get("Invulnerable")), Some(1));
        assert_eq!(save::number(tag.get("Fire")), Some(5));
        assert_eq!(save::number(tag.get("Air")), Some(300));
        assert_eq!(save::number(tag.get("PortalCooldown")), Some(7));
        assert_eq!(save::float(tag.get("fall_distance")), Some(0.0));
        assert_eq!(loaded_motion(&tag), Vec3::new(0.5, 0.0, -0.25));

        // A merged `text` key replaces the old one; missing Pos/Rotation
        // default to ZERO and the other base keys to their Entity.load values.
        let merged = Tag::compound([("text", Tag::String("new".into()))]);
        let (tag, position, rotation) = load_other_entity(
            "minecraft:text_display",
            merged,
            Some(&prior),
            [1, 2, 3, 4],
        );
        assert_eq!(save::text(tag.get("text")).as_deref(), Some("new"));
        assert_eq!(position, Vec3::ZERO);
        assert_eq!(rotation, [0.0, 0.0]);
        let (tag, _, _) = load_other_entity(
            "minecraft:marker",
            Tag::compound([("id", Tag::String("minecraft:armor_stand".into()))]),
            None,
            [5, 6, 7, 8],
        );
        assert_eq!(save::text(tag.get("id")).as_deref(), Some("minecraft:marker"));
        assert_eq!(save::number(tag.get("Fire")), Some(0));
        assert_eq!(save::number(tag.get("Air")), Some(300));
        assert_eq!(save::number(tag.get("OnGround")), Some(0));
        assert_eq!(save::number(tag.get("PortalCooldown")), Some(0));
    }
}
