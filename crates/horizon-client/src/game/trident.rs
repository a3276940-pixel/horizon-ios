//! Tridents: `TridentItem.releaseUsing` (throw after 10 ticks, or Riptide in
//! water or rain) and `ThrownTrident` (arrow flight with 0.99 water inertia,
//! 8 damage plus Impaling, the reversed bounce off a hit, sticking, Loyalty's
//! return to the owner, pickup) with `ThrownTridentRenderer`, and Channeling's
//! lightning on a hit (`channeling.json`).
use super::Game;
use horizon_client::{
    arrows::{Pickup, back_off, clip_block_hit, lerp_rotation},
    collisions::SceneCollisions,
    enchant::EffectContext,
    items::ItemStack,
    mesher::Vertex,
    mobs::{Damage, DamageKind, Species, Who, anim::Poses},
    projectiles::ProjectileWorld,
};
use horizon_core::{
    geometry::{Aabb, Vec3, traverse_blocks, trig},
    position::BlockPos,
    random::RandomSource,
};

/// `TridentItem.releaseUsing`'s riptide push: the view direction in float through `Mth`'s table,
/// scaled to `strength` as `component * (strength / Mth.sqrt(h*h + k*k + l*l))`, widened by `push`.
pub(super) fn riptide_push(yaw: f32, pitch: f32, strength: f32) -> [f64; 3] {
    let sin = |degrees: f32| trig::sin(f64::from(degrees * trig::DEG_TO_RAD));
    let cos = |degrees: f32| trig::cos(f64::from(degrees * trig::DEG_TO_RAD));
    let h = -sin(yaw) * cos(pitch);
    let k = -sin(pitch);
    let l = cos(yaw) * cos(pitch);
    let m = (h * h + k * k + l * l).sqrt();
    [h * (strength / m), k * (strength / m), l * (strength / m)].map(f64::from)
}

pub(super) struct ThrownTrident {
    /// When it joined its list (`horizon_client::join_seq`); set by the list.
    pub(super) join: horizon_client::join_seq::JoinSeq,
    /// The entity id a server tracks it by (0 until it is tracked).
    pub id: u32,
    pub(super) stack: ItemStack,
    pub(super) position: Vec3,
    pub(super) previous: Vec3,
    pub(super) velocity: Vec3,
    pub(super) yaw: f32,
    pub(super) pitch: f32,
    pub(super) in_ground: bool,
    in_ground_time: u32,
    /// `AbstractArrow.life`, the saved despawn count: kept apart from
    /// `in_ground_time`, as loaded (negative too).
    life: i32,
    /// `AbstractArrow.shakeTime`: seven ticks after sticking, no pickup.
    shake: u32,
    dealt_damage: bool,
    pub(super) loyalty: u32,
    pub(super) no_physics: bool,
    returning: u32,
    /// `AbstractArrow.pickup`: 0 disallowed (a mob's), 1 allowed, 2 creative only.
    pickup: Pickup,
    /// `Entity.isNoGravity`: `AbstractArrow.applyGravity` then skips the pull.
    pub(super) no_gravity: bool,
    /// `Entity.remainingFireTicks`; on clients, the synchronized on-fire flag.
    pub(super) fire_ticks: i32,
    /// Water membership from the preceding `baseTick` (not updated while stuck).
    was_touching_water: bool,
    /// `Entity.random`, used for the extinguishing sound and a breeze's turn.
    random: horizon_core::random::LegacyRandom,
    /// `Projectile.lastDeflectedBy`: the breeze that already turned this trident.
    deflected_by: Option<u32>,
    /// The entity id a server sent as its owner (the one Loyalty returns it to).
    pub(super) owner: u32,
    /// The guest that threw it (`Projectile.getOwner`); `None` for the host.
    pub(super) guest: Option<u32>,
    /// `Projectile.ownerUUID`: the thrower, saved as `Owner` for any owner.
    pub(super) owner_uuid: Option<[i32; 4]>,
    /// `AbstractArrow.baseDamage` (`damage` in its save), 2 by default.
    pub(super) damage: f64,
    /// `AbstractArrow.isCritArrow` (`crit`).
    pub(super) critical: bool,
    /// `AbstractArrow.getPierceLevel` (`PierceLevel`).
    pub(super) pierce_level: u8,
    /// `AbstractArrow.getWeaponItem` (`weapon`): the stack that threw it.
    pub(super) weapon: Option<ItemStack>,
    /// `AbstractArrow.getDefaultHitGroundSoundEvent` (`SoundEvent`).
    pub(super) sound_event: String,
    /// `Projectile.hasBeenShot`: true once it has ticked in flight.
    pub(super) has_been_shot: bool,
    /// `Projectile.leftOwner`: the owner has been left.
    pub(super) left_owner: bool,
    /// Carpet's `projectiles` trajectory logger finished for this trident (after
    /// the first block or entity hit); Horizon guard since Carpet keeps the
    /// helper null.
    log_finished: bool,
}
/// A player a trident can return to (its owner) or that can pick it up: this
/// game's own, or a server's guest in this level, which is all a server has.
struct Catcher {
    /// The guest's connection; `None` for this game's player.
    guest: Option<u32>,
    /// The guest's entity id (unused for this game's player).
    id: i32,
    feet: Vec3,
    eye: Vec3,
    /// `Player.aiStep` touches things only while alive and not a spectator.
    touches: bool,
}
impl ThrownTrident {
    /// A trident loaded from its NBT (`AbstractArrow.readAdditionalSaveData`).
    pub(super) fn from_nbt(n: horizon_client::entity_nbt::TridentNbt) -> Self {
        let mut t = Self::remote(0, n.position, n.yaw, n.pitch);
        t.loyalty = n.item.enchantment_level("minecraft:loyalty");
        t.stack = n.item;
        t.velocity = n.motion;
        t.in_ground = n.in_ground;
        t.life = n.life;
        t.in_ground_time = 0;
        t.shake = n.shake;
        t.dealt_damage = n.dealt_damage;
        t.pickup = n.pickup;
        t.no_gravity = n.no_gravity;
        t.fire_ticks = n.fire_ticks;
        t.owner_uuid = n.owner;
        t.damage = n.damage;
        t.critical = n.critical;
        t.pierce_level = n.pierce_level;
        t.weapon = n.weapon;
        t.sound_event = n.sound_event;
        t.has_been_shot = n.has_been_shot;
        t.left_owner = n.left_owner;
        t
    }
    /// `ThrownTrident.readAdditionalSaveData` on a live trident (`/data merge
    /// entity`): the saved fields are replaced, while runtime-only state
    /// (`id`, `join`, `in_ground_time`, `returning`, `deflected_by`,
    /// `random`, `no_physics`, `was_touching_water`, `log_finished`) stays. The caller
    /// resolves `owner`/`guest` from `owner_uuid` as `persist::load_trident`
    /// does.
    pub(super) fn apply_nbt(&mut self, n: horizon_client::entity_nbt::TridentNbt) {
        let m = n.motion;
        let loyalty = n.item.enchantment_level("minecraft:loyalty");
        self.stack = n.item;
        self.loyalty = loyalty;
        self.position = n.position;
        self.previous = n.position;
        // Entity.load zeroes a Motion component whose magnitude exceeds 10.
        self.velocity = Vec3::new(
            if m.x.abs() > 10.0 { 0.0 } else { m.x },
            if m.y.abs() > 10.0 { 0.0 } else { m.y },
            if m.z.abs() > 10.0 { 0.0 } else { m.z },
        );
        self.yaw = n.yaw;
        self.pitch = n.pitch;
        self.in_ground = n.in_ground;
        self.life = n.life;
        self.shake = n.shake;
        self.dealt_damage = n.dealt_damage;
        self.pickup = n.pickup;
        self.no_gravity = n.no_gravity;
        self.fire_ticks = n.fire_ticks;
        self.owner_uuid = n.owner;
        self.damage = n.damage;
        self.critical = n.critical;
        self.pierce_level = n.pierce_level;
        self.weapon = n.weapon;
        self.sound_event = n.sound_event;
        self.has_been_shot = n.has_been_shot;
        self.left_owner = n.left_owner;
    }
    /// `AbstractArrow.addAdditionalSaveData` + `ThrownTrident.addAdditionalSaveData`.
    pub(super) fn to_nbt(
        &self,
        uuid: [i32; 4],
        raw: Option<&horizon_world::nbt::Tag>,
    ) -> horizon_world::nbt::Tag {
        horizon_client::entity_nbt::trident_to_nbt_full(
            &horizon_client::entity_nbt::TridentSave {
                position: self.position,
                motion: self.velocity,
                yaw: self.yaw,
                pitch: self.pitch,
                in_ground: self.in_ground,
                life: self.life,
                shake: self.shake,
                dealt_damage: self.dealt_damage,
                pickup: self.pickup,
                no_gravity: self.no_gravity,
                fire_ticks: self.fire_ticks,
                item: &self.stack,
            },
            &horizon_client::entity_nbt::TridentSaveExtra {
                owner: self.owner_uuid,
                damage: self.damage,
                critical: self.critical,
                pierce_level: self.pierce_level,
                weapon: self.weapon.as_ref(),
                sound_event: Some(self.sound_event.as_str()),
                has_been_shot: self.has_been_shot,
                left_owner: self.left_owner,
            },
            uuid,
            raw,
        )
    }
    /// A trident a server sent (`handleAddEntity`): placed and moved by it.
    pub(super) fn remote(id: u32, position: Vec3, yaw: f32, pitch: f32) -> Self {
        Self {
            join: Default::default(),
            id,
            stack: ItemStack::new("minecraft:trident", 1),
            position,
            previous: position,
            velocity: Vec3::ZERO,
            yaw,
            pitch,
            in_ground: false,
            in_ground_time: 0,
            life: 0,
            shake: 0,
            dealt_damage: false,
            loyalty: 0,
            no_physics: false,
            returning: 0,
            pickup: Pickup::Allowed,
            no_gravity: false,
            fire_ticks: 0,
            was_touching_water: false,
            random: horizon_core::random::LegacyRandom::new(i64::from(id)),
            owner: 0,
            guest: None,
            deflected_by: None,
            owner_uuid: None,
            damage: 2.0,
            critical: false,
            pierce_level: 0,
            weapon: None,
            sound_event: "minecraft:item.trident.hit_ground".to_string(),
            has_been_shot: false,
            left_owner: false,
            log_finished: false,
        }
    }
    /// `ThrownTrident.tickDespawn`: a Loyalty trident that can be picked up never
    /// counts; any other adds one to `life` (`AbstractArrow.tickDespawn`) and
    /// is discarded at 1200. True when it is discarded.
    fn tick_despawn(&mut self) -> bool {
        if self.loyalty > 0 && self.pickup != Pickup::CreativeOnly {
            return false;
        }
        self.life += 1;
        self.life >= 1200
    }
    /// `ThrownTrident.tick`'s Loyalty return: pulled up and towards the
    /// owner's eye.
    fn loyalty_pull(&mut self, owner_eye: Vec3) {
        let v = Vec3::new(
            owner_eye.x - self.position.x,
            owner_eye.y - self.position.y,
            owner_eye.z - self.position.z,
        );
        self.position.y += v.y * 0.015 * f64::from(self.loyalty);
        let len = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt().max(1e-9);
        let accel = 0.05 * f64::from(self.loyalty);
        self.velocity = Vec3::new(
            self.velocity.x * 0.95 + v.x / len * accel,
            self.velocity.y * 0.95 + v.y / len * accel,
            self.velocity.z * 0.95 + v.z / len * accel,
        );
    }
    /// `ThrownTrident.tick` on a server's client: it flies on by itself
    /// between the server's updates (`AbstractArrow.tick`: gravity and drag,
    /// a block holds it), and Loyalty pulls it back to its owner; only the
    /// server decides what it hits.
    pub(super) fn remote_tick(&mut self, w: &impl ProjectileWorld, owner_eye: Option<Vec3>) {
        self.previous = self.position;
        // `Projectile.tick`'s checkLeftOwner, kept simple: an owned trident
        // has left its owner once it ticks; a stuck trident has not flown yet.
        if !self.left_owner && (self.owner != 0 || self.owner_uuid.is_some()) {
            self.left_owner = true;
        }
        if !self.in_ground || self.no_physics {
            self.has_been_shot = true;
        }
        self.shake = self.shake.saturating_sub(1);
        if self.in_ground_time > 4 {
            self.dealt_damage = true;
        }
        if self.loyalty > 0
            && (self.dealt_damage || self.no_physics)
            && let Some(eye) = owner_eye
        {
            self.no_physics = true;
            self.in_ground = false;
            self.loyalty_pull(eye);
        }
        if self.in_ground && !self.no_physics {
            self.in_ground_time += 1;
            return;
        }
        self.in_ground_time = 0;
        let m = self.velocity;
        let (x, z) = if self.no_physics {
            (-m.x, -m.z)
        } else {
            (m.x, m.z)
        };
        // AbstractArrow.tick: `(float) (Mth.atan2(..) * 57.2957763671875)`, then `lerpRotation`.
        let (y_rot, x_rot) = (
            trig::atan2_degrees(x, z),
            trig::atan2_degrees(m.y, m.horizontal_distance()),
        );
        self.pitch = lerp_rotation(self.pitch, x_rot);
        self.yaw = lerp_rotation(self.yaw, y_rot);
        let to = self.position.add_vector(m);
        if !self.no_physics
            && let Some((at, _, _)) = w.clip(self.position, to)
        {
            // AbstractArrow.onHitBlock's back-off, as the server's tick does it.
            self.position = back_off(at, m);
            self.velocity = Vec3::ZERO;
            self.in_ground = true;
            self.shake = 7;
            return;
        }
        self.position = to;
        // A trident's water inertia (0.99) equals the air drag.
        self.velocity = self.velocity.scale(0.99);
        if !self.no_physics && !self.no_gravity {
            self.velocity.y -= 0.05;
        }
    }
}
const HALF: f64 = 0.25;
/// `Breeze.PROJECTILE_DEFLECTION`: `ProjectileDeflection.REVERSE` at power
/// `(1, 1, 1)`. Each axis is multiplied by `-0.5`, and the yaw turns by
/// `170 + nextFloat * 20`.
fn breeze_deflect(velocity: Vec3, yaw: f32, jitter: f32) -> (Vec3, f32) {
    (
        Vec3::new(velocity.x * -0.5, velocity.y * -0.5, velocity.z * -0.5),
        yaw + 170.0 + jitter * 20.0,
    )
}
/// The entry distance of a segment into a box, if it crosses it.
impl Game<'_> {
    /// The trident stack's maximum damage component, else its item's default.
    pub(super) fn trident_max_damage(&self, stack: &ItemStack) -> u32 {
        stack
            .data()
            .and_then(|data| match data.other("minecraft:max_damage") {
                Some(horizon_world::nbt::Tag::Int(value)) => u32::try_from(*value).ok(),
                _ => None,
            })
            .unwrap_or_else(|| self.items().get(&stack.item).map_or(250, |i| i.max_damage))
    }
    /// `TridentItem.use`: start the throw unless one more use would break it.
    /// Returns false for `InteractionResult.FAIL` (about to break, or Riptide
    /// while dry) so callers neither dip the hand nor consume the click.
    pub(super) fn use_trident(&mut self, stack: &ItemStack) -> bool {
        if &*stack.item != "minecraft:trident" {
            return false;
        }
        let max = self.trident_max_damage(stack);
        let riptide = stack.enchantment_level("minecraft:riptide") > 0;
        if stack.damage >= max.saturating_sub(1) || (riptide && !self.in_water_or_rain()) {
            return false;
        }
        self.start_using_item();
        true
    }
    fn in_water_or_rain(&mut self) -> bool {
        let Some(p) = &self.player else { return false };
        let (x, y, z) = (
            p.position.x.floor() as i32,
            p.position.y.floor() as i32,
            p.position.z.floor() as i32,
        );
        let water = self.res.facts().get(self.world.block(x, y, z)).fluid
            == horizon_client::blocks::Fluid::Water;
        let (at, top) = (p.position, p.bounds().max_position().y);
        water || self.in_rain(at, top)
    }
    /// The `summon_entity` and `play_sound` effects of `channeling.json`: in a
    /// thunderstorm (`weather_check`) a spot that sees the sky (`can_see_sky`)
    /// gets a lightning bolt and the thunder sound.
    fn channel_lightning(&mut self, at: [f64; 3], guest: Option<u32>) {
        // Level.isThundering: the thunder level, in dimensions with weather.
        if !self.can_have_weather() || self.weather_levels(1.0).1 <= 0.9 {
            return;
        }
        // BlockAndLightGetter.canSeeSky: full sky light.
        let (x, y, z) = (
            at[0].floor() as i32,
            at[1].floor() as i32,
            at[2].floor() as i32,
        );
        if self.world.light(x, y, z) >> 4 != 15 {
            return;
        }
        if !self.lightning_strike_allowed(self.lan_acting_uuid, [x, y, z], "trident") {
            return;
        }
        self.spawn_bolt(at, false);
        // The summon effect's owner is the thrower: LightningBolt.setCause.
        if let Some(bolt) = self.bolts.last_mut() {
            bolt.cause = Some(guest);
        }
        self.audio
            .play("minecraft:item.trident.thunder", Some(at), 5.0, 1.0);
    }
    /// `minecraft:hit_block` of Channeling (`AbstractArrow.hitBlockEnchantmentEffects`):
    /// the block the trident's path first hits, if it is a lightning rod, with
    /// the hit location clamped into the block (`BlockPos.clampLocationWithin`).
    fn channel_rod_hit(&mut self, from: Vec3, velocity: Vec3, guest: Option<u32>) {
        let to = Vec3::new(
            from.x + velocity.x,
            from.y + velocity.y,
            from.z + velocity.z,
        );
        let mut scene = SceneCollisions {
            world: &self.world,
            binding: self.collision,
            subject: None,
        };
        // ClipContext.Block.COLLIDER with Fluid.NONE.
        let hit = traverse_blocks(from, to, 1024, |p: BlockPos| {
            let state = self.world.block(p.x, p.y, p.z);
            if self.res.facts().is_air(state) {
                return None;
            }
            let shape = self
                .collision
                .collision_shape(&mut scene, state, [p.x, p.y, p.z])
                .ok()?;
            shape.clip(from, to, p)
        });
        let Some(hit) = hit.ok().flatten() else {
            return;
        };
        let state = self.world.block(hit.block.x, hit.block.y, hit.block.z);
        if !self.res.facts().get(state).name.ends_with("lightning_rod") {
            return;
        }
        let edge = f64::from(1.0e-5f32);
        let clamp =
            |v: f64, origin: i32| v.clamp(f64::from(origin) + edge, f64::from(origin) + 1.0 - edge);
        self.channel_lightning(
            [
                clamp(hit.location.x, hit.block.x),
                clamp(hit.location.y, hit.block.y),
                clamp(hit.location.z, hit.block.z),
            ],
            guest,
        );
    }
    /// `TridentItem.releaseUsing`.
    pub(super) fn release_trident(&mut self, ticks: u32) {
        if ticks < 10 {
            return;
        }
        let Some(stack) = self.held().cloned() else {
            return;
        };
        let Some(eye) = self.eye_position() else {
            return;
        };
        let riptide = stack.enchantment_level("minecraft:riptide");
        // `releaseUsing` checks the wet/passenger conditions, then nextDamageWillBreak again.
        if riptide > 0 && (!self.in_water_or_rain() || self.riding.is_some()) {
            return;
        }
        if stack.damage >= self.trident_max_damage(&stack).saturating_sub(1) {
            return;
        }
        if riptide > 0 {
            // `hurtWithoutBreaking` and the sound belong to the server; a server's
            // client only launches.
            let server_client = self.remote.is_some();
            if !server_client {
                self.hurt_held_without_breaking(1);
            }
            // trident_spin_attack_strength: 1.5 + 0.75 per level above the first.
            let strength = 1.5 + 0.75 * (riptide as f32 - 1.0);
            let d = riptide_push(self.yaw, self.pitch, strength);
            if let Some(p) = self.player.as_mut() {
                p.velocity = Vec3::new(
                    p.velocity.x + d[0],
                    p.velocity.y + d[1],
                    p.velocity.z + d[2],
                );
                // Player.startAutoSpinAttack(20, 8, stack).
                p.auto_spin_attack_ticks = 20;
                p.auto_spin_attack_dmg = 8.0;
                p.auto_spin_attack_item = Some(stack.clone());
            }
            // `player.move(SELF, (0, 1.1999999, 0))` when on the ground: the lift
            // stops at a ceiling.
            let lift = self
                .player
                .as_ref()
                .filter(|p| p.ground.on_ground)
                .map(|p| p.bounds());
            if let Some(bounds) = lift {
                let mut scene = SceneCollisions {
                    world: &self.world,
                    binding: self.collision,
                    subject: None,
                };
                let up = Vec3::new(0.0, f64::from(1.1999999f32), 0.0);
                let moved = scene.resolve(bounds, up, 0.0, true).unwrap_or(Vec3::ZERO);
                if let Some(p) = self.player.as_mut() {
                    p.position.y += moved.y;
                }
            }
            if !server_client {
                let sound = format!("minecraft:item.trident.riptide_{}", riptide.min(3));
                self.play_player_bound_sound(&sound, 7, 1.0, 1.0, false);
                if let (Some(player), Some(name)) =
                    (self.lan_acting_uuid, self.lan_acting_name.clone())
                {
                    self.native_player_riptide(player, &name);
                }
            }
            return;
        }
        // The server throws the trident.
        if self.remote.is_some() {
            return;
        }
        // hurtWithoutBreaking (Unbreaking applies), then the thrown copy.
        self.hurt_held_without_breaking(1);
        let thrown = self.held().cloned().unwrap_or(stack);
        if !self.creative {
            *self.held_mut() = None;
        }
        let owner_uuid = self.acting_player_uuid();
        let weapon = thrown.clone();
        let start = Vec3::new(eye[0], eye[1] - 0.1, eye[2]);
        let mut projectile = horizon_client::projectiles::Projectile::new(
            horizon_client::projectiles::ProjectileKind::Snowball,
            start,
            Some(Who::Player),
        );
        let (v, on_ground) = self.player.as_ref().map_or((Vec3::ZERO, true), |p| {
            (self.known_player_movement(), p.ground.on_ground)
        });
        projectile.shoot_from_rotation(
            &mut self.world.random,
            self.pitch,
            self.yaw,
            0.0,
            2.5,
            1.0,
            v,
            on_ground,
        );
        let id = self.take_entity_id();
        self.tridents.push(ThrownTrident {
            join: Default::default(),
            id,
            loyalty: thrown.enchantment_level("minecraft:loyalty"),
            stack: thrown,
            position: start,
            previous: start,
            velocity: projectile.velocity,
            yaw: projectile.yaw,
            pitch: projectile.pitch,
            in_ground: false,
            in_ground_time: 0,
            life: 0,
            shake: 0,
            dealt_damage: false,
            no_physics: false,
            returning: 0,
            pickup: if self.creative {
                Pickup::CreativeOnly
            } else {
                Pickup::Allowed
            },
            no_gravity: false,
            fire_ticks: 0,
            was_touching_water: false,
            random: horizon_core::random::LegacyRandom::new(i64::from(id)),
            owner: 0,
            guest: self.lan_acting,
            deflected_by: None,
            owner_uuid: Some(owner_uuid),
            damage: 2.0,
            critical: false,
            pierce_level: 0,
            weapon: Some(weapon),
            sound_event: "minecraft:item.trident.hit_ground".to_string(),
            has_been_shot: false,
            left_owner: false,
            log_finished: false,
        });
        self.player_projectile_shot();
        self.audio.play_bound(
            "minecraft:item.trident.throw",
            7,
            1.0,
            1.0,
            horizon_client::sound_engine::SoundEntity::new(id, [start.x, start.y, start.z], false),
            None,
        );
    }
    /// The thrower's `PLAYER_HURT_ENTITY` for a trident hit: run as the
    /// guest that threw it, and not at all once they have left.
    fn thrower_hit(
        &mut self,
        guest: Option<u32>,
        victim: &horizon_client::advancements::EntityView,
        direct: horizon_client::advancements::EntityView,
        damage: f32,
    ) {
        let Some(conn) = guest.filter(|c| self.lan_acting != Some(*c)) else {
            self.player_hit(victim, "minecraft:trident", Some(direct), damage);
            return;
        };
        let Some(mut host) = self.lan.take() else {
            return;
        };
        self.as_guest(&mut host, conn, |g| {
            g.player_hit(victim, "minecraft:trident", Some(direct), damage)
        });
        self.lan = Some(host);
    }
    /// The players tridents fly back to or land at: this game's player and the
    /// guests in this level. A server has no player of its own, so its
    /// tridents belong to guests.
    fn trident_catchers(&self) -> Vec<Catcher> {
        let mut out = Vec::new();
        if let Some(eye) = self.eye_position() {
            let feet = self.player.as_ref().map_or(Vec3::ZERO, |p| p.position);
            out.push(Catcher {
                guest: None,
                id: 0,
                feet,
                eye: Vec3::new(eye[0], eye[1], eye[2]),
                touches: true,
            });
        }
        if let Some(host) = self.lan.as_ref() {
            for g in host.hub.guests.iter().filter(|g| host.hub.here(g)) {
                let [x, y, z] = g.position;
                out.push(Catcher {
                    guest: Some(g.conn),
                    id: g.entity_id,
                    feet: Vec3::new(x, y, z),
                    eye: Vec3::new(x, y + g.eye_height(), z),
                    touches: !g.dead && !g.spectator(),
                });
            }
        }
        out
    }
    /// `AbstractArrow.playerTouch` for a trident that has landed or is
    /// returning: the player takes the item (a creative thrower's trident is
    /// only removed) and the rest that does not fit drops at their feet.
    /// False when it could not be given.
    fn trident_taken(&mut self, t: &ThrownTrident, by: &Catcher) -> bool {
        if t.pickup == Pickup::Disallowed {
            return false;
        }
        if t.pickup == Pickup::Allowed {
            let rest = match by.guest {
                None => self.give(t.stack.clone()),
                Some(conn) => {
                    let Some(mut host) = self.lan.take() else {
                        return false;
                    };
                    let rest = self.as_guest(&mut host, conn, |g| g.give(t.stack.clone()));
                    self.lan = Some(host);
                    let Some(rest) = rest else {
                        return false;
                    };
                    rest
                }
            };
            if let Some(rest) = rest {
                self.spawn_item(rest, [by.feet.x, by.feet.y, by.feet.z], [0.0; 3], 0);
            }
        }
        // Player.take, for a creative thrower's trident too: the clients near
        // play the pickup sound and fly the trident to its collector.
        if by.guest.is_some()
            && let Some(host) = self.lan.as_ref()
        {
            let at = [t.position.x, t.position.y, t.position.z];
            host.hub.take_item(t.id as i32, by.id, 1, at);
        }
        if by.guest.is_none() {
            let pitch = ((self.world.random.next_float() - self.world.random.next_float()) * 0.7
                + 1.0)
                * 2.0;
            self.audio.play(
                "minecraft:entity.item.pickup",
                Some([by.feet.x, by.feet.y, by.feet.z]),
                0.2,
                pitch,
            );
        }
        true
    }
    /// Apply the environment before impact callbacks can change the world.
    fn trident_block_effects(&mut self, t: &mut ThrownTrident, from: Vec3, to: Vec3) {
        let extinguished = {
            let rain = self.arrow_rain();
            // Block-contact hooks are already delivered by the game's inside pass.
            let (ticks, extinguished) =
                self.arrow_scene(&rain)
                    .apply_block_effects(from, to, t.fire_ticks, |_, _, _| {});
            t.fire_ticks = ticks;
            extinguished
        };
        if extinguished {
            let pitch = 1.6 + (t.random.next_float() - t.random.next_float()) * 0.4;
            self.audio.play(
                "minecraft:entity.generic.extinguish_fire",
                Some([to.x, to.y, to.z]),
                0.7,
                pitch,
            );
        }
    }
    /// Whether a trident's movement this tick could hit `target` (its box
    /// inflated by the 0.3-block margin), using the same block clip as its
    /// tick.
    pub(super) fn trident_could_hit_bounds(&self, t: &ThrownTrident, target: Aabb) -> bool {
        if t.in_ground || t.no_physics || t.dealt_damage {
            return false;
        }
        let from = t.position;
        let flight = t.velocity;
        let clip = clip_block_hit(&self.world, self.res.facts(), self.collision, from, flight);
        let end = clip.map_or(from.add_vector(flight), |(at, _, _)| at);
        let border = horizon_client::projectiles::border_stop(from, end, self.border.bounds());
        let stop = border.map_or(end, |b| b.at);
        target
            .inflate(Vec3::new(0.3, 0.3, 0.3))
            .clip(from, stop)
            .is_some()
    }
    /// A trident's tick waits for an earlier exploding primed TNT that reaches
    /// it, or an earlier mob it could hit: both tick in join order before it.
    fn trident_waits_for_earlier(&self, t: &ThrownTrident) -> bool {
        for tnt in &self.tnts {
            if tnt.fuse > 1 || !self.ordered.pending_before(tnt.join, t.join) {
                continue;
            }
            let center = [
                tnt.position.x,
                tnt.position.y + super::tnt::PrimedTnt::SIZE * 0.0625,
                tnt.position.z,
            ];
            let diameter = f64::from(tnt.power * 2.0);
            if super::explosion::blast_reaches(
                center,
                diameter,
                [t.position.x, t.position.y, t.position.z],
            ) {
                return true;
            }
        }
        if t.in_ground || t.no_physics || t.dealt_damage {
            return false;
        }
        for m in &self.mobs {
            if !m.alive() || m.removed || m.join >= t.join {
                continue;
            }
            let bounds = m.bounds().expand_towards(m.velocity);
            if self.trident_could_hit_bounds(t, bounds) {
                return true;
            }
        }
        false
    }
    pub(super) fn tick_tridents(&mut self) {
        if self.tridents.is_empty() {
            return;
        }
        let mut deferred = Vec::new();
        self.tick_trident_pass(None, Some(&mut deferred));
        self.ordered.deferred_tridents = deferred;
    }
    /// Tridents that waited for an earlier mob or TNT (`tick_tridents`): ticked
    /// after the mobs and the ordered orbs/TNT/falling blocks that joined
    /// before them.
    pub(super) fn tick_deferred_tridents(&mut self) {
        let joins = std::mem::take(&mut self.ordered.deferred_tridents);
        if joins.is_empty() {
            return;
        }
        let only: horizon_client::fast_hash::FxHashSet<horizon_client::join_seq::JoinSeq> =
            joins.into_iter().collect();
        self.tick_trident_pass(Some(&only), None);
    }
    fn tick_trident_pass(
        &mut self,
        only: Option<&horizon_client::fast_hash::FxHashSet<horizon_client::join_seq::JoinSeq>>,
        mut defer: Option<&mut Vec<horizon_client::join_seq::JoinSeq>>,
    ) {
        if self.tridents.is_empty() {
            return;
        }
        let catchers = self.trident_catchers();
        let mut i = 0;
        while i < self.tridents.len() {
            if let Some(only) = only {
                if !only.contains(&self.tridents[i].join) {
                    i += 1;
                    continue;
                }
            } else if let Some(deferred) = defer.as_deref_mut()
                && self.trident_waits_for_earlier(&self.tridents[i])
            {
                deferred.push(self.tridents[i].join);
                i += 1;
                continue;
            }
            let mut t = self.tridents.remove(i);
            t.previous = t.position;
            // Carpet's `projectiles` logger logs a flying trident at the tick
            // HEAD; an embedded trident or one that already hit has finished
            // (Carpet's helper stays null) and stays finished.
            if t.in_ground || t.log_finished {
                t.log_finished = true;
                super::server_mods::loggers::projectile_finish(t.id);
            } else {
                super::server_mods::loggers::projectile_tick(
                    t.id,
                    [t.position.x, t.position.y, t.position.z],
                    [t.velocity.x, t.velocity.y, t.velocity.z],
                );
            }
            // `Projectile.tick`'s checkLeftOwner: an owned trident that ticks
            // has left its owner.
            if !t.left_owner && (t.owner != 0 || t.owner_uuid.is_some() || t.guest.is_some()) {
                t.left_owner = true;
            }
            // AbstractArrow.tick: `if (shakeTime > 0) --shakeTime;`.
            t.shake = t.shake.saturating_sub(1);
            if t.in_ground_time > 4 {
                t.dealt_damage = true;
            }
            // ThrownTrident.tick: Loyalty needs its owner, who is in this level.
            let owner_eye = catchers.iter().find(|c| c.guest == t.guest).map(|c| c.eye);
            if t.loyalty > 0
                && (t.dealt_damage || t.no_physics)
                && let Some(owner_eye) = owner_eye
            {
                t.no_physics = true;
                t.in_ground = false;
                t.loyalty_pull(owner_eye);
                if t.returning == 0 {
                    self.audio.play(
                        "minecraft:item.trident.return",
                        Some([t.position.x, t.position.y, t.position.z]),
                        10.0,
                        1.0,
                    );
                }
                t.returning += 1;
            }
            // AbstractArrow clears cached water/rain before its stuck branch.
            let in_rain = {
                let rain = self.arrow_rain();
                self.arrow_scene(&rain).in_rain(t.position)
            };
            if t.was_touching_water || in_rain {
                t.fire_ticks = t.fire_ticks.min(0);
            }
            let stuck_tick = t.in_ground && !t.no_physics;
            // Projectile.tick: a trident that flew this tick (`AbstractArrow`
            // returns before it while stuck) has been shot.
            if !stuck_tick {
                t.has_been_shot = true;
            }
            if t.in_ground {
                if t.tick_despawn() {
                    // `discard()`: gone for everything after, so no block
                    // effects (`isAlive`) and no pickup this tick.
                    super::server_mods::loggers::projectile_finish(t.id);
                    continue;
                }
                t.in_ground_time += 1;
                if !t.no_physics {
                    let at = t.position;
                    self.trident_block_effects(&mut t, at, at);
                }
            } else if t.no_physics {
                t.position = Vec3::new(
                    t.position.x + t.velocity.x,
                    t.position.y + t.velocity.y,
                    t.position.z + t.velocity.z,
                );
            } else {
                // `AbstractArrow.move`: the movement is clipped first
                // (`clipIncludingBorder`), and the entity search runs only
                // to where that clip stops, so a mob past a block face or
                // past the world border is not hit: the border branch of
                // `hitTargetOrDeflectSelf` below then runs instead.
                let from = t.position;
                let flight = t.velocity;
                let clip =
                    clip_block_hit(&self.world, self.res.facts(), self.collision, from, flight);
                let end = clip.map_or(from.add_vector(flight), |(at, _, _)| at);
                let border =
                    horizon_client::projectiles::border_stop(from, end, self.border.bounds());
                // The clipped segment the entity search runs along: from to
                // where the clip stops (the block face, or the border's
                // clamped stop point, which for a diagonal flight is not on
                // the flight ray — projecting it onto the ray would reach
                // past the border crossing).
                let stop = border.map_or(end, |b| b.at);
                let end_point = Vec3::new(stop.x, stop.y, stop.z);
                // Mobs on the path, then blocks.
                let mut hit_mob: Option<(u32, Vec3)> = None;
                // ProjectileUtil.getEntityHitResult: the boxes are grown by
                // the fixed 0.3-block margin in 1.21.5.
                let grow = Vec3::new(0.3, 0.3, 0.3);
                if !t.dealt_damage {
                    for m in self.mobs.iter().filter(|m| m.alive()) {
                        if let Some(at) = m.bounds().inflate(grow).clip(from, end_point) {
                            let d = from.distance_squared(at);
                            let better =
                                hit_mob.is_none_or(|(_, best)| d < from.distance_squared(best));
                            if better {
                                hit_mob = Some((m.id, at));
                            }
                        }
                    }
                }
                // Boats and minecarts are pickable too (`VehicleEntity.isPickable`).
                if !t.dealt_damage {
                    for (who, b) in self.vehicle_targets() {
                        if let Who::Mob(id) = who
                            && let Some(at) = b.inflate(grow).clip(from, end_point)
                        {
                            let d = from.distance_squared(at);
                            let better =
                                hit_mob.is_none_or(|(_, best)| d < from.distance_squared(best));
                            if better {
                                hit_mob = Some((id, at));
                            }
                        }
                    }
                }
                // ProjectileImpactEvent for the mob hit: a canceled one does
                // nothing, and the trident stays where it would have hit.
                let hit_at = hit_mob;
                let canceled_mob = hit_at.is_some_and(|(id, at)| {
                    self.trident_block_effects(&mut t, from, at);
                    self.native_trident_impact(t.id, t.guest, Some(id), [0; 3], [0; 3], at)
                });
                if canceled_mob {
                    // No damage, sound or deflection: it flies on.
                } else if let Some((id, at)) = hit_at {
                    // The trident stops where it met the box.
                    t.position = at;
                    // `Breeze.deflection`: a trident is not a wind charge, so
                    // `PROJECTILE_DEFLECTION` turns it around. `onHit` does not
                    // run, so the breeze takes no damage and Channeling never fires.
                    let breeze = self
                        .mobs
                        .iter()
                        .find(|m| m.id == id && m.alive() && m.species() == Species::Breeze);
                    if let Some(breeze) = breeze {
                        if t.deflected_by != Some(id) {
                            let sound_at =
                                [breeze.position.x, breeze.position.y, breeze.position.z];
                            self.audio.play(
                                "minecraft:entity.breeze.deflect",
                                Some(sound_at),
                                1.0,
                                1.0,
                            );
                            let jitter = t.random.next_float();
                            let (velocity, yaw) = breeze_deflect(t.velocity, t.yaw, jitter);
                            t.velocity = velocity;
                            t.yaw = yaw;
                            t.deflected_by = Some(id);
                        }
                    } else {
                        // Carpet's `AbstractArrowMixin` finishes the trajectory
                        // when `onHitEntity` returns, so logging stops after the
                        // first entity hit (`onHit` still runs below).
                        t.log_finished = true;
                        super::server_mods::loggers::projectile_finish(t.id);
                        // ThrownTrident.getDamage: `EnchantmentHelper.modifyDamage` on 8
                        // (impaling hits `#sensitive_to_impaling`, the aquatic tag).
                        let victim = self
                            .mobs
                            .iter()
                            .find(|m| m.id == id)
                            .map(|m| m.kind.id.clone())
                            .or_else(|| {
                                self.boats
                                    .iter()
                                    .find(|b| b.id == id)
                                    .map(|b| b.entity_type())
                            })
                            .or_else(|| {
                                self.carts
                                    .iter()
                                    .find(|c| c.id == id)
                                    .map(|c| c.kind.id().to_owned())
                            });
                        let ctx = EffectContext {
                            this: victim.as_deref(),
                            attacker: Some("minecraft:player"),
                            direct_attacker: Some("minecraft:trident"),
                            is_direct: true,
                            damage_type: Some("minecraft:trident"),
                            items: Some(world_items!(self)),
                            ..Default::default()
                        };
                        let damage = world_stations!(self).enchantments.modify_value(
                            Some(&t.stack),
                            "minecraft:damage",
                            &ctx,
                            &mut self.world.random,
                            8.0,
                        );
                        t.dealt_damage = true;
                        let mut hurt_at = None;
                        let aim = self.attacker_aim(Some(Who::Player));
                        if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                            let from = Some([t.position.x, t.position.y, t.position.z]);
                            let hurt = m.damage_projectile(
                                damage,
                                Damage {
                                    kind: DamageKind::Arrow,
                                    attacker: Some(Who::Player),
                                    from,
                                    attacker_species: None,
                                },
                                aim,
                                [t.velocity.x, t.velocity.z],
                            );
                            if hurt {
                                hurt_at = Some([m.position.x, m.position.y, m.position.z]);
                            }
                        }
                        // ThrownTrident.onHitEntity on a boat or minecart:
                        // VehicleEntity.hurtServer takes the damage.
                        let creative = t.guest.is_none() && self.creative;
                        if let Some(i) = self.boats.iter().position(|b| b.id == id) {
                            self.hurt_boat(i, damage, creative);
                        } else if let Some(i) = self.carts.iter().position(|c| c.id == id) {
                            self.hurt_cart(i, damage, creative, false);
                        }
                        // `minecraft:post_attack` of Channeling, on the victim.
                        if let Some(at) = hurt_at
                            && t.stack.enchantment_level("minecraft:channeling") > 0
                        {
                            self.channel_lightning(at, t.guest);
                        }
                        if hurt_at.is_some()
                            && let Some(m) = self.mobs.iter().find(|m| m.id == id)
                        {
                            // LivingEntity.hurtServer: PLAYER_HURT_ENTITY.
                            let victim = self.mob_entity(m);
                            let direct = horizon_client::advancements::EntityView {
                                kind: "minecraft:trident".into(),
                                position: [t.position.x, t.position.y, t.position.z],
                                ..Default::default()
                            };
                            self.thrower_hit(t.guest, &victim, direct, damage);
                        }
                        // Projectile.onHit: the landing is heard, at the hit.
                        self.projectile_event(
                            "minecraft:projectile_land",
                            Some(Who::Player),
                            [t.position.x, t.position.y, t.position.z],
                        );
                        self.audio.play(
                            "minecraft:item.trident.hit",
                            Some([t.position.x, t.position.y, t.position.z]),
                            1.0,
                            1.0,
                        );
                        // ProjectileDeflection.REVERSE (half, reversed) scaled by
                        // (0.02, 0.2, 0.02).
                        t.velocity = Vec3::new(
                            t.velocity.x * (-0.02 * 0.5),
                            t.velocity.y * (-0.2 * 0.5),
                            t.velocity.z * (-0.02 * 0.5),
                        );
                    }
                } else {
                    // AbstractArrow.tick: the movement clip above
                    // (`clipIncludingBorder`, which stops a ray that would
                    // leave the world border on it instead), then
                    // `AbstractArrow.onHitBlock` on a hit. Block effects
                    // reach the clip location before onHitBlock backs off.
                    let fire_to = border.map_or(end, |b| b.at);
                    self.trident_block_effects(&mut t, from, fire_to);
                    // `hitTargetOrDeflectSelf` on the border: REVERSE at 0.2,
                    // no `onHit`, so no impact hook, sound or sticking.
                    let clip = if let Some(stop) = border {
                        t.position = stop.at;
                        let (velocity, rotation) =
                            horizon_client::projectiles::border_bounce(t.velocity, &mut t.random);
                        t.velocity = velocity;
                        t.yaw += rotation;
                        None
                    } else {
                        clip
                    };
                    // ProjectileImpactEvent for the block hit: a canceled one
                    // doesn't stick the trident, which stays where it would
                    // have hit, still flying.
                    // The hook's `at` is the clip's hit location, before the back-off.
                    let canceled_block = clip.is_some_and(|(at, block, face)| {
                        self.native_trident_impact(
                            t.id,
                            t.guest,
                            None,
                            [block.x, block.y, block.z],
                            face,
                            at,
                        )
                    });
                    let clip = clip.map(|(at, block, face)| (back_off(at, flight), block, face));
                    if canceled_block && let Some((stop, _, _)) = clip {
                        t.position = stop;
                    } else if let Some((stop, block, _)) = clip {
                        // Projectile.onHit on a block: PROJECTILE_LAND at the
                        // block's centre.
                        self.projectile_event(
                            "minecraft:projectile_land",
                            Some(Who::Player),
                            [
                                f64::from(block.x) + 0.5,
                                f64::from(block.y) + 0.5,
                                f64::from(block.z) + 0.5,
                            ],
                        );
                        if t.stack.enchantment_level("minecraft:channeling") > 0 {
                            self.channel_rod_hit(from, flight, t.guest);
                        }
                        // 0.05 back along signum(movement), stopped, stuck, shaking.
                        t.position = stop;
                        t.velocity = Vec3::ZERO;
                        t.in_ground = true;
                        t.shake = 7;
                        t.log_finished = true;
                        super::server_mods::loggers::projectile_finish(t.id);
                        self.audio.play(
                            &t.sound_event,
                            Some([stop.x, stop.y, stop.z]),
                            1.0,
                            1.0,
                        );
                    } else if border.is_none() {
                        // A MISS moves the whole segment.
                        t.position =
                            Vec3::new(from.x + flight.x, from.y + flight.y, from.z + flight.z);
                    }
                }
                if !t.in_ground {
                    // A trident's water inertia (0.99) equals the air drag, a float in
                    // vanilla (`AbstractArrow.tick`); gravity 0.05.
                    let drag = f64::from(0.99f32);
                    let gravity = if t.no_gravity { 0.0 } else { 0.05 };
                    t.velocity = Vec3::new(
                        t.velocity.x * drag,
                        t.velocity.y * drag - gravity,
                        t.velocity.z * drag,
                    );
                    let (y_rot, x_rot) = (
                        trig::atan2_degrees(t.velocity.x, t.velocity.z),
                        trig::atan2_degrees(t.velocity.y, t.velocity.horizontal_distance()),
                    );
                    t.pitch = lerp_rotation(t.pitch, x_rot);
                    t.yaw = lerp_rotation(t.yaw, y_rot);
                }
            }
            if !t.no_physics {
                let half = 0.25;
                let bounds = Aabb::new(
                    t.position.add_vector(Vec3::new(-half, 0.0, -half)),
                    t.position.add_vector(Vec3::new(half, 0.5, half)),
                );
                self.entity_powder_snow_particles(
                    t.previous, t.position, bounds, t.velocity, false,
                );
            }
            // The stuck branch returns before Entity.baseTick. A flight that
            // just hit a block still reaches it, as does a noPhysics return.
            if !stuck_tick {
                let rain = self.arrow_rain();
                t.was_touching_water = self.arrow_scene(&rain).in_water(t.position);
                if t.fire_ticks > 0 {
                    t.fire_ticks -= 1;
                }
            }
            // playerTouch: stuck or returning tridents go back to a player.
            // ThrownTrident.playerTouch: only its owner takes it, or anyone
            // once the owner is not in this level (`getOwner() == null`), and
            // not while `AbstractArrow.shakeTime` still runs.
            if (t.in_ground || t.no_physics) && t.shake == 0 {
                let near = |c: &&Catcher| {
                    c.touches
                        && (owner_eye.is_none() || c.guest == t.guest)
                        && (t.position.x - c.feet.x).abs() < 1.0
                        && (t.position.z - c.feet.z).abs() < 1.0
                        && t.position.y > c.feet.y - 1.0
                        && t.position.y < c.feet.y + 2.5
                };
                if let Some(by) = catchers.iter().find(near)
                    && self.trident_taken(&t, by)
                {
                    super::server_mods::loggers::projectile_finish(t.id);
                    continue;
                }
            }
            self.tridents.insert(i, t);
            i += 1;
        }
    }
    /// ThrownTridentRenderer.
    pub(super) fn trident_geometry(&self, camera: glam::DVec3, alpha: f64, out: &mut Vec<Vertex>) {
        let Some(model) = &self.trident_model else {
            return;
        };
        let Some(uv) = self
            .gui
            .atlas
            .sprites
            .get("entity/trident/trident")
            .map(|r| [r.u0, r.v0, r.u1, r.v1])
        else {
            return;
        };
        // The texture's OptiFine emissive overlay, drawn again full bright.
        let glow = self
            .res
            .mob_data()
            .emissive
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .overlay("entity/trident/trident")
            .and_then(|e| self.gui.atlas.sprites.get(e))
            .map(|r| [r.u0, r.v0, r.u1, r.v1]);
        // AbstractArrow.shouldRenderAtSqrDistance: ten times the default.
        let range = 10.0
            * super::entity_culling::default_range(
                glam::DVec3::splat(2.0 * HALF),
                self.view_scale(),
            );
        let live = self
            .tridents
            .iter()
            .filter(|t| {
                // EntityRenderer.shouldRender; ThrownTridentRenderer grows the box by 1.5.
                self.standing_entity_in_view(
                    camera,
                    super::entity_culling::at(t.previous),
                    super::entity_culling::at(t.position),
                    alpha,
                    2.0 * HALF,
                    2.0 * HALF,
                    range,
                    1.5,
                )
            })
            .map(|t| {
                let at = [
                    t.previous.x + (t.position.x - t.previous.x) * alpha,
                    t.previous.y + (t.position.y - t.previous.y) * alpha,
                    t.previous.z + (t.position.z - t.previous.z) * alpha,
                ];
                (t, at)
            });
        // ItemPickupParticle: a picked-up trident flying to its collector,
        // drawn with the render state extracted at partial tick 1.
        let taken = self.pickups.live.iter().filter_map(|p| match &p.taken {
            super::pickups::Taken::Trident(t) => Some((&**t, super::pickups::position(p, alpha))),
            _ => None,
        });
        for (t, at) in live.chain(taken) {
            let p = glam::DVec3::from_array(at) - camera;
            let base = glam::Mat4::from_translation(p.as_vec3())
                * glam::Mat4::from_rotation_y((t.yaw - 90.0).to_radians())
                * glam::Mat4::from_rotation_z((t.pitch + 90.0).to_radians());
            let l = self.world.light(
                t.position.x.floor() as i32,
                t.position.y.floor() as i32,
                t.position.z.floor() as i32,
            );
            if t.fire_ticks > 0 {
                // The flames face the camera, turned round in the front view.
                let fire_yaw =
                    if self.camera_type == super::perspective::CameraType::ThirdPersonFront {
                        self.yaw + 180.0
                    } else {
                        self.yaw
                    };
                horizon_client::fire_render::flames(
                    at,
                    0.5,
                    0.5,
                    camera,
                    fire_yaw,
                    &self.gui.atlas.sprites,
                    l,
                    out,
                );
            }
            let packed = (u32::from(l >> 4) * 16) | ((u32::from(l & 15) * 16) << 8);
            let poses = Poses::new(model);
            horizon_client::mobs::render::draw(
                model,
                base,
                &poses,
                uv,
                0xFFFF_FFFF,
                packed,
                0,
                out,
            );
            if let Some(glow) = glow {
                let full = horizon_client::mobs::render::FULL_BRIGHT;
                horizon_client::mobs::render::draw(
                    model,
                    base,
                    &poses,
                    glow,
                    0xFFFF_FFFF,
                    full,
                    0,
                    out,
                );
            }
        }
    }
}
horizon_client::impl_joined!(ThrownTrident);

#[cfg(test)]
mod tests {
    use super::breeze_deflect;
    use horizon_client::arrows::Pickup;
    use horizon_core::geometry::Vec3;
    /// `TridentItem.releaseUsing`'s riptide push, bit for bit as 1.21.5 computes it (float angles
    /// through `Mth`'s table, normalised by `Mth.sqrt` of the float sum of squares).
    #[test]
    fn the_riptide_push_matches_1_21_5_to_the_bit() {
        let expected: [([f32; 2], [u64; 3]); 4] = [
            (
                [12.5, 33.25],
                [0xbff344a540000000, 0xbfdf28e9c0000000, 0x3ffd6512a0000000],
            ),
            (
                [-47.0, 170.5],
                [0xbfd036ad00000000, 0x3ffa546ca0000000, 0xbff836c180000000],
            ),
            (
                [89.9, -123.0],
                [0x3f6c28e980000000, 0xc001fffe00000000, 0xbf62491060000000],
            ),
            (
                [0.0, 0.0],
                [0x8000000000000000, 0x8000000000000000, 0x4002000000000000],
            ),
        ];
        for ([pitch, yaw], bits) in expected {
            let got = super::riptide_push(yaw, pitch, 2.25).map(f64::to_bits);
            assert_eq!(got, bits, "pitch {pitch} yaw {yaw}");
        }
    }

    /// `/data merge entity` on a live trident reloads the saved arrow/trident
    /// fields (with Entity.load's Motion clamp) and keeps runtime counters.
    #[test]
    fn apply_nbt_reloads_a_live_trident_and_keeps_runtime_counters() {
        use horizon_client::entity_nbt::TridentNbt;

        let mut t = super::ThrownTrident::remote(7, Vec3::new(1.0, 2.0, 3.0), 0.0, 0.0);
        t.in_ground_time = 9;
        t.returning = 3;
        t.no_physics = true;
        t.was_touching_water = true;
        t.deflected_by = Some(4);
        let n = TridentNbt {
            position: Vec3::new(4.5, 70.0, -2.5),
            motion: Vec3::new(0.5, 50.0, -0.25),
            yaw: 30.0,
            pitch: -10.0,
            in_ground: true,
            life: 12,
            shake: 4,
            dealt_damage: true,
            pickup: Pickup::CreativeOnly,
            no_gravity: true,
            fire_ticks: 8,
            item: super::ItemStack::new("minecraft:trident", 1),
            owner: Some([1, 2, 3, 4]),
            damage: 9.5,
            critical: true,
            pierce_level: 2,
            weapon: Some(super::ItemStack::new("minecraft:trident", 1)),
            sound_event: "minecraft:custom.hit".into(),
            has_been_shot: true,
            left_owner: true,
        };
        t.apply_nbt(n);
        assert_eq!(t.position, Vec3::new(4.5, 70.0, -2.5));
        assert_eq!(t.previous, t.position);
        assert_eq!(t.velocity, Vec3::new(0.5, 0.0, -0.25));
        assert_eq!((t.yaw, t.pitch), (30.0, -10.0));
        assert_eq!((t.in_ground, t.life, t.shake), (true, 12, 4));
        assert!(t.dealt_damage && t.no_gravity && t.critical);
        assert!(t.has_been_shot && t.left_owner);
        assert_eq!(t.pickup, Pickup::CreativeOnly);
        assert_eq!(t.fire_ticks, 8);
        assert_eq!(t.owner_uuid, Some([1, 2, 3, 4]));
        assert_eq!((t.damage, t.pierce_level), (9.5, 2));
        assert_eq!(t.sound_event, "minecraft:custom.hit");
        assert_eq!(&*t.stack.item, "minecraft:trident");
        assert!(t.weapon.is_some());
        // Runtime-only counters and identity stay.
        assert_eq!(t.id, 7);
        assert_eq!(t.in_ground_time, 9);
        assert_eq!(t.returning, 3);
        assert!(t.no_physics && t.was_touching_water);
        assert_eq!(t.deflected_by, Some(4));
    }

    /// `AbstractArrow.tickDespawn` through `ThrownTrident.tickDespawn`: the tick
    /// that brings `life` to 1200 discards a stuck trident, one loaded past
    /// 1200 goes on its first count, and a Loyalty trident that can be picked
    /// up never counts.
    #[test]
    fn a_stuck_trident_is_discarded_when_life_reaches_1200() {
        let mut t = super::ThrownTrident::remote(1, Vec3::ZERO, 0.0, 0.0);
        t.life = 1198;
        assert!(!t.tick_despawn());
        assert_eq!(t.life, 1199);
        assert!(t.tick_despawn());
        assert_eq!(t.life, 1200);
        let mut loaded = super::ThrownTrident::remote(2, Vec3::ZERO, 0.0, 0.0);
        loaded.life = 5000;
        assert!(loaded.tick_despawn());
        // Loyalty only exempts a trident that can be picked up.
        let mut loyal = super::ThrownTrident::remote(3, Vec3::ZERO, 0.0, 0.0);
        (loyal.loyalty, loyal.pickup, loyal.life) = (3, Pickup::Allowed, 1199);
        assert!(!loyal.tick_despawn());
        assert_eq!(loyal.life, 1199);
        loyal.pickup = Pickup::CreativeOnly;
        assert!(loyal.tick_despawn());
        loyal.pickup = Pickup::Allowed;
        loyal.loyalty = 0;
        assert!(loyal.tick_despawn());
    }

    /// `AbstractArrow.move` clips the movement with `clipIncludingBorder`
    /// before the entity search, so a mob standing past the world border
    /// is not hit through it: the trident stops on the border and bounces
    /// instead, dealing no damage.
    #[test]
    fn a_trident_does_not_hit_a_mob_past_the_world_border_on_a_diagonal_flight() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        use horizon_client::mobs::Mob;
        let mut game = crate::game::native_machines::tests::server_game();
        game.border.set_size(6.0);
        let pig = game.res.mob_types().get("minecraft:pig").unwrap().clone();
        let mob = Mob::new(79, pig, Vec3::new(3.65, 64.0, 1.85), 0.0);
        let health = mob.health;
        game.mobs.push(mob);
        let mut t = super::ThrownTrident::remote(80, Vec3::new(0.5, 64.5, 0.5), 0.0, 0.0);
        t.velocity = Vec3::new(4.0, 0.0, 2.0);
        game.tridents.push(t);
        game.tick_tridents();
        assert_eq!(game.mobs[0].health, health, "no hit through the border");
        let t = &game.tridents[0];
        assert!(!t.dealt_damage);
        assert!(!t.in_ground);
        assert_eq!(t.position.x, 3.0 - f64::from(1.0e-5_f32));
        assert_eq!(t.position.z, 2.5);
        assert_eq!(t.velocity.x, -0.4 * f64::from(0.99_f32));
        assert_eq!(t.velocity.z, -0.2 * f64::from(0.99_f32));
    }

    /// The block-face arm of the same clip: `clipIncludingBorder` stops the
    /// movement at the block face before the entity search, so a pig behind
    /// a stone block on the flight path (no border involved) is not hit
    /// through the wall — the trident sticks in the block instead.
    #[test]
    fn a_trident_does_not_hit_a_mob_past_a_block_face() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        use horizon_client::mobs::Mob;
        use std::sync::Arc;
        let mut game = crate::game::native_machines::tests::server_game();
        game.world
            .chunks
            .insert((0, 0), Arc::new(horizon_client::chunk::Chunk::empty(0, 0)));
        let stone = game
            .pack
            .assets
            .registry
            .default_state("minecraft:stone")
            .unwrap();
        game.world.set(2, 64, 0, stone).unwrap();
        let pig = game.res.mob_types().get("minecraft:pig").unwrap().clone();
        let mob = Mob::new(81, pig, Vec3::new(4.2, 64.0, 0.5), 0.0);
        let health = mob.health;
        game.mobs.push(mob);
        let mut t = super::ThrownTrident::remote(82, Vec3::new(0.5, 64.5, 0.5), 0.0, 0.0);
        t.velocity = Vec3::new(4.0, 0.0, 0.0);
        game.tridents.push(t);
        game.tick_tridents();
        assert_eq!(game.mobs[0].health, health, "no hit through the block");
        let t = &game.tridents[0];
        assert!(!t.dealt_damage);
        assert!(t.in_ground, "stuck in the block short of the pig");
        assert_eq!(t.position.x, 2.0 - f64::from(0.05_f32));
        assert_eq!(t.position.y, 64.5);
        assert_eq!(t.position.z, 0.5);
        assert_eq!(t.velocity, Vec3::ZERO);
    }

    /// `ProjectileDeflection.REVERSE` at power 1: half speed, the other way,
    /// and a turn of 170 degrees plus a fifth of the random draw.
    #[test]
    fn a_breeze_turns_a_trident_around_at_half_speed() {
        let (velocity, yaw) = breeze_deflect(Vec3::new(4.0, -2.0, 1.0), 10.0, 0.25);
        assert_eq!(velocity, Vec3::new(-2.0, 1.0, -0.5));
        assert_eq!(yaw, 185.0);
    }

    /// `Player.getWeaponItem` answers the Riptide spin's own stack while the
    /// spin is active, even after the main hand changed.
    #[test]
    fn the_weapon_item_is_the_spin_stack_while_spinning() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut game = crate::game::native_machines::tests::server_game();
        game.player =
            Some(crate::game::PlayerMotion::new(game.motion, Vec3::new(4.5, 200.0, 4.5)).unwrap());
        game.inventory[0] = Some(super::ItemStack::new("minecraft:trident", 1));
        game.inventory[1] = Some(super::ItemStack::new("minecraft:stick", 1));
        game.selected = 1;
        assert_eq!(&*game.weapon_item().unwrap().item, "minecraft:stick");
        {
            let p = game.player.as_mut().unwrap();
            p.auto_spin_attack_ticks = 20;
            p.auto_spin_attack_item = Some(super::ItemStack::new("minecraft:trident", 1));
        }
        assert_eq!(&*game.weapon_item().unwrap().item, "minecraft:trident");
        game.player.as_mut().unwrap().auto_spin_attack_ticks = 0;
        assert_eq!(&*game.weapon_item().unwrap().item, "minecraft:stick");
    }

    /// A stack can reach its final durability point after use began. The release
    /// guard is independent of admission, and short charges still do nothing.
    #[test]
    #[ignore = "needs prepared resources in HORIZON_TEST_RESOURCES"]
    fn trident_release_rechecks_stack_durability_after_charge() {
        use crate::game::{Audio, Options, PlayerMotion, Progress, Settings, load_resources};
        use horizon_world::nbt::Tag;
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
        let mut game = super::Game::new(
            &loaded.resources,
            loaded.pack,
            loaded.gui.unwrap(),
            options,
            settings,
            Audio::silent(&root),
            None,
        )
        .unwrap();
        game.player =
            Some(PlayerMotion::new(game.motion, super::Vec3::new(4.5, 200.0, 4.5)).unwrap());
        let mut stack = super::ItemStack::new("minecraft:trident", 1);
        stack.damage = 8;
        stack
            .data_mut()
            .set_other("minecraft:max_damage", Some(Tag::Int(10)));
        *game.held_mut() = Some(stack.clone());
        assert!(game.use_trident(&stack));
        assert!(game.using.is_some());
        game.held_mut().as_mut().unwrap().damage = 9;
        game.release_trident(10);
        assert!(game.tridents.is_empty());
        assert_eq!(game.held().unwrap().damage, 9);
        game.using = None;

        stack.damage = 249;
        stack
            .data_mut()
            .set_other("minecraft:max_damage", Some(Tag::Int(500)));
        *game.held_mut() = Some(stack.clone());
        assert!(game.use_trident(&stack));
        assert!(game.using.is_some());
        game.release_trident(9);
        assert!(game.tridents.is_empty());
        assert_eq!(game.held().unwrap().damage, 249);
        game.release_trident(10);
        assert_eq!(game.tridents.len(), 1);
        assert_eq!(game.tridents[0].stack.damage, 250);
        assert!(game.held().is_none());
    }

    /// The 1.21.5 arrow and projectile fields of a thrown trident: the fresh
    /// defaults, loading them all from `TridentNbt`, and writing them back
    /// through `trident_to_nbt_full`.
    #[test]
    fn a_trident_keeps_its_1_21_5_arrow_and_projectile_fields() {
        let fresh = super::ThrownTrident::remote(1, Vec3::ZERO, 0.0, 0.0);
        assert_eq!(
            (fresh.damage, fresh.critical, fresh.pierce_level),
            (2.0, false, 0)
        );
        assert_eq!(fresh.sound_event, "minecraft:item.trident.hit_ground");
        assert!(
            fresh.owner_uuid.is_none()
                && fresh.weapon.is_none()
                && !fresh.has_been_shot
                && !fresh.left_owner
        );
        let stack = super::ItemStack::new("minecraft:trident", 1);
        let n = horizon_client::entity_nbt::TridentNbt {
            position: Vec3::new(1.0, 2.0, 3.0),
            motion: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            in_ground: false,
            life: 0,
            shake: 0,
            dealt_damage: false,
            pickup: horizon_client::arrows::Pickup::Allowed,
            no_gravity: false,
            fire_ticks: 0,
            item: stack.clone(),
            owner: Some([1, 2, 3, 4]),
            damage: 2.0,
            critical: true,
            pierce_level: 3,
            weapon: Some(stack),
            sound_event: "minecraft:item.trident.return".to_string(),
            has_been_shot: true,
            left_owner: true,
        };
        let t = super::ThrownTrident::from_nbt(n);
        assert_eq!(t.owner_uuid, Some([1, 2, 3, 4]));
        assert_eq!(t.damage, 2.0);
        assert!(t.critical && t.has_been_shot && t.left_owner);
        assert_eq!(t.pierce_level, 3);
        assert!(t.weapon.is_some());
        assert_eq!(t.sound_event, "minecraft:item.trident.return");
        assert_eq!(t.pickup, horizon_client::arrows::Pickup::Allowed);
        let tag = t.to_nbt([9, 9, 9, 9], None);
        let back = horizon_client::entity_nbt::trident_from_nbt(&tag).unwrap();
        assert_eq!(back.owner, Some([1, 2, 3, 4]));
        assert_eq!(
            (back.damage, back.critical, back.pierce_level),
            (2.0, true, 3)
        );
        assert!(back.weapon.is_some() && back.has_been_shot && back.left_owner);
        assert_eq!(back.sound_event, "minecraft:item.trident.return");
        assert_eq!(back.pickup, horizon_client::arrows::Pickup::Allowed);
    }
}
