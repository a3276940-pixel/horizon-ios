//! Potions and status effects in the game: drinking (`PotionItem` via
//! `Consumable`), throwing splash/lingering potions (`ThrownSplashPotion`),
//! filling glass bottles (`BottleItem`), the per-tick effect application,
//! effect attribute modifiers and the HUD effect icons (`Hud.extractEffects`).
use super::{
    Game, Screen,
    dragon::{Breath, FightPlayer, FightWho, breath_expired_with_wait},
    item_draw::owner_at,
    remote_projectiles::cloud_client_tick,
    splash_water::thrown_block_hit,
};
use horizon_assets::item_model::DisplayContext;
use horizon_client::{
    block_entity_render::vertex_light,
    brewing,
    effects::{EffectAction, EffectInstance, OmenTick, PlayerEffects},
    hud::HudBatch,
    hud_layout, hud_overlays, inventory_effects,
    items::ItemStack,
    mesher::Vertex,
    mobs::{Damage, DamageKind, Who},
    particles::{ParticleOptions, ParticleType},
    projectiles::{Projectile, ProjectileKind},
    text::Text,
};
use horizon_core::geometry::trig;
use horizon_core::{
    geometry::{Aabb, Direction, Vec3},
    position::BlockPos,
    random::{LegacyRandom, RandomSource},
};
use horizon_world::nbt::Tag;

/// Per-cloud settings; natural lingering clouds keep their creation defaults.
#[derive(Clone, Copy)]
pub(super) struct CloudSettings {
    pub(super) wait_time: i32,
    pub(super) reapplication_delay: i32,
    pub(super) radius_on_use: f32,
    pub(super) duration_on_use: i32,
    pub(super) duration_scale: f32,
}
impl CloudSettings {
    fn lingering() -> Self {
        Self {
            wait_time: LINGERING_WAIT,
            reapplication_delay: REAPPLICATION_DELAY,
            radius_on_use: -0.5,
            duration_on_use: 0,
            duration_scale: 0.25,
        }
    }
}

/// A thrown splash or lingering potion in flight.
#[derive(Clone, Debug)]
pub(super) struct ThrownPotion {
    /// Its entity id once a server's clients track it (0 until then).
    id: u32,
    stack: ItemStack,
    /// The position before the last tick, for drawing between ticks.
    previous: Vec3,
    position: Vec3,
    velocity: Vec3,
    age: u32,
    /// `Projectile.getOwner`'s display name: the player who threw it (none
    /// for a dispenser's).
    owner: Option<Text>,
    /// `Projectile.getOwner` as a target: the thrower (`Who::Player`, a
    /// guest's with `guest` set), none for a dispenser's or a server's.
    thrower: Option<Who>,
    /// On a server, the guest (by connection) who threw it.
    guest: Option<u32>,
    /// `Projectile.leftOwner`: until then it can't hit its thrower.
    left_owner: bool,
}
/// The player (not one of `skip`, the thrower and who rides with them before
/// it has left them) whose box, grown by `margin` (`ProjectileUtil.computeMargin`),
/// holds `p` (`Projectile.canHitEntity`).
fn thrown_player_at<'a>(
    players: &'a [(Who, Aabb)],
    skip: &[Who],
    p: Vec3,
    margin: f64,
) -> Option<&'a (Who, Aabb)> {
    players.iter().find(|(who, b)| {
        !skip.contains(who) && b.inflate(Vec3::new(margin, margin, margin)).contains(p)
    })
}
/// `ProjectileUtil.computeMargin`: how far the pick box is grown at `age`.
fn thrown_margin(age: u32) -> f64 {
    ((f64::from(age) - 2.0) / 20.0).clamp(0.0, 0.3)
}
/// Where a potion's step enters an entity: `EntityHitResult.getLocation` from
/// clipping the segment against its box grown by `margin`; `sample` when the
/// step began inside the grown box (`AABB.clip` has no entry there).
fn thrown_entity_hit(bounds: &Aabb, from: Vec3, to: Vec3, margin: f64, sample: Vec3) -> Vec3 {
    bounds
        .inflate(Vec3::new(margin, margin, margin))
        .clip(from, to)
        .unwrap_or(sample)
}
/// `Projectile.isOutsideOwnerCollisionRange` (`checkLeftOwner`): none of the
/// boxes of the thrower's vehicle tree (`owner.getRootVehicle().getSelfAndPassengers()`,
/// here `ridden`) is within a block of the potion's (0.25 wide) grown by its
/// motion; true too when there is no thrower (`ridden` empty).
fn thrown_left_owner(ridden: &[Aabb], position: Vec3, velocity: Vec3) -> bool {
    let h = 0.125;
    let reach = Aabb::new(
        Vec3::new(position.x - h, position.y, position.z - h),
        Vec3::new(position.x + h, position.y + 2.0 * h, position.z + h),
    )
    .expand_towards(velocity)
    .inflate(Vec3::new(1.0, 1.0, 1.0));
    !ridden.iter().any(|b| b.intersects(reach))
}
/// `AreaEffectCloud` wait time set by `ThrownLingeringPotion.onHitAsPotion`.
pub(super) const LINGERING_WAIT: i32 = 10;
/// `AreaEffectCloud.DEFAULT_REAPPLICATION_DELAY`.
const REAPPLICATION_DELAY: i32 = 20;
/// An entity a cloud has affected (`AreaEffectCloud.victims`).
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Victim {
    Mob(u32),
    Player(FightWho),
}
/// A potion-bearing `AreaEffectCloud`: its effects, settings and recent victims.
#[derive(Clone)]
pub(super) struct PotionCloud {
    pub(super) settings: CloudSettings,
    effects: Vec<(&'static str, i32, i32)>,
    /// The effects above that were added hidden (`MobEffectInstance.isVisible` false: no
    /// particles); the instances the cloud applies are copies and keep that.
    hidden: Vec<&'static str>,
    /// The effects above that were ambient (`MobEffectInstance.isAmbient`).
    ambient: Vec<&'static str>,
    /// `AreaEffectCloud.radiusPerTick`: natural clouds use `-radius / duration`.
    pub(super) radius_per_tick: f32,
    /// The potion's colour (`PotionContents.getColor`).
    color: u32,
    /// Each victim and the tick it can be affected again.
    victims: Vec<(Victim, i32)>,
    /// Who its instant damage names (`indirectMagic(cloud, owner)`): the
    /// thrower, else the cloud.
    source: Text,
    /// `AreaEffectCloud.getOwner`: the thrower (`ThrownLingeringPotion.onHitAsPotion`), whose
    /// kill a mob's death to its instant damage is.
    pub(super) owner: Option<Who>,
    /// On a server, the guest (by connection) who threw it.
    pub(super) guest: Option<u32>,
    /// The exact `potion_contents` compound a loaded or thrown cloud carries,
    /// saved back as it was instead of being regenerated from `effects`.
    pub(super) potion_contents: Option<Tag>,
}
impl PotionCloud {
    /// The 1.21.5 `Particle` compound of a cloud with no loaded one: an
    /// entity-effect particle in the potion's colour.
    pub(super) fn particle_tag(&self) -> Tag {
        Tag::compound([
            ("type", Tag::String("minecraft:entity_effect".into())),
            ("color", Tag::Int((self.color | 0xFF00_0000) as i32)),
        ])
    }
    /// `potion_contents` for a cloud with modelled effects, following 1.21.5's
    /// `MobEffectInstance.CODEC`: `amplifier` omitted at 0, `duration`
    /// omitted at 0, `ambient` omitted false, `show_particles` omitted true,
    /// and `show_icon` always written (1 when shown, 0 when hidden).
    pub(super) fn potion_contents_tag(&self) -> Option<Tag> {
        if let Some(contents) = &self.potion_contents {
            return Some(contents.clone());
        }
        if self.effects.is_empty() {
            return None;
        }
        let effects = self.effects.iter().map(|(id, duration, amp)| {
            let mut e = vec![("id", Tag::String(brewing::namespaced(*id).into()))];
            let amp = (*amp).clamp(0, 255) as u8;
            if amp != 0 {
                e.push(("amplifier", Tag::Byte(amp as i8)));
            }
            if *duration != 0 {
                e.push(("duration", Tag::Int(*duration)));
            }
            if self.ambient.contains(id) {
                e.push(("ambient", Tag::Byte(1)));
            }
            let hidden = self.hidden.contains(id);
            if hidden {
                e.push(("show_particles", Tag::Byte(0)));
            }
            e.push(("show_icon", Tag::Byte(i8::from(!hidden))));
            Tag::compound(e)
        });
        Some(Tag::compound([
            ("custom_effects", Tag::List(effects.collect())),
        ]))
    }
    /// The `Particle` and `potion_contents` a cloud without a loaded compound saves
    /// (`AreaEffectCloud.addAdditionalSaveData`).
    pub(super) fn fill_save_data(&self, tag: &mut horizon_world::nbt::Compound) {
        tag.remove(&"custom_particle".into());
        tag.entry("Particle".into())
            .or_insert_with(|| self.particle_tag());
        if let Some(contents) = self.potion_contents_tag() {
            tag.entry("potion_contents".into()).or_insert(contents);
        }
    }
    /// `AreaEffectCloud.updateParticle`: an entity effect in the potion's colour.
    pub(super) fn particle(&self) -> ParticleOptions {
        let c = |shift: u32| (self.color >> shift & 255) as f32 / 255.0;
        ParticleOptions::colored(ParticleType::EntityEffect, [c(16), c(8), c(0), 1.0])
    }
}
/// The stack's `minecraft:potion_contents` compound as saved: its potion id
/// and any other fields (`custom_color`, `custom_effects`, `custom_name`), so
/// a thrown lingering potion's cloud keeps them exactly.
fn stack_potion_contents(stack: &ItemStack) -> Option<Tag> {
    let data = stack.data()?;
    if data.potion.is_none() && data.potion_extra.is_empty() {
        return None;
    }
    let mut entries: Vec<(&str, Tag)> = Vec::new();
    if let Some(potion) = &data.potion {
        entries.push(("potion", Tag::String((&**potion).into())));
    }
    for (key, value) in &data.potion_extra {
        entries.push((key.as_str(), value.clone()));
    }
    Some(Tag::compound(entries))
}
/// How a saved `AreaEffectCloud` is simulated: a dragon cloud (the exact
/// fireball or flame fields), a potion cloud with other non-empty
/// `potion_contents`, or a cloud with no effect at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoadedCloud {
    Dragon(super::dragon::DragonCloud),
    Potion,
    Empty,
}
/// The `Particle` compound's `type` (or a bare string particle id).
fn cloud_particle_type(particle: Option<&Tag>) -> Option<String> {
    use horizon_client::save::text;
    let particle = particle?;
    match particle {
        Tag::Compound(_) => text(particle.get("type")),
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}
/// The dragon cloud a saved cloud's exact fields name: a
/// `minecraft:dragon_breath` particle and a non-empty `custom_effects` list
/// whose every effect is `instant_damage`. A fireball cloud's instant damage
/// has amplifier 1 and duration 1; the flame cloud's has both 0 (omitted).
fn dragon_cloud_kind(
    particle: Option<&Tag>,
    contents: Option<&Tag>,
) -> Option<super::dragon::DragonCloud> {
    use super::dragon::DragonCloud;
    use horizon_client::save::{number, text};
    if cloud_particle_type(particle).as_deref() != Some("minecraft:dragon_breath") {
        return None;
    }
    let contents = contents?;
    let Some(Tag::List(effects)) = contents.get("custom_effects") else {
        return None;
    };
    if effects.is_empty() {
        return None;
    }
    let mut fireball = false;
    for effect in effects {
        let id = text(effect.get("id"))?;
        if id.strip_prefix("minecraft:").unwrap_or(&id) != "instant_damage" {
            return None;
        }
        if number(effect.get("amplifier")).unwrap_or(0) >= 1
            || number(effect.get("duration")).unwrap_or(0) >= 1
        {
            fireball = true;
        }
    }
    Some(if fireball {
        DragonCloud::Fireball
    } else {
        DragonCloud::Flame
    })
}
/// `PotionContents.CODEC`: the full form, or the bare potion id string the
/// codec accepts as its alternative (`entity_nbt` wraps it as `{potion}`).
fn classify_loaded_cloud(particle: Option<&Tag>, contents: Option<&Tag>) -> LoadedCloud {
    use horizon_client::save::{number, text};
    if let Some(kind) = dragon_cloud_kind(particle, contents) {
        return LoadedCloud::Dragon(kind);
    }
    if let Some(contents) = contents {
        let potion = text(contents.get("potion")).is_some();
        let custom = matches!(contents.get("custom_effects"), Some(Tag::List(l)) if !l.is_empty());
        let color = number(contents.get("custom_color")).is_some();
        let name = text(contents.get("custom_name")).is_some();
        if potion || custom || color || name {
            return LoadedCloud::Potion;
        }
    }
    LoadedCloud::Empty
}
/// The `PotionCloud` fields `AreaEffectCloud.readAdditionalSaveData` reads
/// from the potion contents and timing, before the live owner is resolved.
struct CloudPotion {
    settings: CloudSettings,
    effects: Vec<(&'static str, i32, i32)>,
    hidden: Vec<&'static str>,
    ambient: Vec<&'static str>,
    color: u32,
    potion_contents: Tag,
}
impl CloudPotion {
    fn into_cloud(
        self,
        radius_per_tick: f32,
        owner: Option<Who>,
        guest: Option<u32>,
        victims: Vec<(Victim, i32)>,
    ) -> PotionCloud {
        PotionCloud {
            settings: self.settings,
            effects: self.effects,
            hidden: self.hidden,
            ambient: self.ambient,
            radius_per_tick,
            color: self.color,
            victims,
            source: Text::translate("entity.minecraft.area_effect_cloud", &[]),
            owner,
            guest,
            potion_contents: Some(self.potion_contents),
        }
    }
}
/// The fields a saved `AreaEffectCloud` loads before its live owner is
/// resolved: shared by chunk loading and `/data merge entity`.
struct CloudTemplate {
    at: [f64; 3],
    radius: f32,
    age: i32,
    duration: i32,
    wait_time: i32,
    radius_per_tick: f32,
    owner_uuid: Option<[i32; 4]>,
    particle: Option<Tag>,
    dragon_cloud: Option<super::dragon::DragonCloud>,
    potion: Option<CloudPotion>,
}
impl CloudTemplate {
    fn into_breath(
        self,
        id: u32,
        owner: Option<Who>,
        guest: Option<u32>,
        victims: Vec<(Victim, i32)>,
    ) -> Breath {
        let radius_per_tick = self.radius_per_tick;
        let potion = self
            .potion
            .map(|p| p.into_cloud(radius_per_tick, owner, guest, victims.clone()));
        Breath {
            id,
            at: self.at,
            radius: self.radius,
            age: self.age,
            duration: self.duration,
            dragon_cloud: self.dragon_cloud,
            wait_time: self.wait_time,
            radius_per_tick,
            victims,
            potion,
            owner_uuid: self.owner_uuid,
            particle: self.particle,
        }
    }
}
/// `AreaEffectCloud.readAdditionalSaveData`'s timing, radius, particle and
/// classified `potion_contents` from `tag`, with the defaults a missing key
/// takes.
fn read_cloud_template(tag: &Tag) -> Option<CloudTemplate> {
    use horizon_client::save::{float, number, text};
    let snapshot = horizon_client::entity_nbt::area_effect_cloud_from_nbt(tag)?;
    let int = |key, default| number(tag.get(key)).map_or(default, |v| v as i32);
    let real = |key, default| float(tag.get(key)).map_or(default, |v| v as f32);
    let radius = real("Radius", 3.0).clamp(0.0, 32.0);
    let age = int("Age", 0);
    let duration = int("Duration", -1);
    let wait_time = int("WaitTime", 20);
    let radius_per_tick = real("RadiusPerTick", 0.0);
    // readAdditionalSaveData: an absent Particle starts as the default
    // entity_effect -1 before updateColor recolours it.
    let mut particle = snapshot.particle.clone();
    if particle.is_none() {
        particle = Some(Tag::compound([
            ("type", Tag::String("minecraft:entity_effect".into())),
            ("color", Tag::Int(-1)),
        ]));
    }
    let contents = snapshot.potion_contents.as_ref();
    let loaded = classify_loaded_cloud(particle.as_ref(), contents);
    let mut potion = None;
    let mut dragon_cloud = None;
    match loaded {
        LoadedCloud::Dragon(kind) => {
            dragon_cloud = Some(kind);
        }
        LoadedCloud::Empty => {
            // `PotionContents.EMPTY`: updateColor turns an entity_effect
            // particle opaque 0 (0xFF000000, -16777216).
            recolor_entity_effect(&mut particle, 0xFF00_0000u32 as i32);
        }
        LoadedCloud::Potion => {
            let contents = contents.expect("potion contents");
            let mut effects = text(contents.get("potion"))
                .and_then(|id| brewing::potion(&id))
                .map_or_else(Vec::new, |p| p.effects.to_vec());
            let (mut hidden, mut ambient) = (Vec::new(), Vec::new());
            if let Some(Tag::List(custom)) = contents.get("custom_effects") {
                for effect in custom {
                    let Some(def) = text(effect.get("id")).and_then(|id| brewing::effect(&id)) else {
                        continue;
                    };
                    let duration = number(effect.get("duration")).unwrap_or(0) as i32;
                    let amp = number(effect.get("amplifier")).unwrap_or(0).clamp(0, 255) as i32;
                    effects.push((def.id, duration, amp));
                    // show_icon defaults to show_particles when absent.
                    let particles = number(effect.get("show_particles")).map_or(true, |v| v != 0);
                    let icon = number(effect.get("show_icon")).map_or(particles, |v| v != 0);
                    if !particles && !icon {
                        hidden.push(def.id);
                    }
                    if number(effect.get("ambient")).unwrap_or(0) != 0 {
                        ambient.push(def.id);
                    }
                }
            }
            let color = number(contents.get("custom_color")).map_or_else(
                || {
                    horizon_client_core::potions::effects_color(
                        effects
                            .iter()
                            .filter(|(id, ..)| !hidden.contains(id))
                            .map(|(id, _, amp)| (*id, *amp)),
                    )
                },
                |color| color as u32,
            );
            recolor_entity_effect(&mut particle, (color | 0xFF00_0000) as i32);
            potion = Some(CloudPotion {
                settings: CloudSettings {
                    wait_time,
                    reapplication_delay: int("ReapplicationDelay", 20),
                    radius_on_use: real("RadiusOnUse", 0.0),
                    duration_on_use: int("DurationOnUse", 0),
                    duration_scale: real("potion_duration_scale", 1.0),
                },
                effects,
                hidden,
                ambient,
                color,
                potion_contents: contents.clone(),
            });
        }
    }
    let at = snapshot.position;
    Some(CloudTemplate {
        at: [at.x, at.y, at.z],
        radius,
        age,
        duration,
        wait_time,
        radius_per_tick,
        owner_uuid: snapshot.owner,
        particle,
        dragon_cloud,
        potion,
    })
}
/// `AreaEffectCloud.readAdditionalSaveData`'s `updateColor`: a colour particle
/// (`entity_effect`) takes the opaque potion colour, or opaque 0 when the
/// potion contents are empty; simple particles like `dragon_breath` are left
/// alone.
fn recolor_entity_effect(particle: &mut Option<Tag>, color: i32) {
    let entity_effect = matches!(particle.as_ref(), Some(Tag::Compound(_)))
        && cloud_particle_type(particle.as_ref()).as_deref() == Some("minecraft:entity_effect");
    if entity_effect {
        *particle = Some(Tag::compound([
            ("type", Tag::String("minecraft:entity_effect".into())),
            ("color", Tag::Int(color)),
        ]));
    }
}
/// `Projectile.getOwner` of a thrown potion: what its `indirectMagic` damage
/// is named after and who it counts against. Nothing for a dispenser's or a
/// summoned potion nobody owns, the potion itself then naming the death
/// message.
#[derive(Clone, Debug, Default)]
pub(super) struct PotionOwner {
    /// The thrower's name, when it has one.
    name: Option<Text>,
    /// The mob that threw it (a witch): the hurt is its kill credit, as
    /// `indirectMagic(potion, owner)` gives it. A player's throw is the
    /// potion's own and only `name`s the message.
    attacker: Option<u32>,
    /// A player threw it: the water damage `indirectMagic` deals is theirs.
    player: bool,
    /// On a server, the guest (by connection) who threw it: whose kill the mobs it hurts are
    /// (`LivingEntity.lastHurtByPlayer`).
    guest: Option<u32>,
}
impl PotionOwner {
    /// The owner as a damage source's causing entity.
    fn who(&self) -> Option<Who> {
        match self.attacker {
            Some(id) => Some(Who::Mob(id)),
            None => self.player.then_some(Who::Player),
        }
    }
}
/// A mob's effect ids carry the `minecraft:` namespace; a mod's has its own.
pub(super) fn mob_effect_id(id: &str) -> Option<&'static str> {
    brewing::effect(id).map(|e| brewing::namespaced(e.id))
}
/// `LivingEntity.canBeAffected` with the mob overrides (`WitherBoss` and
/// `WitherSkeleton` shrug off wither, `Spider` and `AbstractNautilus` poison,
/// `Parched` weakness): the immune-to-infested and immune-to-oozing tags
/// decide first, then the tag of mobs that ignore poison and regeneration.
/// `WitherBoss.addEffect` refusing everything is `Mob::add_effect`'s: a cloud
/// still takes the wither as a victim (`AreaEffectCloud` asks `canBeAffected`),
/// so its instant effects land and it shrinks.
pub(super) fn mob_can_be_affected(
    tags: &std::collections::HashMap<String, std::collections::HashSet<String>>,
    kind: &str,
    effect: &str,
) -> bool {
    let effect = effect.trim_start_matches("minecraft:");
    let kind = kind.trim_start_matches("minecraft:");
    let overridden = match kind {
        "wither" | "wither_skeleton" => effect == "wither",
        "spider" | "cave_spider" | "nautilus" | "zombie_nautilus" => effect == "poison",
        "parched" => effect == "weakness",
        _ => false,
    };
    if overridden {
        return false;
    }
    let in_tag = |tag: &str| {
        tags.get(tag)
            .is_some_and(|t| t.contains(&format!("minecraft:{kind}")))
    };
    if in_tag("minecraft:immune_to_infested") {
        effect != "infested"
    } else if in_tag("minecraft:immune_to_oozing") {
        effect != "oozing"
    } else {
        !in_tag("minecraft:ignores_poison_and_regen")
            || (effect != "regeneration" && effect != "poison")
    }
}
impl Game<'_> {
    /// The dragon's breath (`AreaEffectCloud` with instant damage at
    /// `amplifier`) on a mob: what a cloud puts on it, `indirectMagic(cloud,
    /// dragon)` with no owner to credit (the dragon is not a mob here).
    pub(super) fn breath_affect_mob(&mut self, mob: u32, amplifier: i32, at: [f64; 3]) {
        let source = Text::translate("entity.minecraft.area_effect_cloud", &[]);
        let effect = [("instant_damage", 1, amplifier)];
        // DragonFireball.onHit and the flame phase: `setPotionDurationScale(0.25)`.
        self.cloud_affect(
            Victim::Mob(mob),
            &effect,
            (&[], &[], 0.25),
            at,
            &source,
            (None, None),
        );
    }
}
/// `ThrownSplashPotion.onHitAsPotion`: the squared distance from the potion's
/// box at the hit point to an entity's box grown by the hit margin
/// (`ProjectileUtil.computeMargin`), for entities that meet the potion's box
/// grown by (4, 2, 4); none when it is 16 or more.
fn splash_distance_sqr(at: Vec3, age: u32, bounds: Aabb) -> Option<f64> {
    let potion = Aabb::new(
        Vec3::new(at.x - 0.125, at.y, at.z - 0.125),
        Vec3::new(at.x + 0.125, at.y + 0.25, at.z + 0.125),
    );
    if !potion.inflate(Vec3::new(4.0, 2.0, 4.0)).intersects(bounds) {
        return None;
    }
    let margin = ((f64::from(age) - 2.0) / 20.0).clamp(0.0, 0.3);
    let d2 = potion.distance_squared_to_box(bounds.inflate(Vec3::new(margin, margin, margin)));
    (d2 < 16.0).then_some(d2)
}
impl Game<'_> {
    /// `LivingEntity.triggerOnDeathMobEffects` (`onMobRemoved` with the reason
    /// KILLED) for what Oozing, Weaving and Wind Charged do when their bearer
    /// dies. `bearer` is the dying mob's id, `player` whether it is a player,
    /// `random` the dying mob's own (`mob.getRandom()`; the world's for the
    /// player).
    pub(super) fn effects_on_death(
        &mut self,
        effects: &[&str],
        bounds: Aabb,
        player: bool,
        bearer: Option<u32>,
        mut random: Option<&mut LegacyRandom>,
    ) {
        let feet = bounds.bottom_center();
        if effects.contains(&"oozing") {
            // OozingMobEffect.numberOfSlimesToSpawn: two, fewer when the
            // slimes close by already fill the cramming limit.
            let limit = self.ui.rules.int("max_entity_cramming");
            let mut count = 2;
            if limit >= 1 {
                let near = bounds.inflate(Vec3::new(2.0, 2.0, 2.0));
                let nearby = self
                    .mobs
                    .iter()
                    .filter(|m| {
                        m.species() == horizon_client::mobs::Species::Slime
                            && Some(m.id) != bearer
                            && m.bounds().intersects(near)
                    })
                    .count()
                    .min(limit as usize) as i32;
                count = (limit - nearby).clamp(0, count);
            }
            for _ in 0..count {
                // spawnSlimeOffspring: a size 2 slime half a block up.
                if let Some(id) = self.spawn_mob_for(
                    "minecraft:slime",
                    [feet.x, feet.y + 0.5, feet.z],
                    false,
                    true,
                ) && let Some(m) = self.mobs.iter_mut().find(|m| m.id == id)
                {
                    horizon_client::mobs::cube::set_size(m, 2);
                }
            }
        }
        if effects.contains(&"weaving") && (player || self.ui.rules.bool("mob_griefing")) {
            self.spawn_cobwebs_around(
                [
                    feet.x.floor() as i32,
                    feet.y.floor() as i32,
                    feet.z.floor() as i32,
                ],
                random.as_deref_mut(),
            );
        }
        if effects.contains(&"wind_charged") {
            // A burst centred at half the height, radius 3 to 5.
            let center = [feet.x, feet.y + bounds.size().y / 2.0, feet.z];
            let r = random.unwrap_or(&mut self.world.random);
            let radius = 3.0 + r.next_float() * 2.0;
            let _ = self.wind_burst(center, radius, 1.0, false, false);
        }
    }
    /// `WeavingMobEffect.spawnCobwebsRandomlyAround`: two or three cobwebs in
    /// free spaces with a solid floor, picked among 15 random blocks within one
    /// block of `pos`.
    fn spawn_cobwebs_around(&mut self, pos: [i32; 3], mut random: Option<&mut LegacyRandom>) {
        let r = random.as_deref_mut().unwrap_or(&mut self.world.random);
        let wanted = 2 + r.next_int_bound(2).unwrap_or(0) as usize;
        let mut chosen: Vec<[i32; 3]> = Vec::new();
        for _ in 0..15 {
            let r = random.as_deref_mut().unwrap_or(&mut self.world.random);
            let at = [
                pos[0] - 1 + r.next_int_bound(3).unwrap_or(0),
                pos[1] - 1 + r.next_int_bound(3).unwrap_or(0),
                pos[2] - 1 + r.next_int_bound(3).unwrap_or(0),
            ];
            let facts = self.res.facts();
            let here = facts.get(self.world.block(at[0], at[1], at[2]));
            let below = facts.get(self.world.block(at[0], at[1] - 1, at[2]));
            if !chosen.contains(&at)
                && here.replaceable
                && below.sturdy_full & (1 << Direction::Up as u8) != 0
            {
                chosen.push(at);
                if chosen.len() >= wanted {
                    break;
                }
            }
        }
        for at in chosen {
            if self.set_state_named(at, "minecraft:cobweb", &[]).is_ok() {
                self.level_event_at(3018, at, 0);
            }
        }
    }
    /// `InfestedMobEffect.onMobHurt` for the player: from half its height up,
    /// along where it looks.
    pub(super) fn player_infested(&mut self) {
        if let Some(p) = self.player.as_ref() {
            let at = [
                p.position.x,
                p.position.y + f64::from(p.dimensions.height) / 2.0,
                p.position.z,
            ];
            let look = super::view_vector(self.yaw, self.pitch);
            self.infested_hurt(at, look, None);
        }
    }
    /// A living mob's own random (`Entity.random`), else the world's.
    fn bearer_random(&mut self, bearer: Option<u32>) -> &mut LegacyRandom {
        match bearer.and_then(|id| self.mobs.iter().position(|m| m.id == id)) {
            Some(i) => &mut self.mobs[i].random,
            None => &mut self.world.random,
        }
    }
    /// `InfestedMobEffect.onMobHurt`: a 10% chance of one or two silverfish at
    /// `at` (half the bearer's height up), thrown along its look direction.
    /// The draws are the bearer's (`mob.getRandom()`): `bearer` is the mob,
    /// none for the player (the world's random).
    pub(super) fn infested_hurt(&mut self, at: [f64; 3], look: [f64; 3], bearer: Option<u32>) {
        if self.bearer_random(bearer).next_float() > 0.1 {
            return;
        }
        let count = 1 + self.bearer_random(bearer).next_int_bound(2).unwrap_or(0);
        for _ in 0..count {
            // Mth.randomBetween(-PI / 2, PI / 2), then the look direction
            // scaled by (0.3, 0.45, 0.3) and turned about the y axis.
            let half = std::f32::consts::FRAC_PI_2;
            let angle = self.bearer_random(bearer).next_float() * (2.0 * half) - half;
            let (sin, cos) = angle.sin_cos();
            let (x, z) = (look[0] * 0.3, look[2] * 0.3);
            let velocity = Vec3::new(
                f64::from(x as f32 * cos + z as f32 * sin),
                look[1] * 0.3 * 1.5,
                f64::from(-x as f32 * sin + z as f32 * cos),
            );
            if let Some(id) = self.spawn_mob_for("minecraft:silverfish", at, false, true)
                && let Some(m) = self.mobs.iter_mut().find(|m| m.id == id)
            {
                m.velocity = velocity;
            }
            self.audio
                .play("minecraft:entity.silverfish.hurt", Some(at), 1.0, 1.0);
        }
    }
    /// A splash potion, lingering potion or experience bottle in flight (the
    /// player's throws and dispensers both end up here).
    pub(super) fn launch_thrown(
        &mut self,
        stack: ItemStack,
        position: Vec3,
        velocity: Vec3,
        owner: Option<Text>,
    ) {
        let id = self.take_entity_id();
        self.potions.thrown.push(ThrownPotion {
            id,
            stack,
            previous: position,
            position,
            velocity,
            age: 0,
            thrower: owner.is_some().then_some(Who::Player),
            guest: self.lan_acting.filter(|_| owner.is_some()),
            owner,
            left_owner: false,
        });
    }
}
/// What a player's body was last given for its effects and enchantments:
/// a guest keeps their own while the host's are in `PotionState`.
#[derive(Default)]
pub(super) struct BodyPotions {
    applied: Vec<(&'static str, &'static str, f64, &'static str)>,
    protection_for: Option<(u64, Vec<Option<ItemStack>>)>,
    enchant_modifiers: Vec<(String, String, f64, String)>,
}
/// Effects, thrown potions and the attribute modifiers last applied.
#[derive(Default)]
pub(super) struct PotionState {
    pub(super) effects: PlayerEffects,
    thrown: Vec<ThrownPotion>,
    /// The area effect clouds a server tracks (game/remote_projectiles.rs).
    pub(super) clouds: Vec<super::remote_projectiles::RemoteCloud>,
    applied: Vec<(&'static str, &'static str, f64, &'static str)>,
    /// Armor the protection table was computed for.
    protection_for: Option<(u64, Vec<Option<ItemStack>>)>,

    /// Enchantment attribute modifiers on the player: (attribute, id, amount, operation).
    pub(super) enchant_modifiers: Vec<(String, String, f64, String)>,
}

impl PotionState {
    /// Trade the player's own state (effects and what their body was given)
    /// with a guest's, around `as_guest`. Potions in flight stay.
    pub(super) fn swap_player(&mut self, effects: &mut PlayerEffects, body: &mut BodyPotions) {
        std::mem::swap(&mut self.effects, effects);
        std::mem::swap(&mut self.applied, &mut body.applied);
        std::mem::swap(&mut self.protection_for, &mut body.protection_for);
        std::mem::swap(&mut self.enchant_modifiers, &mut body.enchant_modifiers);
    }
    /// Thrown potions in flight as (entity type, position, motion), for the
    /// dispenser parity fixture.
    pub(super) fn thrown_entities(&self) -> Vec<(&'static str, Vec3, Vec3)> {
        self.thrown
            .iter()
            .map(|t| (thrown_kind(&t.stack), t.position, t.velocity))
            .collect()
    }
    pub(super) fn clear_thrown(&mut self) {
        self.thrown.clear();
    }
    /// Their entity ids, for a server to number them.
    pub(super) fn thrown_ids(&mut self) -> impl Iterator<Item = &mut u32> {
        self.thrown.iter_mut().map(|t| &mut t.id)
    }
    /// The numbered ones as a server's clients track them: (id, entity
    /// type, item, position, motion).
    pub(super) fn thrown_tracked(
        &self,
    ) -> impl Iterator<Item = (u32, &'static str, &ItemStack, Vec3, Vec3)> {
        self.thrown.iter().filter(|t| t.id != 0).map(|t| {
            (
                t.id,
                thrown_kind(&t.stack),
                &t.stack,
                t.position,
                t.velocity,
            )
        })
    }
    /// `handleAddEntity` for a thrown potion or bottle on a server's client:
    /// drawn where the server says (its item comes in its entity data).
    pub(super) fn add_remote_thrown(&mut self, id: u32, kind: &str, at: Vec3, velocity: Vec3) {
        self.thrown.retain(|t| t.id != id);
        let item = match kind {
            "minecraft:lingering_potion" | "minecraft:experience_bottle" => kind,
            _ => "minecraft:splash_potion",
        };
        self.thrown.push(ThrownPotion {
            id,
            stack: ItemStack::new(item, 1),
            previous: at,
            position: at,
            velocity,
            age: 0,
            owner: None,
            thrower: None,
            guest: None,
            left_owner: false,
        });
    }
    /// ThrowableItemProjectile.DATA_ITEM_STACK: the potion it shows.
    pub(super) fn remote_thrown_item(&mut self, id: u32, stack: ItemStack) {
        if let Some(t) = self.thrown.iter_mut().find(|t| t.id == id) {
            t.stack = stack;
        }
    }
    /// A server's move: thrown potions have no interpolation handler, so
    /// `moveOrInterpolateTo` puts them there at once. False when `id` isn't one.
    pub(super) fn move_remote_thrown(&mut self, id: u32, at: Vec3) -> bool {
        let Some(t) = self.thrown.iter_mut().find(|t| t.id == id) else {
            return false;
        };
        t.position = at;
        true
    }
    /// `handleSetEntityMotion` for a thrown potion. False when `id` isn't one.
    pub(super) fn remote_thrown_motion(&mut self, id: u32, velocity: Vec3) -> bool {
        let Some(t) = self.thrown.iter_mut().find(|t| t.id == id) else {
            return false;
        };
        t.velocity = velocity;
        true
    }
    pub(super) fn remove_remote_thrown(&mut self, id: u32) {
        self.thrown.retain(|t| t.id != id);
    }
    pub(super) fn has_thrown(&self, id: u32) -> bool {
        self.thrown.iter().any(|t| t.id == id)
    }
}

/// The entity type of a thrown potion or bottle.
fn thrown_kind(stack: &ItemStack) -> &'static str {
    match &*stack.item {
        "minecraft:lingering_potion" => "minecraft:lingering_potion",
        "minecraft:experience_bottle" => "minecraft:experience_bottle",
        _ => "minecraft:splash_potion",
    }
}

/// `BottleItem.use`: find a living `AreaEffectCloud` owned by the current
/// `EnderDragon` within the player's box grown by 2, and shrink its radius by
/// 0.5. Any dragon-owned cloud (flame or fireball) is collectible.
pub(super) fn collect_dragon_breath(
    player_box: Aabb,
    clouds: &mut [super::dragon::Breath],
    dragon_uuid: Option<[i32; 4]>,
) -> bool {
    let search_box = player_box.inflate(Vec3::new(2.0, 2.0, 2.0));
    if let Some(c) = clouds.iter_mut().find(|c| {
        if dragon_uuid.is_none()
            || c.owner_uuid != dragon_uuid
            || super::dragon::breath_expired_with_wait(c.age, c.wait_time, c.duration)
        {
            return false;
        }
        let r = f64::from(c.radius);
        let cloud_box = Aabb::new(
            Vec3::new(c.at[0] - r, c.at[1], c.at[2] - r),
            Vec3::new(c.at[0] + r, c.at[1] + 0.5, c.at[2] + r),
        );
        search_box.intersects(cloud_box)
    }) {
        c.radius = (c.radius - 0.5).max(0.0);
        true
    } else {
        false
    }
}

impl Game<'_> {
    /// Right-click with a potion, splash/lingering potion or glass bottle.
    pub(super) fn use_potion_item(&mut self, stack: &ItemStack) -> horizon_client::Result<bool> {
        match &*stack.item {
            "minecraft:potion" | "minecraft:ominous_bottle" => {
                self.start_using_item();
                Ok(true)
            }
            "minecraft:splash_potion"
            | "minecraft:lingering_potion"
            | "minecraft:experience_bottle" => {
                let Some(eye) = self.eye_position() else {
                    return Ok(true);
                };
                let pitch = 0.4 / (self.world.random.next_float() * 0.4 + 0.8);
                let (sound, power) = match &*stack.item {
                    "minecraft:splash_potion" => ("minecraft:entity.splash_potion.throw", 0.5_f32),
                    "minecraft:experience_bottle" => {
                        ("minecraft:entity.experience_bottle.throw", 0.7_f32)
                    }
                    _ => ("minecraft:entity.lingering_potion.throw", 0.5_f32),
                };
                self.audio.play(sound, Some(eye), 0.5, pitch);
                // Projectile.shootFromRotation(xRot, yRot, -20, 0.5, 1.0).
                let yaw_r = self.yaw * trig::DEG_TO_RAD;
                let pitch_r = self.pitch * trig::DEG_TO_RAD;
                let f = -trig::sin(f64::from(yaw_r)) * trig::cos(f64::from(pitch_r));
                let f1 = -trig::sin(f64::from((self.pitch - 20.0) * trig::DEG_TO_RAD));
                let f2 = trig::cos(f64::from(yaw_r)) * trig::cos(f64::from(pitch_r));
                // getMovementToShoot: normalize, add triangle(0, 0.0172275 * uncertainty), scale.
                let v = Vec3::new(f64::from(f), f64::from(f1), f64::from(f2)).normalize();
                let r = &mut self.world.random;
                let mut jitter = || r.triangle(0.0, 0.0172275);
                let power = f64::from(power);
                let v = Vec3::new(
                    (v.x + jitter()) * power,
                    (v.y + jitter()) * power,
                    (v.z + jitter()) * power,
                );
                let pv = self.known_player_movement();
                let on_ground = self.player.as_ref().is_some_and(|p| p.ground.on_ground);
                let v = Vec3::new(
                    v.x + pv.x,
                    v.y + if on_ground { 0.0 } else { pv.y },
                    v.z + pv.z,
                );
                self.launch_thrown(
                    ItemStack {
                        count: 1,
                        ..stack.clone()
                    },
                    Vec3::new(eye[0], eye[1] - 0.1, eye[2]),
                    v,
                    Some(self.player_display_text()),
                );
                self.swing_arm();
                self.consume_held();
                Ok(true)
            }
            "minecraft:glass_bottle" => {
                // `BottleItem.use`: before the water check, it looks for a living
                // AreaEffectCloud owned by an EnderDragon within the player's box
                // grown by 2. If one is found, it shrinks the cloud's radius by 0.5,
                // plays item.bottle.fill_dragonbreath at the player, emits
                // GameEvent.FLUID_PICKUP, and turns one bottle into dragon_breath.
                let dragon_id = self.dragon.as_ref().map(|d| d.id);
                let dragon_uuid = dragon_id.map(|id| self.uuid_for(id));
                if let Some(player) = self.player.as_ref()
                    && collect_dragon_breath(player.bounds(), &mut self.breath_clouds, dragon_uuid)
                {
                    let player_pos = [player.position.x, player.position.y, player.position.z];
                    self.audio.play(
                        "minecraft:item.bottle.fill_dragonbreath",
                        Some(player_pos),
                        1.0,
                        1.0,
                    );
                    self.post_entity_event("minecraft:fluid_pickup", Who::Player);
                    self.fill_held(ItemStack::new("minecraft:dragon_breath", 1));
                    return Ok(true);
                }
                let Some(hit) = self.pick_fluid() else {
                    return Ok(false);
                };
                let state = self.world.block(hit.pos[0], hit.pos[1], hit.pos[2]);
                if self.res.facts().get(state).fluid != horizon_client::blocks::Fluid::Water {
                    return Ok(false);
                }
                let at = [
                    f64::from(hit.pos[0]) + 0.5,
                    f64::from(hit.pos[1]) + 0.5,
                    f64::from(hit.pos[2]) + 0.5,
                ];
                self.audio
                    .play("minecraft:item.bottle.fill", Some(at), 1.0, 1.0);
                let water = ItemStack::new("minecraft:potion", 1).with_potion("minecraft:water");
                self.fill_held(water);
                Ok(true)
            }
            _ => Ok(false),
        }
    }
    /// `PotionItem.useOn`: a water bottle used on a block that turns to mud
    /// (`#convertible_to_mud`), not on its underside, is poured out and the
    /// block becomes mud.
    pub(super) fn use_water_bottle_on_block(
        &mut self,
        pos: [i32; 3],
        face: [i32; 3],
        stack: &ItemStack,
    ) -> horizon_client::Result<bool> {
        if &*stack.item != "minecraft:potion"
            || stack.potion() != Some("minecraft:water")
            || face == [0, -1, 0]
            || !self.block_in_tag("minecraft:convertible_to_mud", &self.block_name(pos))
        {
            return Ok(false);
        }
        let centre = pos.map(|v| f64::from(v) + 0.5);
        self.audio
            .play("minecraft:entity.generic.splash", Some(centre), 1.0, 1.0);
        self.fill_held(ItemStack::new("minecraft:glass_bottle", 1));
        // PotionItem.useOn: five ServerLevel.sendParticles(SPLASH). The level
        // random places each one (count 1, no spread, speed 1). The packet is
        // what the window draws; a window that runs this itself still adds it.
        for _ in 0..5 {
            let r = &mut self.world.random;
            let at = [
                f64::from(pos[0]) + r.next_double(),
                f64::from(pos[1] + 1),
                f64::from(pos[2]) + r.next_double(),
            ];
            let options = ParticleOptions::simple(ParticleType::Splash);
            self.particles.add(&options, at, [0.0; 3]);
            self.lan_send_particles(super::lan_particles::QueuedParticle {
                dimension: self.dim.id(),
                options,
                state: None,
                at,
                spread: [0.0; 3],
                speed: [1.0; 3],
                count: 1,
                randomization: 0,
            });
        }
        self.audio
            .play("minecraft:item.bottle.empty", Some(centre), 1.0, 1.0);
        self.post_block_game_event("minecraft:fluid_place", pos, None, None);
        if let Some(mud) = self.pack.assets.registry.default_state("minecraft:mud") {
            self.level_set(pos, mud)?;
        }
        self.award_stat("used", &stack.item, 1);
        self.swing_arm();
        Ok(true)
    }
    /// `ItemUtils.createFilledResult`: replace one of the held stack.
    fn fill_held(&mut self, filled: ItemStack) {
        if self.creative {
            let _ = self.give(filled);
            return;
        }
        self.consume_held();
        if self.held().is_none() {
            *self.held_mut() = Some(filled);
        } else if let Some(rest) = self.give(filled)
            && let Some(eye) = self.eye_position()
        {
            // `player.drop(stack, false)`.
            self.throw_from_eyes(rest, eye, false);
        }
    }
    /// Drinking a potion while right-click is held; true when handled.
    pub(super) fn tick_drinking(&mut self, slot: usize, ticks: u32, stack: &ItemStack) -> bool {
        let ominous = &*stack.item == "minecraft:ominous_bottle";
        if &*stack.item != "minecraft:potion" && !ominous {
            return false;
        }
        // the duration the use started with (32, as a mod's Start or Tick left it).
        let duration = self.use_duration;
        let ticks = ticks + 1;
        let remaining = duration.saturating_sub_unsigned(ticks).max(0);
        let eye = self.eye_position().unwrap_or_default();
        // Consumable.emitParticlesAndSounds: the drink sound every 4 ticks near the end.
        if remaining <= 25 && remaining % 4 == 0 {
            let pitch = self.world.random.next_float() * 0.1 + 0.9;
            self.audio
                .play("minecraft:entity.generic.drink", Some(eye), 0.5, pitch);
        }
        // ItemStack.onUseTick: the item's own tick after the consumable's.
        self.item_on_use_tick(stack, ticks - 1);
        if i64::from(ticks) < i64::from(duration) {
            self.using = Some((slot, ticks));
            return true;
        }
        self.finish_drinking(slot, stack);
        true
    }
    /// `PotionItem.finishUsingItem` (and `OminousBottleItem`'s) of `stack` in
    /// `slot`, the use complete: false for anything else.
    pub(super) fn finish_drinking(&mut self, slot: usize, stack: &ItemStack) -> bool {
        let ominous = &*stack.item == "minecraft:ominous_bottle";
        if &*stack.item != "minecraft:potion" && !ominous {
            return false;
        }
        let eye = self.eye_position().unwrap_or_default();
        self.using = None;
        self.send_use_item_complete();
        self.post_entity_event("minecraft:drink", horizon_client::mobs::Who::Player);
        if ominous {
            self.drink_ominous_bottle(slot, stack);
            return true;
        }
        // PotionContents.onConsume: the potion's and the custom effects, at the
        // stack's POTION_DURATION_SCALE.
        let (lasting, now) = PlayerEffects::contents_effects(
            &brewing::contents_effects(stack),
            stack.potion_duration_scale(),
        );
        for e in lasting {
            self.add_player_effect(e);
        }
        for a in now {
            self.apply_effect_action(a);
        }
        if !self.creative {
            if let Some(s) = self.stack_in_mut(slot).as_mut() {
                s.count -= 1;
                if s.count == 0 {
                    *self.stack_in_mut(slot) = None;
                }
            }
            let bottle = ItemStack::new("minecraft:glass_bottle", 1);
            if self.stack_in(slot).is_none() {
                *self.stack_in_mut(slot) = Some(bottle);
            } else if let Some(rest) = self.give(bottle) {
                self.spawn_item(rest, eye, [0.0, 0.1, 0.0], 40);
            }
        }
        true
    }
    /// `Arrow.doPostHurtEffects` and `SpectralArrow.doPostHurtEffects`: the
    /// arrow's item gives its target Glowing (spectral) or its potion contents
    /// at the stack's duration scale (a tipped arrow's default is an eighth);
    /// a mob's arrow without such an item (a stray's) carries its own effect.
    /// Instant effects act at once: harming hurts and healing heals, the
    /// other way round for the undead.
    pub(super) fn arrow_post_hurt_effects(&mut self, p: &Projectile, who: Who) {
        let spectral = p.is_spectral_arrow();
        let duration = p.arrow.as_ref().map_or(200, |a| a.duration);
        let from_item = p.arrow.as_ref().map(|a| &a.pickup_item);
        let mut effects: Vec<(&'static str, i32, i32)> = if spectral {
            // `SpectralArrow.doPostHurtEffects`: always Glowing, for the
            // arrow's live `Duration` (ignore any item it was given).
            vec![("glowing", duration, 0)]
        } else {
            match from_item {
                Some(s) => {
                    let scale = s.potion_duration_scale();
                    brewing::contents_effects(s)
                        .into_iter()
                        .map(|(id, d, amp)| {
                            (id, horizon_client::effects::scaled_duration(d, scale), amp)
                        })
                        .collect()
                }
                None => Vec::new(),
            }
        };
        if effects.is_empty()
            && let ProjectileKind::Arrow {
                effect: Some((id, ticks)),
                ..
            } = p.kind
            && let Some(e) = brewing::effect(id)
        {
            effects.push((e.id, ticks, 0));
        }
        if effects.is_empty() {
            return;
        }
        match who {
            Who::Player => {
                for (id, duration, amp) in effects {
                    if brewing::effect(id).is_some_and(|e| e.instant) {
                        if let Some(a) = horizon_client::effects::instant(id, amp, 1.0) {
                            self.apply_effect_action(a);
                        }
                    } else {
                        self.add_player_effect(EffectInstance::new(id, duration, amp));
                    }
                }
            }
            Who::Mob(id) => {
                let Some(i) = self.mobs.iter().position(|m| m.id == id && m.alive()) else {
                    return;
                };
                let inverted = self
                    .res
                    .stations()
                    .enchantments
                    .entity_tags
                    .get("minecraft:inverted_healing_and_harm")
                    .is_some_and(|t| t.contains(&self.mobs[i].kind.id));
                for (effect, duration, amp) in effects {
                    let tags = &self.res.stations().enchantments.entity_tags;
                    // A mod's `onEffectAdded` may have changed the mobs.
                    let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) else {
                        return;
                    };
                    match effect {
                        "instant_damage" | "instant_health" => {
                            // `LivingEntity.addEffect` refuses nothing here; the
                            // tick hurts with magic (6 << amp) or heals (4 << amp).
                            if (effect == "instant_damage") != inverted {
                                m.damage((6 << amp.min(30)) as f32, Damage::of(DamageKind::Magic));
                            } else {
                                m.heal((4 << amp.min(30)) as f32);
                            }
                        }
                        _ => {
                            if mob_can_be_affected(tags, &m.kind.id, effect)
                                && let Some(name) = mob_effect_id(effect)
                            {
                                let new = !m.has_effect(name);
                                m.add_effect(name, duration, amp);
                                self.mod_effect_added(name, Some(id as i32), amp, new);
                            }
                        }
                    }
                }
            }
        }
    }
    pub(super) fn apply_effect_action(&mut self, action: EffectAction) {
        let action = match action {
            EffectAction::Heal(mut amount) => {
                if let Some(player) = self.player.as_ref() {
                    let mut cancel = false;
                    horizon_client::hunger::native_living_heal(
                        player.entity_id as u32,
                        &mut amount,
                        &mut cancel,
                    );
                    if cancel {
                        return;
                    }
                }
                EffectAction::Heal(amount)
            }
            action => action,
        };
        let creative = self.creative;
        let rules = self.world.health_rules;
        let Some(p) = self.player.as_mut() else {
            self.combat.forget_noted(false);
            return;
        };
        match action {
            EffectAction::Heal(amount) => {
                let max = p.attribute("minecraft:max_health").unwrap_or(20.0) as f32;
                let h = p.health.health();
                if h > 0.0 {
                    let _ = p.set_health((h + amount).min(max), false);
                }
            }
            EffectAction::Hurt(source, amount) => {
                let mut canceled = false;
                if !creative
                    && let Some(id) = self.health_resources.damage.id(source)
                    && let Ok(o) = p.hurt_blocking(&self.health_resources, rules, id, amount, None)
                {
                    canceled = o.canceled;
                }
                self.combat.forget_noted(canceled);
            }
            EffectAction::Poison => {
                if !creative
                    && p.health.health() > 1.0
                    && let Some(id) = self.health_resources.damage.id("minecraft:magic")
                {
                    let _ = p.hurt(&self.health_resources, rules, id, 1.0);
                }
            }
            EffectAction::Exhaust(amount) => {
                p.cause_food_exhaustion(amount);
            }
            EffectAction::Eat(nutrition, saturation) => {
                let food = &mut p.health.food;
                food.food = (food.food + nutrition).clamp(0, 20);
                food.saturation = (food.saturation + nutrition as f32 * saturation * 2.0)
                    .clamp(0.0, food.food as f32);
            }
        }
    }
    /// The local player's effects (`tick_mob_effects`), then the potions
    /// in flight, which a server without a local player still has. A frozen
    /// tick (`/tick freeze`) leaves the potions where they are
    /// (`TickRateManager.isEntityFrozen`); players' effects still run.
    pub(super) fn tick_effects(&mut self, running: bool) {
        self.tick_mob_effects();
        if running {
            self.tick_thrown_potions();
            self.tick_potion_clouds();
        }
    }
    /// `LivingEntity.tickEffects` (server side) for `self.player`, the local
    /// player or a guest acting (`as_guest`), then its attribute modifiers
    /// and status flags.
    pub(super) fn tick_mob_effects(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        if player.health.dead_or_dying() {
            // LivingEntity.die → removeAllEffects. Vanilla runs the effects
            // that act on death (`onMobRemoved`) when the dead player is
            // removed, up to 20 ticks later; here it is as the effects go.
            let w = f64::from(player.dimensions.width) / 2.0;
            let bounds = Aabb::new(
                Vec3::new(
                    player.position.x - w,
                    player.position.y,
                    player.position.z - w,
                ),
                Vec3::new(
                    player.position.x + w,
                    player.position.y + f64::from(player.dimensions.height),
                    player.position.z + w,
                ),
            );
            let ids: Vec<&'static str> = self.potions.effects.list.iter().map(|e| e.id).collect();
            self.potions.effects.clear();
            if !ids.is_empty() {
                self.effects_on_death(&ids, bounds, true, None, None);
            }
        }
        // The omens act from inside the effect tick (BadOmenMobEffect,
        // RaidOmenMobEffect), as a content mod's effects do.
        let absorption_empty = self
            .player
            .as_ref()
            .is_some_and(|p| p.health.absorption() <= 0.0);
        let mut effects = std::mem::take(&mut self.potions.effects);
        let (actions, raid_omen_added) = effects.tick_with(
            &mut |e, t| {
                if !brewing::is_mod_effect(e.id) {
                    self.omen_tick(e)
                } else if self.mod_effect_tick(e.id, None, t, e.amplifier) {
                    OmenTick::Continue
                } else {
                    OmenTick::Remove
                }
            },
            absorption_empty,
        );
        self.potions.effects = effects;
        if raid_omen_added {
            self.raid_omen_added();
        }
        for action in actions {
            self.apply_effect_action(action);
        }
        self.turtle_helmet_tick();
        self.apply_effect_status();
    }
    /// `Player.tick` -> `turtleHelmetTick`: with a turtle helmet on the head
    /// and the eyes out of the water, Water Breathing for 200 ticks (no
    /// particles, an icon).
    fn turtle_helmet_tick(&mut self) {
        let Some(p) = self.player.as_ref() else {
            return;
        };
        let eye_y = p.position.y + f64::from(p.dimensions.eye_height);
        if !p.health.dead_or_dying()
            && self.armor[0]
                .as_ref()
                .is_some_and(|s| &*s.item == "minecraft:turtle_helmet")
            && !self.eye_in_water(p.position.x, eye_y, p.position.z)
        {
            let mut effect = EffectInstance::new("water_breathing", 200, 0);
            effect.visible = false;
            self.potions.effects.add(effect);
        }
    }
    /// A client's own effects (`LivingEntity.tickEffects` on the client,
    /// `MobEffectInstance.tickClient`): they count down and blend, and the
    /// server removes them. Their modifiers and flags move the predicted
    /// player.
    pub(super) fn tick_client_effects(&mut self) {
        client_tick_effects(&mut self.potions.effects, &mut self.sculk.darkness);
        self.apply_effect_status();
    }
    /// Add an active effect to the player and update attributes / absorption.
    pub(super) fn add_player_effect(&mut self, effect: EffectInstance) -> bool {
        let id = effect.id;
        let amp = effect.amplifier;
        let new = self.potions.effects.get(id).is_none();
        let changed = self.potions.effects.add(effect);
        self.apply_effect_status();
        if id == "absorption"
            && let Some(p) = self.player.as_mut()
        {
            let target = 4.0 * (amp + 1) as f32;
            let current = p.health.absorption();
            let _ = p.set_health(current.max(target), true);
        }
        self.mod_effect_added(id, None, amp, new);
        changed
    }
    /// `LivingEntity.addEffect` for a content mod's effect: its
    /// `onEffectAdded` when it is new, then its `onEffectStarted`, on a
    /// server. `entity` is a mob's id, None for the player.
    pub(super) fn mod_effect_added(
        &mut self,
        effect: &str,
        entity: Option<i32>,
        amplifier: i32,
        new: bool,
    ) {
        if self.remote.is_none() && brewing::is_mod_effect(effect) {
            if new {
                self.native_on_effect_added(effect, entity, amplifier);
            }
            self.native_mob_effect_added(effect, entity, amplifier);
        }
    }
    /// `MobEffectInstance.tickServer` for a content mod's effect: its
    /// `shouldApplyEffectTickThisTick`, then its `applyEffectTick`, which
    /// may end it. Whether it stays.
    fn mod_effect_tick(
        &self,
        effect: &str,
        entity: Option<i32>,
        tick_count: i32,
        amplifier: i32,
    ) -> bool {
        let mut apply = false;
        self.native_should_apply_effect_tick_this_tick(effect, tick_count, amplifier, &mut apply);
        let mut keep = true;
        if apply {
            self.native_apply_effect_tick(effect, self.dim.id(), entity, amplifier, &mut keep);
        }
        keep
    }
    /// The effects' attribute modifiers, armor protection and status flags
    /// on `self.player`.
    pub(super) fn apply_effect_status(&mut self) {
        let modifiers = self.potions.effects.modifiers();
        if modifiers != self.potions.applied
            && let Some(p) = self.player.as_mut()
        {
            for (attr, id, _, op) in &self.potions.applied {
                let _ = p.set_modifier_unclamped(attr, id, 0.0, op, false);
            }
            for (attr, id, amount, op) in &modifiers {
                let _ = p.set_modifier_unclamped(attr, id, *amount, op, true);
            }
            // onAttributeUpdated, once the batch settled: a lost health_boost.
            let _ = p.clamp_health_to_max();
            self.potions.applied = modifiers;
        }
        if let Some(p) = self.player.as_mut()
            && self.potions.effects.amplifier("absorption").is_none()
            && p.health.absorption() > 0.0
        {
            let _ = p.set_health(0.0, true);
        }
        // EnchantmentHelper.getDamageProtection per damage type, recomputed on armor change.
        let armor: Vec<Option<ItemStack>> = self.armor.to_vec();
        if !self
            .potions
            .protection_for
            .as_ref()
            .is_some_and(|(generation, cached)| {
                *generation == self.damage_tag_generation && cached == &armor
            })
        {
            let mut table = Vec::new();
            let e = &self.stations().enchantments;
            let mut random = horizon_core::random::LegacyRandom::new(0);
            for (_, def) in self.health_resources.damage.entries() {
                let ctx = horizon_client::enchant::EffectContext {
                    items: Some(self.items()),
                    damage_type: Some(&def.name),
                    this: Some("minecraft:player"),
                    ..Default::default()
                };
                let total: f32 = armor
                    .iter()
                    .flatten()
                    .map(|s| {
                        e.modify_value(
                            Some(s),
                            "minecraft:damage_protection",
                            &ctx,
                            &mut random,
                            0.0,
                        )
                    })
                    .sum();
                if total > 0.0 {
                    table.push((def.name.clone(), total));
                }
            }
            self.potions.protection_for = Some((self.damage_tag_generation, armor));
            if let Some(p) = self.player.as_mut() {
                p.status.protection = table;
            }
        }
        let mut status = self.potions.effects.status();
        if let Some(p) = self.player.as_mut() {
            status.protection = std::mem::take(&mut p.status.protection);
            p.status = status;
        }
    }
    /// The players a thrown potion can hit (`Projectile.canHitEntity`): the
    /// host and the guests, but not a spectator or a dead one.
    fn thrown_player_targets(&self) -> Vec<(Who, Aabb)> {
        let mut targets = Vec::new();
        if let Some(p) = self.player_view()
            && p.alive
            && !self.spectator()
        {
            targets.push((Who::Player, p.bounds));
        }
        targets.extend(self.lan_projectile_targets());
        targets
    }
    /// The thrower's vehicle tree as `Projectile` sees it
    /// (`owner.getRootVehicle().getSelfAndPassengers()`): the players in it (the
    /// thrower and who shares their vehicle), the mob that is the vehicle, and
    /// the boxes of all of them. Until the potion has left it, none can be hit
    /// (`canHitEntity`: `isPassengerOfSameVehicle`) and any one near keeps it
    /// from leaving (`isOutsideOwnerCollisionRange`).
    fn thrown_ridden(
        &self,
        owner: Option<Who>,
        players: &[(Who, Aabb)],
    ) -> (Vec<Who>, Option<u32>, Vec<Aabb>) {
        let Some(owner) = owner else {
            return (Vec::new(), None, Vec::new());
        };
        let vehicle_of = |who: Who| match who {
            Who::Player => self.riding,
            Who::Mob(id) => self
                .lan
                .as_ref()
                .and_then(|h| h.hub.guests.iter().find(|g| g.entity_id as u32 == id))
                .and_then(|g| g.vehicle),
        };
        let vehicle = vehicle_of(owner);
        let mut who = vec![owner];
        let mut boxes = Vec::new();
        for (w, b) in players {
            if *w == owner || (vehicle.is_some() && vehicle_of(*w) == vehicle) {
                if *w != owner {
                    who.push(*w);
                }
                boxes.push(*b);
            }
        }
        if let Some(v) = vehicle {
            if let Some(m) = self.mobs.iter().find(|m| m.id == v) {
                boxes.push(m.bounds());
            }
            if let Some(b) = self.boats.iter().find(|b| b.id == v) {
                boxes.push(b.bounds());
            }
        }
        (who, vehicle, boxes)
    }
    /// `ThrowableProjectile.tick` for the potions in flight: the motion, then
    /// the first block, mob or player the step meets
    /// (`ProjectileUtil.getHitResultOnMoveVector`), where the potion splashes
    /// (`Projectile.onHit`). Its thrower is not met until it has left them
    /// (`Projectile.leftOwner`, checked before the move like `Projectile.tick`),
    /// nor anything else in their vehicle tree.
    fn tick_thrown_potions(&mut self) {
        let mut thrown = std::mem::take(&mut self.potions.thrown);
        let players = if thrown.is_empty() {
            Vec::new()
        } else {
            self.thrown_player_targets()
        };
        let mut landed = Vec::new();
        thrown.retain_mut(|t| {
            t.age += 1;
            // Projectile.tick: whether it has left its thrower's vehicle tree,
            // before it moves.
            let owner = self.shooter_who(t.thrower, t.guest);
            let (ridden, vehicle, boxes) = self.thrown_ridden(owner, &players);
            if !t.left_owner {
                t.left_owner = thrown_left_owner(&boxes, t.position, t.velocity);
            }
            let skip: &[Who] = if t.left_owner { &[] } else { &ridden };
            t.previous = t.position;
            self.thrown_potion_motion(t);
            let next = Vec3::new(
                t.position.x + t.velocity.x,
                t.position.y + t.velocity.y,
                t.position.z + t.velocity.z,
            );
            // Hit a block along the step (sampled), a mob, a player, or fell out
            // of the world.
            let margin = thrown_margin(t.age);
            let steps = 4;
            let mut hit = None;
            for i in 1..=steps {
                let f = f64::from(i) / f64::from(steps);
                let p = Vec3::new(
                    t.position.x + t.velocity.x * f,
                    t.position.y + t.velocity.y * f,
                    t.position.z + t.velocity.z * f,
                );
                let state =
                    self.world
                        .block(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
                let mob = self
                    .mobs
                    .iter()
                    .find(|m| {
                        m.alive()
                            && (t.left_owner || Some(m.id) != vehicle)
                            && (m.position.x - p.x).abs() < m.kind.width / 2.0 + 0.125
                            && (m.position.z - p.z).abs() < m.kind.width / 2.0 + 0.125
                            && p.y >= m.position.y
                            && p.y <= m.position.y + m.kind.height
                    })
                    .map(|m| m.bounds());
                // A player (`canHitEntity`: not the thrower before it has left
                // them), the box grown by the 0.3 pick margin.
                let player = thrown_player_at(&players, skip, p, margin).map(|(_, b)| *b);
                if self.res.facts().get(state).full_collision || mob.is_some() || player.is_some() {
                    // A block hit has the face it came in by
                    // (`onHitBlock`); an entity hit has none.
                    let block = (mob.is_none() && player.is_none())
                        .then(|| thrown_block_hit(t.position, p, t.velocity));
                    // `ThrowableProjectile.tick` puts the projectile at the hit
                    // location (`hitResult.getLocation()`) before `onHit`: the
                    // entity box entry or the block face, not the mob's feet.
                    let entity = mob.or(player);
                    let at = match entity {
                        Some(bounds) => {
                            thrown_entity_hit(&bounds, t.position, next, margin, p)
                        }
                        None => {
                            let cell = [
                                p.x.floor() as i32,
                                p.y.floor() as i32,
                                p.z.floor() as i32,
                            ];
                            let shape = self.block_collision_shape(cell);
                            let position = BlockPos::new(cell[0], cell[1], cell[2]);
                            shape
                                .clip(t.position, next, position)
                                .map(|hit| hit.location)
                                .unwrap_or(p)
                        }
                    };
                    hit = Some((at, entity.is_some(), block));
                    break;
                }
            }
            if let Some((at, entity_hit, block)) = hit {
                landed.push((
                    t.stack.clone(),
                    at,
                    entity_hit.then_some(at),
                    block,
                    t.age,
                    t.owner.clone(),
                    t.guest,
                ));
                return false;
            }
            t.position = next;
            let bounds = Aabb::new(
                next.add_vector(Vec3::new(-0.125, 0.0, -0.125)),
                next.add_vector(Vec3::new(0.125, 0.25, 0.125)),
            );
            self.entity_powder_snow_particles(t.previous, next, bounds, t.velocity, false);
            t.age < 1200 && t.position.y > -128.0
        });
        self.potions.thrown = thrown;
        for (stack, at, mob, block, age, owner, guest) in landed {
            // Projectile.onHit (super.onHit of AbstractThrownPotion): a block
            // is heard at its centre, an entity at the hit.
            let heard = if let Some((cell, _)) = block {
                [
                    f64::from(cell[0]) + 0.5,
                    f64::from(cell[1]) + 0.5,
                    f64::from(cell[2]) + 0.5,
                ]
            } else {
                [at.x, at.y, at.z]
            };
            let thrower = owner.is_some().then_some(Who::Player);
            self.projectile_event("minecraft:projectile_land", thrower, heard);
            let item = stack.item.to_string();
            // A potion a dispenser threw has nobody to name.
            let owner = PotionOwner {
                player: owner.is_some(),
                name: owner,
                attacker: None,
                guest,
            };
            self.splash(&stack, at, mob, block, age, &owner);
            if item != "minecraft:experience_bottle" {
                self.native_potion_splash(&item, [at.x, at.y, at.z]);
            }
        }
    }
    /// The live owner (`PotionCloud.owner`/`guest`) as the UUID an
    /// `AreaEffectCloud` saves as `Owner`, falling back to the UUID it was
    /// loaded with while the owner is not in this game.
    pub(super) fn cloud_owner_uuid(
        &mut self,
        owner: Option<Who>,
        guest: Option<u32>,
        saved: Option<[i32; 4]>,
    ) -> Option<[i32; 4]> {
        match owner {
            Some(Who::Player) => {
                if let Some(conn) = guest {
                    let uuid = self
                        .lan
                        .as_ref()
                        .and_then(|host| host.hub.guest(conn).map(|g| g.uuid))
                        .or_else(|| {
                            (self.lan_acting == Some(conn))
                                .then_some(self.lan_acting_uuid)
                                .flatten()
                        });
                    return uuid
                        .map(horizon_client::lan::playerdata::uuid_ints)
                        .or(saved);
                }
                Some(self.level.ensure_player_uuid())
            }
            Some(Who::Mob(id)) if id != 0 => Some(self.uuid_for(id)),
            _ => saved,
        }
    }
    /// The player, guest or mob a saved `AreaEffectCloud.Owner` UUID names,
    /// when it is in this game.
    fn resolve_cloud_owner(&self, owner: Option<[i32; 4]>) -> (Option<Who>, Option<u32>) {
        let Some(uuid) = owner else {
            return (None, None);
        };
        let ints = horizon_client::lan::playerdata::uuid_ints;
        let guest = self.lan.as_ref().and_then(|host| {
            host.hub
                .guests
                .iter()
                .find(|g| ints(g.uuid) == uuid)
                .map(|g| g.conn)
        });
        if let Some(conn) = guest {
            return (Some(Who::Player), Some(conn));
        }
        let acting = self.lan_acting_uuid.map(ints) == Some(uuid)
            || self.level.player_uuid == Some(uuid)
            || horizon_client::entity_nbt::player_uuid() == uuid;
        if acting {
            return (Some(Who::Player), None);
        }
        (self.mob_by_uuid(uuid).map(Who::Mob), None)
    }
    /// `AreaEffectCloud.readAdditionalSaveData`: loaded clouds join the same
    /// simulation as lingering potions, with their own timing and potion data.
    /// The caller retains their UUID and original compound for command queries.
    pub(super) fn load_potion_cloud(&mut self, tag: &Tag) -> Option<u32> {
        let template = read_cloud_template(tag)?;
        let (owner, guest) = self.resolve_cloud_owner(template.owner_uuid);
        let id = self.take_entity_id();
        let cloud = template.into_breath(id, owner, guest, Vec::new());
        self.breath_clouds.push(cloud);
        Some(id)
    }
    /// `AreaEffectCloud.readAdditionalSaveData` for `/data merge entity` on a
    /// live cloud: every modeled field is reclassified from `tag`, keeping
    /// the cloud's id and its victims (vanilla's read does not clear them).
    /// `Owner` updates `owner_uuid`; when it names the same UUID as before a
    /// potion cloud keeps its cached live owner/guest (vanilla does not clear
    /// the cached owner), and when it changes the new UUID is resolved in this
    /// game (a cleared or unknown owner clears them).
    pub(super) fn apply_potion_cloud(&mut self, id: u32, tag: &Tag) -> bool {
        let Some(template) = read_cloud_template(tag) else {
            return false;
        };
        let Some(i) = self.breath_clouds.iter().position(|c| c.id == id) else {
            return false;
        };
        let old = &self.breath_clouds[i];
        let old_owner_uuid = old.owner_uuid;
        let old_victims = match &old.potion {
            Some(p) => p.victims.clone(),
            None => old.victims.clone(),
        };
        let (owner, guest) = match old.potion.as_ref() {
            Some(p) if template.owner_uuid == old_owner_uuid => (p.owner, p.guest),
            _ => self.resolve_cloud_owner(template.owner_uuid),
        };
        self.breath_clouds[i] = template.into_breath(id, owner, guest, old_victims);
        true
    }
    /// `AreaEffectCloud.tick` for every cloud: the client tick's particles and
    /// the server tick. 1.21.5 ages every cloud in every dimension, whether or
    /// not it holds a potion; this is the one owner of `age` and expiry, and
    /// `dragon::tick_breath` reads the age it advances for the dragon clouds.
    fn tick_potion_clouds(&mut self) {
        if self.breath_clouds.is_empty() {
            return;
        }
        let players: Vec<FightPlayer> = if self.breath_clouds.iter().any(|c| c.potion.is_some()) {
            self.fight_players()
                .into_iter()
                .filter(|p| p.alive)
                .collect()
        } else {
            Vec::new()
        };
        let mut clouds = std::mem::take(&mut self.breath_clouds);
        clouds.retain_mut(|c| {
            c.age = c.age.wrapping_add(1);
            if breath_expired_with_wait(c.age, c.wait_time, c.duration) {
                return false;
            }
            c.potion.is_none() || self.tick_potion_cloud(c, &players)
        });
        self.breath_clouds.append(&mut clouds);
    }
    /// `AreaEffectCloud.serverTick`: configured lifetime/radius changes and
    /// five-tick doses, with each victim's configured reapplication delay.
    /// The shared tick has already advanced `age` and checked the duration.
    /// False once the cloud is gone.
    fn tick_potion_cloud(&mut self, c: &mut Breath, players: &[FightPlayer]) -> bool {
        let Some(potion) = c.potion.as_mut() else {
            return true;
        };
        let waiting = c.age < potion.settings.wait_time;
        cloud_client_tick(
            &mut self.particles,
            c.at,
            c.radius,
            waiting,
            &potion.particle(),
        );
        if waiting {
            return true;
        }
        if potion.radius_per_tick != 0.0 {
            c.radius += potion.radius_per_tick;
            if c.radius < 0.5 {
                return false;
            }
            c.radius = c.radius.clamp(0.0, 32.0);
        }
        if c.age % 5 != 0 {
            return true;
        }
        potion.victims.retain(|(_, until)| c.age < *until);
        if potion.effects.is_empty() {
            potion.victims.clear();
            return true;
        }
        let r = f64::from(c.radius);
        let area = Aabb::new(
            Vec3::new(c.at[0] - r, c.at[1], c.at[2] - r),
            Vec3::new(c.at[0] + r, c.at[1] + 0.5, c.at[2] + r),
        );
        let mut inside = Vec::new();
        for p in players.iter().filter(|p| p.bounds.intersects(area)) {
            inside.push((Victim::Player(p.who), p.position.x, p.position.z));
        }
        let effects = potion.effects.clone();
        let tags = &self.stations().enchantments.entity_tags;
        // Only mobs that at least one of the cloud's effects can affect are
        // taken (`allEffects.stream().anyMatch(entity::canBeAffected)`), so
        // the others neither become victims nor use up its radius.
        for m in self.mobs.iter().filter(|m| {
            m.alive()
                && m.bounds().intersects(area)
                && effects
                    .iter()
                    .any(|(id, ..)| mob_can_be_affected(tags, &m.kind.id, id))
        }) {
            inside.push((Victim::Mob(m.id), m.position.x, m.position.z));
        }
        for (victim, x, z) in inside {
            let (dx, dz) = (x - c.at[0], z - c.at[2]);
            if potion.victims.iter().any(|(v, _)| *v == victim)
                || dx * dx + dz * dz > f64::from(c.radius * c.radius)
            {
                continue;
            }
            potion.victims.push((
                victim,
                c.age.wrapping_add(potion.settings.reapplication_delay),
            ));
            self.cloud_affect(
                victim,
                &effects,
                (
                    &potion.hidden,
                    &potion.ambient,
                    potion.settings.duration_scale,
                ),
                c.at,
                &potion.source,
                (potion.owner, potion.guest),
            );
            if potion.settings.radius_on_use != 0.0 {
                c.radius += potion.settings.radius_on_use;
                if c.radius < 0.5 {
                    return false;
                }
                c.radius = c.radius.clamp(0.0, 32.0);
            }
            if potion.settings.duration_on_use != 0 && c.duration != -1 {
                c.duration = c.duration.wrapping_add(potion.settings.duration_on_use);
                if c.duration <= 0 {
                    return false;
                }
            }
        }
        true
    }
    /// `Creeper.spawnLingeringCloud`: an `AreaEffectCloud` of radius 2.5, wait time 10, duration 300,
    /// shrinking by `-radius / duration` a tick and by 0.5 for each entity it affects, applying
    /// the creeper's effects at 0.25 of their remaining duration.
    pub(super) fn spawn_creeper_cloud(
        &mut self,
        at: [f64; 3],
        effects: Vec<(&'static str, i32, i32)>,
        hidden: Vec<&'static str>,
        ambient: Vec<&'static str>,
        color: u32,
    ) {
        let id = self.take_entity_id();
        self.breath_clouds.push(Breath {
            id,
            at,
            radius: 2.5,
            age: 0,
            duration: 300,
            dragon_cloud: None,
            wait_time: CloudSettings::lingering().wait_time,
            radius_per_tick: -2.5 / 300.0,
            victims: Vec::new(),
            potion: Some(PotionCloud {
                settings: CloudSettings::lingering(),
                effects,
                hidden,
                ambient,
                radius_per_tick: -2.5 / 300.0,
                color,
                victims: Vec::new(),
                source: Text::translate("entity.minecraft.area_effect_cloud", &[]),
                owner: None,
                guest: None,
                potion_contents: None,
            }),
            owner_uuid: None,
            particle: None,
        });
    }
    /// What a cloud puts on one entity: instant effects at half strength
    /// (`applyInstantaneousEffect` with 0.5), the others at the cloud's duration
    /// scale (`PotionContents.forEachEffect`).
    fn cloud_affect(
        &mut self,
        victim: Victim,
        effects: &[(&'static str, i32, i32)],
        (hidden, ambient, duration_scale): (&[&'static str], &[&'static str], f32),
        at: [f64; 3],
        source: &Text,
        (owner, guest): (Option<Who>, Option<u32>),
    ) {
        // `indirectMagic(cloud, owner)` names the cloud in the death message
        // (it gives no kill credit).
        let cloud_owner = PotionOwner {
            name: Some(source.clone()),
            ..Default::default()
        };
        // MobEffectInstance.withScaledDuration: floor(duration * scale), at least 1; an infinite
        // effect stays infinite.
        let scaled = |duration| horizon_client::effects::scaled_duration(duration, duration_scale);
        match victim {
            Victim::Player(who) => self.as_fight_player(who, |g| {
                for (id, duration, amp) in effects {
                    let Some(e) = brewing::effect(id) else {
                        continue;
                    };
                    if e.instant {
                        if let Some(a) = horizon_client::effects::instant(id, *amp, 0.5) {
                            g.apply_indirect_effect_action(a, &cloud_owner);
                        }
                    } else {
                        let mut instance = EffectInstance::new(e.id, scaled(*duration), *amp);
                        instance.visible = !hidden.contains(id);
                        instance.ambient = ambient.contains(id);
                        g.add_player_effect(instance);
                    }
                }
            }),
            Victim::Mob(mob) => {
                let Some(i) = self.mobs.iter().position(|m| m.id == mob) else {
                    return;
                };
                // Undead invert healing and harming.
                let tags = &world_stations!(self).enchantments.entity_tags;
                let inverted = tags
                    .get("minecraft:inverted_healing_and_harm")
                    .is_some_and(|t| t.contains(&self.mobs[i].kind.id));
                for (id, duration, amp) in effects {
                    let tags = &world_stations!(self).enchantments.entity_tags;
                    // A mod's `onEffectAdded` may have changed the mobs.
                    let Some(m) = self.mobs.iter_mut().find(|m| m.id == mob) else {
                        return;
                    };
                    match *id {
                        "instant_damage" | "instant_health" => {
                            let amount = |base: i32| {
                                (0.5 * f64::from(base.wrapping_shl(*amp as u32)) + 0.5) as i32
                                    as f32
                            };
                            if (*id == "instant_damage") != inverted {
                                // HealOrHarmMobEffect.applyInstantaneousEffect: indirectMagic(cloud, owner).
                                let source = Damage::indirect_magic(owner, at);
                                if m.damage_by(amount(6), source, "minecraft:area_effect_cloud")
                                    && owner == Some(Who::Player)
                                {
                                    self.last_hurt_by_player.insert(mob, guest);
                                }
                            } else {
                                m.heal(amount(4));
                            }
                        }
                        _ => {
                            // `LivingEntity.addEffect` refuses what the mob
                            // cannot be affected by.
                            if mob_can_be_affected(tags, &m.kind.id, id)
                                && let Some(name) = mob_effect_id(id)
                            {
                                let new = !m.has_effect(name);
                                m.add_effect_with(
                                    name,
                                    scaled(*duration),
                                    *amp,
                                    ambient.contains(id),
                                    !hidden.contains(id),
                                );
                                self.mod_effect_added(name, Some(mob as i32), *amp, new);
                            }
                        }
                    }
                }
            }
        }
    }
    /// `ThrowableProjectile.tick`'s `applyGravity` and `applyInertia`, which
    /// come before the move: gravity 0.05 (0.07 for an experience bottle),
    /// then drag 0.99 (0.8 in water).
    fn thrown_potion_motion(&self, t: &mut ThrownPotion) {
        let gravity = if &*t.stack.item == "minecraft:experience_bottle" {
            0.07
        } else {
            0.05
        };
        let at = t.position;
        let water = self
            .res
            .facts()
            .get(self.world.block(
                at.x.floor() as i32,
                at.y.floor() as i32,
                at.z.floor() as i32,
            ))
            .fluid
            == horizon_client::blocks::Fluid::Water;
        let inertia = if water { 0.8 } else { 0.99 };
        t.velocity = Vec3::new(
            t.velocity.x * inertia,
            (t.velocity.y - gravity) * inertia,
            t.velocity.z * inertia,
        );
    }
    /// `ThrowableProjectile.tick` on a server's client: it falls and moves
    /// by itself between the server's updates and stops at a block; only
    /// the server breaks it.
    pub(super) fn step_remote_thrown(&mut self) {
        let mut thrown = std::mem::take(&mut self.potions.thrown);
        for t in &mut thrown {
            t.previous = t.position;
            t.age += 1;
            self.thrown_potion_motion(t);
            let next = Vec3::new(
                t.position.x + t.velocity.x,
                t.position.y + t.velocity.y,
                t.position.z + t.velocity.z,
            );
            let state = self.world.block(
                next.x.floor() as i32,
                next.y.floor() as i32,
                next.z.floor() as i32,
            );
            if self.res.facts().get(state).full_collision {
                t.velocity = Vec3::ZERO;
            } else {
                t.position = next;
            }
        }
        self.potions.thrown = thrown;
    }
    /// `ThrownItemRenderer` for thrown splash and lingering potions and
    /// experience bottles: the item (GROUND) facing the camera at scale 1,
    /// lit at the light probe (the eye, 0.85 of the 0.25 height).
    pub(super) fn thrown_potion_geometry(
        &self,
        camera: glam::DVec3,
        alpha: f64,
        out: &mut Vec<Vertex>,
    ) {
        let orientation = glam::Mat4::from_quat(self.camera_orientation());
        for t in &self.potions.thrown {
            let previous = glam::DVec3::new(t.previous.x, t.previous.y, t.previous.z);
            let position = glam::DVec3::new(t.position.x, t.position.y, t.position.z);
            // ThrowableProjectile.shouldRenderAtSqrDistance: hidden for its
            // first two ticks within 3.5 blocks (not in the thrower's face).
            if t.age < 2 && position.distance_squared(camera) < 12.25 {
                continue;
            }
            if !self.standing_entity_in_view(
                camera,
                super::entity_culling::at(t.previous),
                super::entity_culling::at(t.position),
                alpha,
                0.25,
                0.25,
                64.0,
                0.0,
            ) {
                continue;
            }
            let p = previous.lerp(position, alpha);
            let owner = owner_at(p.to_array(), 0.0, &t.stack.item);
            let state = self.resolve_item(&t.stack, DisplayContext::Ground, Some(&owner), 0);
            if state.is_empty() {
                continue;
            }
            let pose = glam::Mat4::from_translation((p - camera).as_vec3()) * orientation;
            let light = self.world.light(
                p.x.floor() as i32,
                (p.y + 0.2125).floor() as i32,
                p.z.floor() as i32,
            );
            self.submit_item_world(&state, pose, vertex_light(light), out);
        }
    }
    /// `HealOrHarmMobEffect.applyInstantaneousEffect` with a source (a
    /// potion or a cloud): indirectMagic, not plain magic, credited to the
    /// mob that threw it when there is one.
    fn apply_indirect_effect_action(&mut self, a: EffectAction, owner: &PotionOwner) {
        let a = match a {
            EffectAction::Hurt("minecraft:magic", amount) => {
                match (owner.attacker, &owner.name) {
                    (Some(id), Some(name)) => {
                        self.note_named_attacker("minecraft:indirect_magic", id, name.clone())
                    }
                    _ => {
                        let name = owner.name.clone().unwrap_or_else(|| {
                            Text::translate("entity.minecraft.splash_potion", &[])
                        });
                        self.note_direct_entity("minecraft:indirect_magic", name);
                    }
                }
                EffectAction::Hurt("minecraft:indirect_magic", amount)
            }
            a => a,
        };
        self.apply_effect_action(a);
    }
    /// A splash potion's effects on the player in place, by their distance.
    fn splash_on_player(
        &mut self,
        effects: &'static [(&'static str, i32, i32)],
        at: Vec3,
        age: u32,
        owner: &PotionOwner,
    ) {
        if let Some(p) = self.player.as_ref() {
            let w = f64::from(p.dimensions.width) / 2.0;
            let bounds = Aabb::new(
                Vec3::new(p.position.x - w, p.position.y, p.position.z - w),
                Vec3::new(
                    p.position.x + w,
                    p.position.y + f64::from(p.dimensions.height),
                    p.position.z + w,
                ),
            );
            if let Some(d2) = splash_distance_sqr(at, age, bounds) {
                let intensity = 1.0 - d2.sqrt() / 4.0;
                for (id, duration, amp) in effects {
                    let instant = brewing::effect(id).is_some_and(|e| e.instant);
                    if instant {
                        if let Some(a) = horizon_client::effects::instant(id, *amp, intensity) {
                            self.apply_indirect_effect_action(a, owner);
                        }
                    } else {
                        let d = (intensity * f64::from(*duration) + 0.5) as i32;
                        if d > 20
                            && let Some(e) = brewing::effect(id)
                        {
                            self.add_player_effect(EffectInstance::new(e.id, d, *amp));
                        }
                    }
                }
            }
        }
    }
    /// `Projectile.getOwner` of a thrown potion, as [`splash`](Self::splash)
    /// names it: a player's, a mob's (a witch keeps the kill credit), or
    /// nobody's (a dispenser's, a summoned potion's).
    pub(super) fn potion_owner(&self, owner: Option<Who>) -> PotionOwner {
        match owner {
            Some(Who::Player) => PotionOwner {
                name: Some(self.player_display_text()),
                attacker: None,
                player: true,
                guest: self.lan_acting,
            },
            Some(Who::Mob(id)) => PotionOwner {
                name: self.mob_display_name(id),
                attacker: Some(id),
                player: false,
                guest: None,
            },
            None => PotionOwner::default(),
        }
    }
    /// `AbstractThrownPotion.onHit` with `ThrownSplashPotion.onHitAsPotion`, or
    /// `ThrownLingeringPotion.onHitAsPotion` for a lingering potion, read from
    /// the stack's `potion_contents`; `at` is the projectile's hit location
    /// (`hitResult.getLocation()`), `hit` the block and face it hit, `age` its
    /// age. `_mob` is kept for callers that pass the hit entity's feet; the
    /// cloud and splash sit at `at`.
    pub(super) fn splash(
        &mut self,
        stack: &ItemStack,
        at: Vec3,
        _mob: Option<Vec3>,
        hit: Option<([i32; 3], Direction)>,
        age: u32,
        owner: &PotionOwner,
    ) {
        let block = [at.x, at.y, at.z].map(|v| v.floor() as i32);
        if &*stack.item == "minecraft:experience_bottle" {
            // ThrownExperienceBottle.onHit: the water-coloured splash (level
            // event 2002 plays its sound too in 1.21.5) and 3 to 11 experience.
            self.level_event_at(2002, block, 0xFF38_5DC6u32 as i32);
            let r = &mut self.world.random;
            let value = 3 + r.next_int_bound(5).unwrap_or(0) + r.next_int_bound(5).unwrap_or(0);
            self.spawn_orbs([at.x, at.y, at.z], value as u32);
            self.native_exp_bottle([at.x, at.y, at.z], value as u32);
            return;
        }
        // Projectile.onHit calls onHitBlock first, then the potion's
        // affectEntitiesAround; both read the stack's `potion_contents`.
        if let Some((cell, face)) = hit {
            self.potion_hit_block(stack, cell, face);
        }
        self.affect_entities_around(stack, at, owner.player);
        let lingering = &*stack.item == "minecraft:lingering_potion";
        // AbstractThrownPotion.onHit: level event 2007 for a potion with
        // instant effects, 2002 otherwise; 1.21.5's handler plays the
        // splash sound along with the particles.
        let potion = stack.potion().and_then(brewing::potion);
        let instant = potion.is_some_and(|d| {
            d.effects
                .iter()
                .any(|(id, ..)| brewing::effect(id).is_some_and(|e| e.instant))
        });
        let color = brewing::potion_color(stack.potion());
        self.level_event_at(if instant { 2007 } else { 2002 }, block, color as i32);
        // AbstractThrownPotion.affectEntitiesAround: a water potion (the only
        // #rehydrates_axolotls) refills the air of the axolotls in the
        // projectile's box inflated by 4, 2 and 4 (Axolotl.rehydrate, 1800).
        if stack.potion() == Some("minecraft:water") {
            let (lo, hi) = (
                [at.x - 0.125 - 4.0, at.y - 2.0, at.z - 0.125 - 4.0],
                [at.x + 0.125 + 4.0, at.y + 0.25 + 2.0, at.z + 0.125 + 4.0],
            );
            for m in self
                .mobs
                .iter_mut()
                .filter(|m| m.species() == horizon_client::mobs::Species::Axolotl && !m.removed)
            {
                let (w, h, _) = m.dims();
                let half = w / 2.0;
                let (x, y, z) = (m.position.x, m.position.y, m.position.z);
                if x - half < hi[0]
                    && x + half > lo[0]
                    && y < hi[1]
                    && y + h > lo[1]
                    && z - half < hi[2]
                    && z + half > lo[2]
                {
                    m.air = (m.air + 1800).min(horizon_client::mobs::axolotl::MAX_AIR);
                }
            }
        }
        let Some(def) = potion else {
            return;
        };
        if lingering {
            // The cloud sits at the hit location (`ThrownLingeringPotion` uses
            // the projectile's position); radius 3, wait 10, 600 ticks,
            // shrinking to nothing, and a potion with no effects leaves none.
            if !def.effects.is_empty() {
                let id = self.take_entity_id();
                let owner_uuid = self.cloud_owner_uuid(owner.who(), owner.guest, None);
                self.breath_clouds.push(Breath {
                    id,
                    at: [at.x, at.y, at.z],
                    radius: 3.0,
                    age: 0,
                    duration: 600,
                    dragon_cloud: None,
                    wait_time: LINGERING_WAIT,
                    radius_per_tick: -3.0 / 600.0,
                    victims: Vec::new(),
                    potion: Some(PotionCloud {
                        settings: CloudSettings::lingering(),
                        effects: def.effects.to_vec(),
                        hidden: Vec::new(),
                        ambient: Vec::new(),
                        radius_per_tick: -3.0 / 600.0,
                        color,
                        victims: Vec::new(),
                        source: owner.name.clone().unwrap_or_else(|| {
                            Text::translate("entity.minecraft.area_effect_cloud", &[])
                        }),
                        owner: owner.who(),
                        guest: owner.guest,
                        potion_contents: stack_potion_contents(stack),
                    }),
                    owner_uuid,
                    particle: None,
                });
            }
            return;
        }
        // Every player in range (`ThrownSplashPotion.applySplash` over
        // `LivingEntity`s, the players among them).
        self.for_each_player(|g| g.splash_on_player(def.effects, at, age, owner));
        // Mobs take the instant effects (undead invert healing and harming).
        let undead = &self.stations().enchantments.entity_tags;
        let mut hits = Vec::new();
        for (i, m) in self.mobs.iter().enumerate() {
            if m.alive()
                && let Some(d2) = splash_distance_sqr(at, age, m.bounds())
            {
                let inverted = undead
                    .get("minecraft:inverted_healing_and_harm")
                    .is_some_and(|t| t.contains(&m.kind.id));
                hits.push((i, 1.0 - d2.sqrt() / 4.0, inverted));
            }
        }
        for (i, intensity, inverted) in hits {
            for (id, duration, amp) in def.effects {
                let harm = match *id {
                    "instant_damage" => !inverted,
                    "instant_health" => inverted,
                    _ => {
                        // `Potion.applySplash`: timed effects last in
                        // proportion to how close the mob was.
                        let d = (intensity * f64::from(*duration) + 0.5) as i32;
                        if d > 20
                            && let Some(name) = mob_effect_id(id)
                        {
                            self.mobs[i].add_effect(name, d, *amp);
                        }
                        continue;
                    }
                };
                let m = &mut self.mobs[i];
                if harm {
                    // HealOrHarmMobEffect.applyInstantaneousEffect: indirectMagic(potion, owner).
                    let harm = (intensity * f64::from(6 << amp) + 0.5) as i32 as f32;
                    let source = Damage::indirect_magic(owner.who(), [at.x, at.y, at.z]);
                    if m.damage_by(harm, source, "minecraft:splash_potion") && owner.player {
                        let id = m.id;
                        self.last_hurt_by_player.insert(id, owner.guest);
                    }
                } else {
                    m.heal((intensity * f64::from(4 << amp) + 0.5) as i32 as f32);
                }
            }
        }
    }
    /// `Screen.showsActiveEffects`: the survival and creative inventories
    /// draw their own effect list when `EffectsInInventory.canSeeEffects`
    /// (32 or more pixels right of the screen).
    fn screen_shows_active_effects(&self, batch: &HudBatch) -> bool {
        let (ox, image_width) = match self.screen {
            Screen::Inventory
                if self.container.is_none() && self.craft_size == 2 && !self.mount_active() =>
            {
                (self.inventory_origin(batch).0, 176)
            }
            Screen::Creative => (
                Self::creative_origin(batch).0,
                horizon_client::creative::Creative::WIDTH as i32,
            ),
            _ => return false,
        };
        batch.width as i32 - (ox as i32 + image_width + 2) >= 32
    }
    /// `Hud.extractEffects`: icons top-right, beneficial row then harmful row;
    /// every screen but the inventories keeps them.
    pub(super) fn draw_effect_icons(&self, batch: &mut HudBatch) {
        if self.potions.effects.list.is_empty() || self.screen_shows_active_effects(batch) {
            return;
        }
        let icons: Vec<hud_overlays::EffectIcon> = self
            .potions
            .effects
            .list
            .iter()
            .map(hud_overlays::EffectIcon::from)
            .collect();
        let draws = hud_overlays::effects(batch.width as i32, false, &icons);
        hud_layout::paint(batch, &self.gui.atlas, &draws);
    }
    /// `EffectsInInventory`: panels to the right of survival/creative inventory.
    /// The caller draws the returned tooltip after every other tooltip.
    pub(super) fn draw_inventory_effects(
        &self,
        batch: &mut HudBatch,
        origin: (f32, f32),
        image_width: i32,
    ) -> Option<[(String, u32); 2]> {
        let panels = inventory_effects::panels(
            batch.width as i32,
            [origin.0 as i32, origin.1 as i32],
            image_width,
            &self.potions.effects.list,
            self.clock.rate(),
            &|key| self.pack.names.display_get(key),
            &|text| self.gui.atlas.font.width(text).ceil() as i32,
        );
        inventory_effects::paint(
            batch,
            &self.gui.atlas,
            &panels,
            [self.cursor.0 as i32, self.cursor.1 as i32],
        )
    }
    /// Effects saved in level.dat (`Player.active_effects`).
    pub(super) fn restore_effects(&mut self) {
        self.potions = PotionState::default();
        self.potions.effects = PlayerEffects::from_saved(&self.level.active_effects);
    }
    pub(super) fn effects_json(&self) -> serde_json::Value {
        serde_json::json!({
            "active": self.potions.effects.list.iter().map(|e| serde_json::json!({ "id": e.id, "duration": e.duration, "amplifier": e.amplifier })).collect::<Vec<_>>(),
            "thrown": self.potions.thrown.iter().map(|t| [t.position.x, t.position.y, t.position.z]).collect::<Vec<_>>(),
        })
    }
}

/// A mob's content mod effects tick in its own tick (`ai::tick_effects`).
impl horizon_client::mobs::ModEffectTicks for Game<'_> {
    fn tick_mod_effect(&self, effect: &str, mob: u32, tick_count: i32, amplifier: i32) -> bool {
        self.mod_effect_tick(effect, Some(mob as i32), tick_count, amplifier)
    }
}

/// `LivingEntity.tickEffects` on a client: each `MobEffectInstance.tickClient`
/// counts its effect down, then ticks its `BlendState`. The darkness effect's
/// is the fade `darkness_lighting` and `darkness_fog` draw; the integrated
/// level's `tick_sculk_entities` is not run for a server's client (#3393).
fn client_tick_effects(effects: &mut PlayerEffects, darkness: &mut (f32, f32)) {
    for e in &mut effects.list {
        e.tick_client();
    }
    *darkness = super::sculk::darkness_blend_tick(effects, *darkness);
}

#[cfg(test)]
mod tests {
    use super::super::sculk::darkness_blend_added;
    use super::*;
    use horizon_client::screen_effects::nausea_blend_added;

    /// `WitherBoss.canBeAffected` refuses only the wither effect: its `addEffect`
    /// refuses the rest, but a cloud of strength or healing still counts the boss
    /// as a victim (`AreaEffectCloud.serverTick` asks `canBeAffected`).
    #[test]
    fn a_cloud_still_counts_the_wither_as_a_victim() {
        let tags = std::collections::HashMap::new();
        for effect in ["strength", "instant_health"] {
            assert!(
                mob_can_be_affected(&tags, "minecraft:wither", effect),
                "{effect}"
            );
        }
        assert!(!mob_can_be_affected(&tags, "minecraft:wither", "wither"));
    }

    /// `AreaEffectCloud.readAdditionalSaveData` defaults and classification
    /// shared by chunk loading and `/data merge entity`: missing timing,
    /// radius (clamped to 0..32), particle (recoloured entity_effect), potion
    /// contents (full compound or bare string) and dragon clouds.
    #[test]
    fn a_loaded_cloud_reads_1_21_5_defaults_and_classifies_its_contents() {
        use horizon_client::save::{number, text};
        use horizon_world::nbt::Tag;

        // No keys: every saved field takes its vanilla default; the absent
        // particle becomes an entity_effect recoloured opaque black.
        let empty =
            read_cloud_template(&Tag::Compound(horizon_world::nbt::Compound::new())).unwrap();
        assert_eq!(empty.radius, 3.0);
        assert_eq!((empty.age, empty.duration, empty.wait_time), (0, -1, 20));
        assert_eq!(empty.radius_per_tick, 0.0);
        assert!(empty.potion.is_none() && empty.dragon_cloud.is_none());
        assert_eq!(empty.owner_uuid, None);
        let cloud = empty.into_breath(1, None, None, Vec::new());
        assert_eq!(cloud.at, [0.0, 0.0, 0.0]);
        assert_eq!(cloud.id, 1);
        assert!(cloud.potion.is_none());
        let particle = cloud.particle.unwrap();
        assert_eq!(
            text(particle.get("type")).as_deref(),
            Some("minecraft:entity_effect")
        );
        assert_eq!(number(particle.get("color")), Some(-16_777_216));

        let potion_tag = Tag::compound([
            (
                "Pos",
                Tag::List(
                    [1.5_f64, 64.0, -2.5]
                        .map(|v| Tag::Double(v.to_bits()))
                        .to_vec(),
                ),
            ),
            ("Age", Tag::Int(7)),
            ("Duration", Tag::Int(200)),
            ("WaitTime", Tag::Int(5)),
            ("ReapplicationDelay", Tag::Int(10)),
            ("DurationOnUse", Tag::Int(3)),
            ("RadiusOnUse", Tag::Float((-0.25f32).to_bits())),
            ("RadiusPerTick", Tag::Float((-0.01f32).to_bits())),
            ("Radius", Tag::Float(40.0f32.to_bits())),
            ("Owner", Tag::IntArray(vec![1, 2, 3, 4])),
            ("potion_duration_scale", Tag::Float(0.5f32.to_bits())),
            (
                "potion_contents",
                Tag::compound([
                    ("potion", Tag::String("minecraft:healing".into())),
                    ("custom_color", Tag::Int(123)),
                ]),
            ),
        ]);
        let template = read_cloud_template(&potion_tag).unwrap();
        assert_eq!(template.at, [1.5, 64.0, -2.5]);
        assert_eq!(template.radius, 32.0, "Radius clamps to 0..32");
        assert_eq!(
            (template.age, template.duration, template.wait_time),
            (7, 200, 5)
        );
        assert_eq!(template.radius_per_tick, -0.01_f32);
        assert_eq!(template.owner_uuid, Some([1, 2, 3, 4]));
        assert!(template.dragon_cloud.is_none());
        let p = template.potion.expect("potion contents classify as a potion");
        assert_eq!(p.color, 123);
        assert_eq!(p.settings.wait_time, 5);
        assert_eq!(p.settings.reapplication_delay, 10);
        assert_eq!(p.settings.duration_on_use, 3);
        assert_eq!(p.settings.radius_on_use, -0.25);
        assert_eq!(p.settings.duration_scale, 0.5);
        assert!(!p.effects.is_empty());
        assert_eq!(
            p.potion_contents,
            potion_tag.get("potion_contents").unwrap().clone()
        );

        // A bare potion id string is the codec alternative.
        let bare = Tag::compound([(
            "potion_contents",
            Tag::String("minecraft:healing".into()),
        )]);
        let template = read_cloud_template(&bare).unwrap();
        let p = template.potion.expect("a bare string is a potion");
        assert_eq!(
            text(p.potion_contents.get("potion")).as_deref(),
            Some("minecraft:healing")
        );

        // The dragon-breath particle with only instant_damage custom effects:
        // amplifier 1 or duration 1 is a fireball cloud, 0/0 is the flame one.
        let dragon = |amp: Option<i8>, duration: Option<i32>| {
            let mut effect = vec![(
                "id",
                Tag::String("minecraft:instant_damage".into()),
            )];
            if let Some(amp) = amp {
                effect.push(("amplifier", Tag::Byte(amp)));
            }
            if let Some(duration) = duration {
                effect.push(("duration", Tag::Int(duration)));
            }
            Tag::compound([
                (
                    "Particle",
                    Tag::compound([("type", Tag::String("minecraft:dragon_breath".into()))]),
                ),
                (
                    "potion_contents",
                    Tag::compound([("custom_effects", Tag::List(vec![Tag::compound(effect)]))]),
                ),
            ])
        };
        let fireball = read_cloud_template(&dragon(Some(1), Some(1))).unwrap();
        let cloud = fireball.into_breath(9, None, None, Vec::new());
        assert_eq!(
            cloud.dragon_cloud,
            Some(super::super::dragon::DragonCloud::Fireball)
        );
        assert!(cloud.potion.is_none());
        let flame = read_cloud_template(&dragon(None, None)).unwrap();
        let cloud = flame.into_breath(10, None, None, Vec::new());
        assert_eq!(
            cloud.dragon_cloud,
            Some(super::super::dragon::DragonCloud::Flame)
        );
        assert!(cloud.potion.is_none());
    }

    /// #5876: a potion thrown straight up from inside its thrower's box does
    /// not hit them while it climbs out, then hits them on the way down;
    /// another player in its path is hit at once.
    #[test]
    fn a_thrown_potion_hits_its_thrower_only_after_leaving_them() {
        // A player's box: 0.6 wide, 1.8 high, feet at the origin.
        let body = |x: f64| Aabb::new(Vec3::new(x - 0.3, 0.0, -0.3), Vec3::new(x + 0.3, 1.8, 0.3));
        let thrower = Who::Mob(1);
        let players = [(thrower, body(0.0)), (Who::Mob(2), body(5.0))];
        let ridden = [body(0.0)];
        let eye = Vec3::new(0.0, 1.52, 0.0);
        let up = Vec3::new(0.0, 0.5, 0.0);
        let m = thrown_margin(10);
        assert!((m - 0.3).abs() < 1e-12 && thrown_margin(1) == 0.0);
        // Thrown from the eye: still within a block of its thrower.
        assert!(!thrown_left_owner(&ridden, eye, up));
        assert!(thrown_player_at(&players, &[thrower], eye, m).is_none());
        // Without the gate the thrower's box does hold it.
        assert_eq!(
            thrown_player_at(&players, &[], eye, m).map(|t| t.0),
            Some(thrower)
        );
        // Four blocks up and rising: clear of the box grown by a block.
        let high = Vec3::new(0.0, 5.0, 0.0);
        assert!(thrown_left_owner(&ridden, high, up));
        // Falling back (left_owner now set), the thrower is hit at their head.
        let head = Vec3::new(0.0, 2.0, 0.0);
        assert_eq!(
            thrown_player_at(&players, &[], head, m).map(|t| t.0),
            Some(thrower)
        );
        // Another player is hit though the thrower has not left; a miss is none.
        let beside = Vec3::new(5.2, 1.0, 0.0);
        assert_eq!(
            thrown_player_at(&players, &[thrower], beside, m).map(|t| t.0),
            Some(Who::Mob(2))
        );
        assert!(thrown_player_at(&players, &[thrower], Vec3::new(2.5, 1.0, 0.0), m).is_none());
        // A passenger sharing the thrower's vehicle is skipped like the thrower.
        assert!(thrown_player_at(&players, &[thrower, Who::Mob(2)], beside, m).is_none());
        // The vehicle's box keeps it from leaving: a mount 2 blocks wide.
        let mount = Aabb::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0));
        let beside_mount = Vec3::new(1.9, 0.0, 0.0);
        assert!(thrown_left_owner(&[body(0.0)], beside_mount, up));
        assert!(!thrown_left_owner(&[body(0.0), mount], beside_mount, up));
        // No thrower (a dispenser's potion): it has left them already.
        assert!(thrown_left_owner(&[], eye, up));
    }

    /// A server's client (multiplayer and the default single player) fades
    /// the darkness effect in over its 22 blend ticks, holds it, and fades
    /// it out over the last 22 (#3393).
    #[test]
    fn a_servers_client_blends_the_darkness_effect() {
        let mut effects = PlayerEffects::default();
        effects.add(EffectInstance::new("darkness", 60, 0));
        let mut darkness = (0.0, 0.0);
        client_tick_effects(&mut effects, &mut darkness);
        assert_eq!(darkness, (0.0, 1.0 / 22.0), "the first tick fades in");
        for _ in 1..22 {
            client_tick_effects(&mut effects, &mut darkness);
        }
        assert!((darkness.1 - 1.0).abs() < 1e-5, "{darkness:?}");
        // 38 ticks left: full until 22 remain, then the fade out.
        for _ in 0..16 {
            client_tick_effects(&mut effects, &mut darkness);
        }
        assert_eq!(effects.get("darkness").map(|e| e.duration), Some(22));
        assert!(
            darkness.1 < darkness.0,
            "fading out at 22 left: {darkness:?}"
        );
        for _ in 0..21 {
            client_tick_effects(&mut effects, &mut darkness);
        }
        assert!(darkness.1.abs() < 1e-5, "{darkness:?}");
    }

    /// `ClientPacketListener.handleUpdateMobEffect`: a new darkness fades in
    /// when the server blends it; one sent unblended (joining, changing
    /// dimension) is at full strength at once.
    #[test]
    fn a_new_darkness_starts_blended_or_at_once() {
        let e = EffectInstance::new("darkness", 260, 0);
        assert_eq!(darkness_blend_added(&e, true), (0.0, 0.0));
        assert_eq!(darkness_blend_added(&e, false), (1.0, 1.0));
        let ending = EffectInstance::new("darkness", 10, 0);
        assert_eq!(darkness_blend_added(&ending, false), (0.0, 0.0));
        let infinite = EffectInstance::new("darkness", -1, 0);
        assert_eq!(darkness_blend_added(&infinite, false), (1.0, 1.0));
    }

    /// `ClientPacketListener.handleUpdateMobEffect`: a new nausea fades in
    /// when the server blends it; one sent unblended (joining, changing
    /// dimension) is at full strength at once, unless it is already within
    /// its blend-out ticks.
    #[test]
    fn a_new_nausea_starts_blended_or_at_once() {
        let e = EffectInstance::new("nausea", 600, 0);
        assert_eq!(nausea_blend_added(&e, true), (0.0, 0.0));
        assert_eq!(nausea_blend_added(&e, false), (1.0, 1.0));
        let ending = EffectInstance::new("nausea", 40, 0);
        assert_eq!(nausea_blend_added(&ending, false), (0.0, 0.0));
        let infinite = EffectInstance::new("nausea", -1, 0);
        assert_eq!(nausea_blend_added(&infinite, false), (1.0, 1.0));
    }

    /// `BottleItem.use`: collecting dragon's breath from an ender dragon's cloud (#8054).
    #[test]
    fn glass_bottle_collects_dragon_breath_from_dragon_cloud() {
        let player_box = Aabb::new(Vec3::new(-0.3, 64.0, -0.3), Vec3::new(0.3, 65.8, 0.3));
        let dragon = [1, 2, 3, 4];
        let mut clouds = vec![super::super::dragon::Breath {
            id: 1,
            at: [1.0, 64.0, 0.0],
            radius: 5.0,
            age: 0,
            duration: 200,
            dragon_cloud: Some(super::super::dragon::DragonCloud::Flame),
            wait_time: 20,
            radius_per_tick: 0.0,
            victims: Vec::new(),
            potion: None,
            owner_uuid: Some(dragon),
            particle: None,
        }];
        assert!(collect_dragon_breath(player_box, &mut clouds, Some(dragon)));
        assert_eq!(clouds[0].radius, 4.5);
        assert!(collect_dragon_breath(player_box, &mut clouds, Some(dragon)));
        assert_eq!(clouds[0].radius, 4.0);
        // No current dragon means no owner to match the cloud's.
        assert!(!collect_dragon_breath(player_box, &mut clouds, None));
    }

    /// `BottleItem.use`: clouds that are expired, ownerless, another owner's,
    /// or out of reach cannot be bottled (#8054).
    #[test]
    fn glass_bottle_ignores_non_dragon_or_expired_or_out_of_range_clouds() {
        let player_box = Aabb::new(Vec3::new(-0.3, 64.0, -0.3), Vec3::new(0.3, 65.8, 0.3));
        let dragon = [1, 2, 3, 4];
        let other = [5, 6, 7, 8];
        // Ownerless cloud.
        let mut non_dragon = vec![super::super::dragon::Breath {
            id: 1,
            at: [0.0, 64.0, 0.0],
            radius: 3.0,
            age: 0,
            duration: 600,
            dragon_cloud: None,
            wait_time: 20,
            radius_per_tick: 0.0,
            victims: Vec::new(),
            potion: None,
            owner_uuid: None,
            particle: None,
        }];
        assert!(!collect_dragon_breath(
            player_box,
            &mut non_dragon,
            Some(dragon)
        ));
        assert_eq!(non_dragon[0].radius, 3.0);

        // Another owner's dragon cloud.
        let mut other_owner = vec![super::super::dragon::Breath {
            id: 2,
            at: [0.0, 64.0, 0.0],
            radius: 5.0,
            age: 0,
            duration: 200,
            dragon_cloud: Some(super::super::dragon::DragonCloud::Flame),
            wait_time: 20,
            radius_per_tick: 0.0,
            victims: Vec::new(),
            potion: None,
            owner_uuid: Some(other),
            particle: None,
        }];
        assert!(!collect_dragon_breath(
            player_box,
            &mut other_owner,
            Some(dragon)
        ));
        assert_eq!(other_owner[0].radius, 5.0);

        // Lingering potion cloud (ownerless: not dragon-owned).
        let mut lingering = vec![super::super::dragon::Breath {
            id: 2,
            at: [0.0, 64.0, 0.0],
            radius: 3.0,
            age: 0,
            duration: 600,
            dragon_cloud: None,
            wait_time: 10,
            radius_per_tick: -3.0 / 600.0,
            victims: Vec::new(),
            potion: Some(PotionCloud {
                settings: CloudSettings::lingering(),
                effects: Vec::new(),
                hidden: Vec::new(),
                ambient: Vec::new(),
                radius_per_tick: -3.0 / 600.0,
                color: 0,
                victims: Vec::new(),
                source: Text::empty(),
                owner: None,
                guest: None,
                potion_contents: None,
            }),
            owner_uuid: None,
            particle: None,
        }];
        assert!(!collect_dragon_breath(
            player_box,
            &mut lingering,
            Some(dragon)
        ));
        assert_eq!(lingering[0].radius, 3.0);

        // Its last tick before the wait-shifted end still holds breath
        // (`tickCount - waitTime < duration`).
        let mut last = vec![super::super::dragon::Breath {
            id: 3,
            at: [0.0, 64.0, 0.0],
            radius: 5.0,
            age: 219,
            duration: 200,
            dragon_cloud: Some(super::super::dragon::DragonCloud::Flame),
            wait_time: 20,
            radius_per_tick: 0.0,
            victims: Vec::new(),
            potion: None,
            owner_uuid: Some(dragon),
            particle: None,
        }];
        assert!(collect_dragon_breath(player_box, &mut last, Some(dragon)));
        assert_eq!(last[0].radius, 4.5);

        // Expired cloud (`tickCount - waitTime >= duration`).
        let mut expired = vec![super::super::dragon::Breath {
            id: 3,
            at: [0.0, 64.0, 0.0],
            radius: 5.0,
            age: 220,
            duration: 200,
            dragon_cloud: Some(super::super::dragon::DragonCloud::Flame),
            wait_time: 20,
            radius_per_tick: 0.0,
            victims: Vec::new(),
            potion: None,
            owner_uuid: Some(dragon),
            particle: None,
        }];
        assert!(!collect_dragon_breath(player_box, &mut expired, Some(dragon)));
        assert_eq!(expired[0].radius, 5.0);

        // Out of horizontal reach: cloud at 10 blocks away with radius 1:
        // cloud X range [9.0, 11.0], player inflated X range [-2.3, 2.3] -> no overlap.
        let mut far = vec![super::super::dragon::Breath {
            id: 4,
            at: [10.0, 64.0, 0.0],
            radius: 1.0,
            age: 0,
            duration: 200,
            dragon_cloud: Some(super::super::dragon::DragonCloud::Flame),
            wait_time: 20,
            radius_per_tick: 0.0,
            victims: Vec::new(),
            potion: None,
            owner_uuid: Some(dragon),
            particle: None,
        }];
        assert!(!collect_dragon_breath(player_box, &mut far, Some(dragon)));
        assert_eq!(far[0].radius, 1.0);

        // Out of vertical reach: cloud at Y=64.0 (Y bounds [64.0, 64.5]),
        // player at Y=67.0 (inflated Y bounds [65.0, 70.8] does not reach 64.5).
        let high_player = Aabb::new(Vec3::new(-0.3, 67.0, -0.3), Vec3::new(0.3, 68.8, 0.3));
        let mut ground_cloud = vec![super::super::dragon::Breath {
            id: 5,
            at: [0.0, 64.0, 0.0],
            radius: 1.0,
            age: 0,
            duration: 200,
            dragon_cloud: Some(super::super::dragon::DragonCloud::Flame),
            wait_time: 20,
            radius_per_tick: 0.0,
            victims: Vec::new(),
            potion: None,
            owner_uuid: Some(dragon),
            particle: None,
        }];
        assert!(!collect_dragon_breath(
            high_player,
            &mut ground_cloud,
            Some(dragon)
        ));
        assert_eq!(ground_cloud[0].radius, 1.0);
    }

    #[test]
    fn glass_bottle_collects_the_fireball_cloud_and_respects_wait_time() {
        let player_box = Aabb::new(Vec3::new(-0.3, 64.0, -0.3), Vec3::new(0.3, 65.8, 0.3));
        let dragon = [7, 8, 9, 10];
        let mut clouds = vec![super::super::dragon::Breath {
            id: 1,
            at: [0.0, 64.0, 0.0],
            radius: 3.0,
            age: 0,
            duration: 600,
            dragon_cloud: Some(super::super::dragon::DragonCloud::Fireball),
            wait_time: 20,
            radius_per_tick: (7.0_f32 - 3.0_f32) / 600.0_f32,
            victims: Vec::new(),
            potion: None,
            owner_uuid: Some(dragon),
            particle: None,
        }];
        assert!(collect_dragon_breath(player_box, &mut clouds, Some(dragon)));
        assert_eq!(clouds[0].radius, 2.5);
        // WaitTime 20 shifts the 600 tick duration's expiry to age 620.
        clouds[0].age = 619;
        assert!(collect_dragon_breath(player_box, &mut clouds, Some(dragon)));
        clouds[0].age = 620;
        assert!(!collect_dragon_breath(player_box, &mut clouds, Some(dragon)));
    }

    /// `MobEffectInstance.CODEC` in id 1.21.5: amplifier 0 and duration 0 are
    /// omitted, ambient false and show_particles true are omitted, and
    /// show_icon is always written.
    #[test]
    fn potion_contents_tag_follows_the_1_21_5_effect_codec() {
        use horizon_client::save::{number, text};
        let cloud = PotionCloud {
            settings: CloudSettings::lingering(),
            effects: vec![("instant_damage", 1, 1), ("poison", 0, 0)],
            hidden: vec!["poison"],
            ambient: Vec::new(),
            radius_per_tick: 0.0,
            color: 0,
            victims: Vec::new(),
            source: Text::empty(),
            owner: None,
            guest: None,
            potion_contents: None,
        };
        let tag = cloud.potion_contents_tag().unwrap();
        let Some(Tag::List(effects)) = tag.get("custom_effects") else {
            panic!("custom_effects list");
        };
        assert_eq!(effects.len(), 2);
        let damage = &effects[0];
        assert_eq!(
            text(damage.get("id")).as_deref(),
            Some("minecraft:instant_damage")
        );
        assert_eq!(number(damage.get("amplifier")), Some(1));
        assert_eq!(number(damage.get("duration")), Some(1));
        assert!(damage.get("ambient").is_none());
        assert!(damage.get("show_particles").is_none());
        assert_eq!(number(damage.get("show_icon")), Some(1));
        let poison = &effects[1];
        assert_eq!(text(poison.get("id")).as_deref(), Some("minecraft:poison"));
        assert!(poison.get("amplifier").is_none());
        assert!(poison.get("duration").is_none());
        assert_eq!(number(poison.get("show_particles")), Some(0));
        assert_eq!(number(poison.get("show_icon")), Some(0));
    }

    /// A loaded or thrown cloud keeps its exact `potion_contents` compound
    /// (a potion id, colour, name or custom effects) through saving, rather
    /// than regenerating `custom_effects` from the resolved effects.
    #[test]
    fn a_cloud_keeps_its_stored_potion_contents() {
        use super::super::dragon::{Breath, cloud_to_nbt};
        let stored = Tag::compound([("potion", Tag::String("minecraft:poison".into()))]);
        let cloud = PotionCloud {
            settings: CloudSettings::lingering(),
            effects: vec![("poison", 900, 0)],
            hidden: Vec::new(),
            ambient: Vec::new(),
            radius_per_tick: -3.0 / 600.0,
            color: 0,
            victims: Vec::new(),
            source: Text::empty(),
            owner: None,
            guest: None,
            potion_contents: Some(stored.clone()),
        };
        assert_eq!(cloud.potion_contents_tag(), Some(stored.clone()));
        let breath = Breath {
            id: 2,
            at: [0.0, 64.0, 0.0],
            radius: 3.0,
            age: 0,
            duration: 600,
            dragon_cloud: None,
            wait_time: 10,
            radius_per_tick: -3.0 / 600.0,
            victims: Vec::new(),
            potion: Some(cloud),
            owner_uuid: None,
            particle: None,
        };
        let tag = cloud_to_nbt(&breath, [1, 2, 3, 4], None, None);
        assert_eq!(tag.get("potion_contents"), Some(&stored));
    }

    /// A newly thrown lingering potion's cloud saves the item's exact
    /// `potion_contents` component (`{potion: "minecraft:poison"}` for a plain
    /// poison potion), keeping its other fields as saved.
    #[test]
    fn a_thrown_lingering_potion_keeps_its_items_potion_contents() {
        let stack =
            ItemStack::new("minecraft:lingering_potion", 1).with_potion("minecraft:poison");
        assert_eq!(
            stack_potion_contents(&stack),
            Some(Tag::compound([(
                "potion",
                Tag::String("minecraft:poison".into()),
            )]))
        );
        let mut colored = stack;
        colored
            .data_mut()
            .potion_extra
            .push(("custom_color".into(), Tag::Int(0x11_22_33)));
        let tag = stack_potion_contents(&colored).expect("potion contents");
        assert_eq!(
            tag.get("potion"),
            Some(&Tag::String("minecraft:poison".into()))
        );
        assert_eq!(tag.get("custom_color"), Some(&Tag::Int(0x11_22_33)));
        assert_eq!(
            stack_potion_contents(&ItemStack::new("minecraft:lingering_potion", 1)),
            None
        );
    }

    /// Loading a saved cloud classifies it from its exact 1.21.5 fields:
    /// dragon fireball/flame fields, a lingering potion's contents, or none.
    #[test]
    fn saved_clouds_classify_by_their_exact_fields() {
        use super::super::dragon::{
            Breath, DragonCloud, cloud_to_nbt, dragon_breath_particle,
        };
        use horizon_client::save::{float, number};
        let breath =
            |dragon_cloud: DragonCloud, duration: i32, radius: f32, radius_per_tick: f32| Breath {
                id: 1,
                at: [0.0, 64.0, 0.0],
                radius,
                age: 0,
                duration,
                dragon_cloud: Some(dragon_cloud),
                wait_time: 20,
                radius_per_tick,
                victims: Vec::new(),
                potion: None,
                owner_uuid: None,
                particle: Some(dragon_breath_particle()),
            };
        let fireball_tag = cloud_to_nbt(
            &breath(
                DragonCloud::Fireball,
                600,
                3.0,
                (7.0_f32 - 3.0_f32) / 600.0_f32,
            ),
            [1, 2, 3, 4],
            None,
            None,
        );
        let snap =
            horizon_client::entity_nbt::area_effect_cloud_from_nbt(&fireball_tag).unwrap();
        assert_eq!(
            classify_loaded_cloud(snap.particle.as_ref(), snap.potion_contents.as_ref()),
            LoadedCloud::Dragon(DragonCloud::Fireball)
        );
        let flame_tag = cloud_to_nbt(
            &breath(DragonCloud::Flame, 200, 5.0, 0.0),
            [1, 2, 3, 4],
            None,
            None,
        );
        let snap = horizon_client::entity_nbt::area_effect_cloud_from_nbt(&flame_tag).unwrap();
        assert_eq!(
            classify_loaded_cloud(snap.particle.as_ref(), snap.potion_contents.as_ref()),
            LoadedCloud::Dragon(DragonCloud::Flame)
        );

        // No potion_contents is PotionContents.EMPTY, not a dragon cloud.
        let no_contents = Tag::compound([
            (
                "Particle",
                Tag::compound([("type", Tag::String("minecraft:dragon_breath".into()))]),
            ),
            ("Duration", Tag::Int(600)),
        ]);
        let snap =
            horizon_client::entity_nbt::area_effect_cloud_from_nbt(&no_contents).unwrap();
        assert_eq!(
            classify_loaded_cloud(snap.particle.as_ref(), snap.potion_contents.as_ref()),
            LoadedCloud::Empty
        );

        // A lingering potion cloud: entity_effect particle + potion_contents.
        let lingering_tag = cloud_to_nbt(
            &Breath {
                id: 2,
                at: [0.0, 64.0, 0.0],
                radius: 3.0,
                age: 0,
                duration: 600,
                dragon_cloud: None,
                wait_time: 10,
                radius_per_tick: -3.0 / 600.0,
                victims: Vec::new(),
                potion: Some(PotionCloud {
                    settings: CloudSettings::lingering(),
                    effects: vec![("poison", 900, 0)],
                    hidden: Vec::new(),
                    ambient: Vec::new(),
                    radius_per_tick: -3.0 / 600.0,
                    color: 0,
                    victims: Vec::new(),
                    source: Text::empty(),
                    owner: None,
                    guest: None,
                    potion_contents: None,
                }),
                owner_uuid: None,
                particle: None,
            },
            [1, 2, 3, 4],
            None,
            None,
        );
        let snap =
            horizon_client::entity_nbt::area_effect_cloud_from_nbt(&lingering_tag).unwrap();
        assert_eq!(
            classify_loaded_cloud(snap.particle.as_ref(), snap.potion_contents.as_ref()),
            LoadedCloud::Potion
        );
        assert_eq!(number(lingering_tag.get("Duration")), Some(600));
        assert_eq!(number(lingering_tag.get("WaitTime")), Some(10));
        assert_eq!(float(lingering_tag.get("potion_duration_scale")), Some(0.25));
    }

    #[test]
    fn loading_a_saved_cloud_populates_its_kind_fields() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        use super::super::dragon::{
            Breath, DragonCloud, cloud_to_nbt, dragon_breath_particle,
        };
        use horizon_client::save::{float, number, text};
        let mut game = crate::game::native_machines::tests::server_game();
        let breath =
            |dragon_cloud: DragonCloud, duration: i32, radius: f32, radius_per_tick: f32| Breath {
                id: 1,
                at: [0.0, 64.0, 0.0],
                radius,
                age: 0,
                duration,
                dragon_cloud: Some(dragon_cloud),
                wait_time: 20,
                radius_per_tick,
                victims: Vec::new(),
                potion: None,
                owner_uuid: None,
                particle: Some(dragon_breath_particle()),
            };
        let fireball = cloud_to_nbt(
            &breath(
                DragonCloud::Fireball,
                600,
                3.0,
                (7.0_f32 - 3.0_f32) / 600.0_f32,
            ),
            [1, 2, 3, 4],
            None,
            None,
        );
        let id = game.load_potion_cloud(&fireball).unwrap();
        let c = game.breath_clouds.iter().find(|c| c.id == id).unwrap();
        assert_eq!(c.dragon_cloud, Some(DragonCloud::Fireball));
        assert!(c.potion.is_none());
        assert_eq!((c.age, c.duration, c.wait_time), (0, 600, 20));
        assert_eq!(c.radius, 3.0);
        assert_eq!(
            c.radius_per_tick.to_bits(),
            ((7.0_f32 - 3.0_f32) / 600.0_f32).to_bits()
        );
        assert_eq!(
            c.particle.as_ref().and_then(|p| text(p.get("type"))).as_deref(),
            Some("minecraft:dragon_breath")
        );

        let flame = cloud_to_nbt(
            &breath(DragonCloud::Flame, 200, 5.0, 0.0),
            [1, 2, 3, 4],
            None,
            None,
        );
        let id = game.load_potion_cloud(&flame).unwrap();
        let c = game.breath_clouds.iter().find(|c| c.id == id).unwrap();
        assert_eq!(c.dragon_cloud, Some(DragonCloud::Flame));
        assert!(c.potion.is_none());
        assert_eq!((c.duration, c.radius, c.radius_per_tick), (200, 5.0, 0.0));

        // A cloud with no potion contents is no dragon cloud and no potion.
        let none = Tag::compound([
            (
                "Pos",
                Tag::List(vec![
                    Tag::Double(0.0f64.to_bits()),
                    Tag::Double(64.0f64.to_bits()),
                    Tag::Double(0.0f64.to_bits()),
                ]),
            ),
            ("Duration", Tag::Int(100)),
        ]);
        let id = game.load_potion_cloud(&none).unwrap();
        let c = game.breath_clouds.iter().find(|c| c.id == id).unwrap();
        assert!(c.dragon_cloud.is_none() && c.potion.is_none());
        assert_eq!(
            c.particle.as_ref().map(|p| number(p.get("color"))),
            Some(Some(-16777216))
        );

        // A lingering potion cloud keeps its potion contents and colour.
        let lingering = cloud_to_nbt(
            &Breath {
                id: 2,
                at: [0.0, 64.0, 0.0],
                radius: 3.0,
                age: 0,
                duration: 600,
                dragon_cloud: None,
                wait_time: 10,
                radius_per_tick: -3.0 / 600.0,
                victims: Vec::new(),
                potion: Some(PotionCloud {
                    settings: CloudSettings::lingering(),
                    effects: vec![("poison", 900, 0)],
                    hidden: Vec::new(),
                    ambient: Vec::new(),
                    radius_per_tick: -3.0 / 600.0,
                    color: 0,
                    victims: Vec::new(),
                    source: Text::empty(),
                    owner: None,
                    guest: None,
                    potion_contents: None,
                }),
                owner_uuid: None,
                particle: None,
            },
            [1, 2, 3, 4],
            None,
            None,
        );
        let id = game.load_potion_cloud(&lingering).unwrap();
        let c = game.breath_clouds.iter().find(|c| c.id == id).unwrap();
        assert!(c.dragon_cloud.is_none());
        let p = c.potion.as_ref().expect("potion cloud");
        assert_eq!(p.settings.wait_time, 10);
        assert_eq!(p.settings.duration_scale, 0.25);
        assert_eq!(p.radius_per_tick.to_bits(), (-3.0_f32 / 600.0_f32).to_bits());
        assert_eq!(
            p.potion_contents_tag(),
            lingering.get("potion_contents").cloned(),
            "a loaded cloud saves its potion_contents exactly"
        );
        assert_eq!(
            text(c.particle.as_ref().and_then(|t| t.get("type"))).as_deref(),
            Some("minecraft:entity_effect")
        );
        assert_eq!(
            float(c.particle.as_ref().and_then(|t| t.get("color"))).map(|v| v as i32),
            Some(horizon_client_core::potions::effects_color([("poison", 0)].into_iter()) as i32
                | 0xFF00_0000u32 as i32)
        );
    }

    /// `ThrowableProjectile.tick` puts the projectile at its hit location:
    /// a lingering potion hitting a pig from above makes its cloud on the
    /// pig's grown box top, not at its feet, so the cloud does not overlap it.
    #[test]
    fn a_thrown_potion_hits_a_mob_at_the_hit_point_not_its_feet() {
        let pig = Aabb::new(
            Vec3::new(8.05, 201.0, 8.05),
            Vec3::new(8.95, 201.9, 8.95),
        );
        let from = Vec3::new(8.5, 202.5, 8.5);
        let to = Vec3::new(8.5, 201.5, 8.5);
        let hit = thrown_entity_hit(&pig, from, to, 0.3, to);
        assert!((hit.y - 202.2).abs() < 1e-9, "{hit:?}");
        let cloud = Aabb::new(
            Vec3::new(hit.x - 3.0, hit.y, hit.z - 3.0),
            Vec3::new(hit.x + 3.0, hit.y + 0.5, hit.z + 3.0),
        );
        assert!(!cloud.intersects(pig), "the cloud sits above the pig");
        let feet_cloud = Aabb::new(
            Vec3::new(8.5 - 3.0, 201.0, 8.5 - 3.0),
            Vec3::new(8.5 + 3.0, 201.5, 8.5 + 3.0),
        );
        assert!(
            feet_cloud.intersects(pig),
            "the old feet position overlapped it"
        );
        // With no pick margin (age under 2) it clips the mob's box itself.
        let hit = thrown_entity_hit(&pig, from, to, 0.0, to);
        assert!((hit.y - 201.9).abs() < 1e-9, "{hit:?}");
        // A step that begins inside the grown box has no entry point.
        let inside = Vec3::new(8.5, 201.5, 8.5);
        assert_eq!(thrown_entity_hit(&pig, inside, to, 0.3, to), to);
    }

    /// 1.21.5 ages every `AreaEffectCloud` each tick even without a potion:
    /// empty and dragon clouds age in every dimension, duration -1 never
    /// expires, and a finite duration counts from after the wait time.
    #[test]
    fn every_cloud_ages_without_a_potion() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        use super::super::dragon::{Breath, DragonCloud};
        let mut game = crate::game::native_machines::tests::server_game();
        let cloud = |id: u32, duration: i32, dragon_cloud: Option<DragonCloud>| Breath {
            id,
            at: [4.0, 64.0, 4.0],
            radius: 3.0,
            age: 0,
            duration,
            dragon_cloud,
            wait_time: 20,
            radius_per_tick: 0.0,
            victims: Vec::new(),
            potion: None,
            owner_uuid: None,
            particle: None,
        };
        game.breath_clouds.push(cloud(1, 25, None));
        game.breath_clouds.push(cloud(2, -1, None));
        game.breath_clouds
            .push(cloud(3, 25, Some(DragonCloud::Flame)));
        for _ in 0..44 {
            game.tick_potion_clouds();
        }
        assert!(game.breath_clouds.iter().all(|c| c.age == 44));
        game.tick_potion_clouds();
        assert_eq!(
            game.breath_clouds.len(),
            1,
            "duration 25 with wait 20 expires at age 45"
        );
        assert_eq!(game.breath_clouds[0].id, 2);
        assert_eq!(game.breath_clouds[0].age, 45);
    }

    #[test]
    fn cloud_update_color_recolors_only_entity_effect_particles() {
        use horizon_client::save::{number, text};
        let mut effect = Some(Tag::compound([
            ("type", Tag::String("minecraft:entity_effect".into())),
            ("color", Tag::Int(-1)),
        ]));
        recolor_entity_effect(&mut effect, 0xFF00_0000u32 as i32);
        assert_eq!(number(effect.as_ref().unwrap().get("color")), Some(-16777216));
        let mut breath = Some(Tag::compound([(
            "type",
            Tag::String("minecraft:dragon_breath".into()),
        )]));
        recolor_entity_effect(&mut breath, 0xFF11_2233u32 as i32);
        assert_eq!(
            text(breath.as_ref().unwrap().get("type")).as_deref(),
            Some("minecraft:dragon_breath")
        );
        assert!(breath.as_ref().unwrap().get("color").is_none());
    }
}
