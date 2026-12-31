//! Enchantment effects on gameplay, read from the data-driven effect
//! components: efficiency and aqua affinity (`Player.getDestroySpeed`),
//! unbreaking (`minecraft:item_damage`), sharpness/smite/bane and power
//! (`minecraft:damage`), knockback, fire aspect, infinity (`minecraft:ammo_use`),
//! thorns (`minecraft:post_attack`), mending (`minecraft:repair_with_xp`) and
//! the armor attribute effects (respiration, depth strider, ...), Soul
//! Speed's `location_changed` and `tick` effects and the
//! `minecraft:location_changed` disk effect (frost walker).
use super::{
    Game,
    commands::{Target, execute::Source},
};
use horizon_client::{
    enchant::{EffectContext, Enchantments, level_value},
    items::ItemStack,
    mobs::Who,
};
use horizon_core::{geometry::trig, position::BlockPos, random::RandomSource};
use horizon_world::{
    fluid::FluidKind,
    level::LevelAccess,
    registry::{BlockRegistry, BlockStateId},
};
use serde_json::Value;

/// Where Mending found a damaged item (`EnchantedItemInUse.inSlot`).
#[derive(Clone, Copy)]
enum MendSlot {
    Main,
    Off,
    /// An `armor` index (head first).
    Armor(usize),
}

/// `Player.getDestroySpeed` multiplies by `BLOCK_BREAK_SPEED`; a player
/// without the attribute keeps the vanilla default of 1.0.
fn block_break_speed_factor(value: Option<f64>) -> f32 {
    value.map_or(1.0, |value| value as f32)
}
/// `ApplyEntityImpulse.apply`'s direction rotation and scaling: the direction
/// turned by the player's look (`Entity.getLookQuaternion`: pitch about X,
/// then yaw about Y) with 1.21.5's float `Mth.sin`/`Mth.cos` lookup, then
/// multiplied per axis by `coordinate_scale` and the level `magnitude`.
fn impulse_vector(
    yaw: f32,
    pitch: f32,
    direction: [f64; 3],
    coordinate_scale: [f64; 3],
    magnitude: f64,
) -> horizon_core::geometry::Vec3 {
    let sincos = |degrees: f32| {
        let radians = f64::from(degrees * trig::DEG_TO_RAD);
        (f64::from(trig::sin(radians)), f64::from(trig::cos(radians)))
    };
    let (sin_yaw, cos_yaw) = sincos(yaw);
    let (sin_pitch, cos_pitch) = sincos(pitch);
    let (d, s) = (direction, coordinate_scale);
    let (y1, z1) = (
        d[1] * cos_pitch - d[2] * sin_pitch,
        d[1] * sin_pitch + d[2] * cos_pitch,
    );
    horizon_core::geometry::Vec3::new(
        (d[0] * cos_yaw - z1 * sin_yaw) * s[0] * magnitude,
        y1 * s[1] * magnitude,
        (d[0] * sin_yaw + z1 * cos_yaw) * s[2] * magnitude,
    )
}

/// `BlockState.CODEC` (1.21.5 `Name`/`Properties`, 26.x `id`/`properties`)
/// over the pinned registry, as a `BlockStateProvider` yields it.
fn state_from_json(registry: &BlockRegistry, state: &Value) -> Option<BlockStateId> {
    let name = state
        .get("Name")
        .or_else(|| state.get("id"))
        .and_then(Value::as_str)?;
    let name = if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    };
    let default = registry.default_state(&name)?;
    let mut descriptor = registry.state(default)?.clone();
    if let Some(properties) = state
        .get("Properties")
        .or_else(|| state.get("properties"))
        .and_then(Value::as_object)
    {
        for (key, value) in properties {
            let Some(value) = value.as_str() else {
                continue;
            };
            if descriptor.properties.contains_key(key.as_str())
                && registry.property_values(&name, key).contains(&value)
            {
                descriptor.properties.insert(key.clone(), value.to_owned());
            }
        }
    }
    registry.id(&descriptor)
}

/// `BlockStateProvider.getState` for 1.21.5's `simple_state_provider` and
/// `weighted_state_provider`, and the inline `{id, properties}` state 26.x
/// writes.
fn state_provider_state(
    registry: &BlockRegistry,
    spec: &Value,
    random: &mut impl RandomSource,
) -> Option<BlockStateId> {
    let kind = spec["type"]
        .as_str()
        .map(|t| t.trim_start_matches("minecraft:"));
    match kind {
        Some("simple_state_provider") => state_from_json(registry, &spec["state"]),
        Some("weighted_state_provider") => {
            let entries = spec["entries"].as_array()?;
            let mut total: i32 = 0;
            for entry in entries {
                let weight = i32::try_from(entry["weight"].as_i64()?).ok()?;
                if weight < 0 {
                    return None;
                }
                total = total.checked_add(weight)?;
            }
            if total <= 0 {
                return None;
            }
            let mut at = random.next_int_bound(total).ok()?;
            for entry in entries {
                let weight = i32::try_from(entry["weight"].as_i64()?).ok()?;
                if at < weight {
                    return state_from_json(registry, &entry["data"]);
                }
                at -= weight;
            }
            None
        }
        _ => state_from_json(registry, spec),
    }
}

/// `BlockItemStateProperties.apply`: each listed property the block has,
/// with one of its legal values, is set on the state.
fn apply_block_properties(
    registry: &BlockRegistry,
    state: BlockStateId,
    properties: &Value,
) -> BlockStateId {
    let Some(base) = registry.state(state) else {
        return state;
    };
    let mut next = base.clone();
    let mut changed = false;
    for (property, value) in properties.as_object().into_iter().flatten() {
        let Some(value) = value.as_str() else {
            continue;
        };
        if !next.properties.contains_key(property.as_str()) {
            continue;
        }
        if !registry
            .property_values(&base.name, property)
            .contains(&value)
        {
            continue;
        }
        if next.properties.get(property.as_str()).map(String::as_str) != Some(value) {
            next.properties.insert(property.clone(), value.to_owned());
            changed = true;
        }
    }
    if !changed {
        return state;
    }
    registry.id(&next).unwrap_or(state)
}

/// The `trigger_game_event` an effect names, as a known game event.
fn effect_game_event(effect: &Value) -> Option<&'static str> {
    let id = effect["trigger_game_event"].as_str()?;
    let id = if id.contains(':') {
        id.to_owned()
    } else {
        format!("minecraft:{id}")
    };
    horizon_client::sculk::intern(&id)
}

/// Whether an `EnchantmentEntityEffect` tree contains an effect Horizon
/// applies (`replace_block`, `set_block_properties`, `run_function`),
/// through `all_of`.
fn has_entity_effect(effect: &Value) -> bool {
    match effect["type"]
        .as_str()
        .map(|t| t.trim_start_matches("minecraft:"))
    {
        Some("all_of") => effect["effects"]
            .as_array()
            .into_iter()
            .flatten()
            .any(has_entity_effect),
        Some("replace_block" | "set_block_properties" | "run_function") => true,
        _ => false,
    }
}

/// Whether a `location_changed` effect is one `location_changed_effects`
/// dispatches: the frost walker disk, or an entity effect it runs.
fn supported_location_effect(effect: &Value) -> bool {
    match effect["type"]
        .as_str()
        .map(|t| t.trim_start_matches("minecraft:"))
    {
        Some("replace_disk") => true,
        Some("all_of") => effect["effects"]
            .as_array()
            .into_iter()
            .flatten()
            .any(supported_location_effect),
        _ => has_entity_effect(effect),
    }
}

/// The source `RunFunction.apply` builds: the affected entity at the effect
/// position and rotation, with suppressed output (`CommandSourceStack`).
fn function_source(target: Target, at: [f64; 3], rot: [f32; 2], dimension: super::Dim) -> Source {
    Source {
        entity: Some(target),
        pos: at,
        rot,
        eyes: false,
        silent: true,
        store: None,
        dimension,
        level: None,
        block: None,
        cart: None,
    }
}

impl Game<'_> {
    /// `Player.getDestroySpeed` after the tool speed: mining efficiency, haste
    /// and mining fatigue.
    pub(super) fn modify_destroy_speed(&mut self, mut speed: f32) -> f32 {
        if speed > 1.0 {
            speed += self
                .player
                .as_mut()
                .and_then(|player| player.attribute("minecraft:mining_efficiency").ok())
                .unwrap_or(0.0) as f32;
        }
        speed * self.potions.effects.mining_speed_factor()
    }
    /// `Player.getDestroySpeed`'s final `Attributes.BLOCK_BREAK_SPEED` factor:
    /// 1.0 by default, so a missing player or attribute changes nothing.
    pub(super) fn block_break_speed(&mut self) -> f32 {
        block_break_speed_factor(
            self.player
                .as_mut()
                .and_then(|p| p.attribute("minecraft:block_break_speed").ok()),
        )
    }
    /// `Attributes.SUBMERGED_MINING_SPEED` (0.2, raised by aqua affinity).
    pub(super) fn submerged_mining_speed(&self) -> f32 {
        let mut total = 0.0;
        for stack in self.armor.iter().flatten() {
            for (attr, _, amount, op) in self.stations().enchantments.attributes(stack) {
                if attr == "minecraft:submerged_mining_speed" && op == "add_multiplied_total" {
                    total += amount;
                }
            }
        }
        (0.2 * (1.0 + total)) as f32
    }
    /// `EnchantmentHelper.processDurabilityChange` (unbreaking) for `amount` points.
    pub(super) fn durability_loss(&mut self, stack: &ItemStack, amount: u32) -> u32 {
        let e = &world_stations!(self).enchantments;
        if !e.has_component(stack, "minecraft:item_damage") {
            return amount;
        }
        let ctx = EffectContext {
            tool: Some(&stack.item),
            items: Some(world_items!(self)),
            ..Default::default()
        };
        e.modify_value(
            Some(stack),
            "minecraft:item_damage",
            &ctx,
            &mut self.world.random,
            amount as f32,
        )
        .max(0.0) as u32
    }
    /// `ItemStack.hurtAndBreak` for the player's `stack`: the wear Unbreaking
    /// leaves, and `ItemDurabilityTrigger` when some is left (`applyDamage`).
    pub(super) fn wear(&mut self, stack: &ItemStack, amount: u32) -> u32 {
        let mut loss = self.durability_loss(stack, amount);
        // The mods hear a server player's wear once Unbreaking has had its say,
        // and may change it or stop it.
        if loss > 0
            && let (Some(uuid), Some(name)) = (self.lan_acting_uuid, self.lan_acting_name.clone())
        {
            let mut points = loss as i32;
            let mut cancel = false;
            self.native_item_damaged(uuid, &name, &stack.item, &mut points, &mut cancel);
            loss = if cancel { 0 } else { points.max(0) as u32 };
        }
        if loss > 0 {
            self.trigger_item_durability(stack, stack.damage + loss);
        }
        loss
    }
    /// `getEnchantedDamage - base`: damage bonus of the held weapon against a mob type.
    pub(super) fn enchant_damage_bonus(&mut self, target: &str) -> f32 {
        self.enchanted_damage(target, 0.0)
    }
    /// `Player.getEnchantedDamage`: `base` run through the held weapon's
    /// damage effects against a mob type.
    pub(super) fn enchanted_damage(&mut self, target: &str, base: f32) -> f32 {
        let Some(held) = self.weapon_item() else {
            return base;
        };
        let ctx = EffectContext {
            this: Some(target),
            attacker: Some("minecraft:player"),
            direct_attacker: Some("minecraft:player"),
            is_direct: true,
            damage_type: Some("minecraft:player_attack"),
            items: Some(world_items!(self)),
            ..Default::default()
        };
        world_stations!(self).enchantments.modify_value(
            Some(&held),
            "minecraft:damage",
            &ctx,
            &mut self.world.random,
            base,
        )
    }
    /// `Player.attack`'s extra knockback: `getKnockback` (the weapon's knockback
    /// enchantment, halved) plus 0.5 for a sprinting full-strength hit, and
    /// whether the hit is that knockback attack.
    pub(super) fn extra_knockback(&mut self, target_kind: &str, scale: f32) -> (f32, bool) {
        let sprinting = self.player.as_ref().is_some_and(|p| p.sprinting);
        let enchanted = match self.weapon_item() {
            Some(held) => {
                let ctx = EffectContext {
                    this: Some(target_kind),
                    attacker: Some("minecraft:player"),
                    direct_attacker: Some("minecraft:player"),
                    is_direct: true,
                    items: Some(world_items!(self)),
                    ..Default::default()
                };
                world_stations!(self).enchantments.modify_value(
                    Some(&held),
                    "minecraft:knockback",
                    &ctx,
                    &mut self.world.random,
                    0.0,
                )
            }
            None => 0.0,
        };
        horizon_client::attack_strength::extra_knockback(enchanted, scale, sprinting)
    }
    /// `causeExtraKnockback`'s direction, `(sin yRot, -cos yRot)` from Mth's
    /// sine table: the target flies where the attacker looks, not away from
    /// it (straight along an axis when the attacker faces one).
    pub(super) fn extra_knockback_direction(&self) -> (f64, f64) {
        use horizon_core::geometry::trig;
        let yaw = f64::from(self.yaw * trig::DEG_TO_RAD);
        (f64::from(trig::sin(yaw)), -f64::from(trig::cos(yaw)))
    }
    /// The attacker's side of `causeExtraKnockback` as the attacking client
    /// sees it after a hit on a mob: the server's player stops sprinting, and
    /// its flag reaches the client. (The server's 0.6 speed cut never does:
    /// the client's own `Player.attack` simulates no hurt on a mob, so it
    /// skips the knockback. A hit on another player does simulate one:
    /// `remote_player_attack`.)
    pub(super) fn stop_sprint_after_extra_knockback(&mut self) {
        if let Some(p) = self.player.as_mut() {
            let _ = p.set_sprinting(false);
        }
    }
    /// After a successful melee hit: fire aspect and wind burst.
    pub(super) fn post_attack(&mut self, mob: usize) {
        let Some(held) = self.weapon_item() else {
            return;
        };
        let Some(m) = self.mobs.get(mob) else { return };
        let kind = m.kind.id.clone();
        let victim = m.id;
        let ctx = EffectContext {
            this: Some(&kind),
            attacker: Some("minecraft:player"),
            direct_attacker: Some("minecraft:player"),
            is_direct: true,
            items: Some(world_items!(self)),
            ..Default::default()
        };
        // minecraft:post_attack effects of the attacker's weapon on the victim:
        // ignite (fire aspect), apply_mob_effect (bane of arthropods) and the
        // entity effects Horizon applies (replace_block, set_block_properties,
        // run_function).
        let mut ignite = 0.0f32;
        let mut mob_effects = Vec::new();
        let mut entity_effects: Vec<(Value, u32)> = Vec::new();
        let mut hook_calls: Vec<(String, String, Value, u32)> = Vec::new();
        for (id, level) in held.enchantments() {
            let Some(def) = world_stations!(self).enchantments.get(id) else {
                continue;
            };
            for effect in def.effects["minecraft:post_attack"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let e = &effect["effect"];
                if effect["enchanted"] != "attacker" || effect["affected"] != "victim" {
                    continue;
                }
                // A bare type name is minecraft's own, as a bare item id is.
                let kind_of = match e["type"].as_str() {
                    Some(k) if k.contains(':') => k.to_owned(),
                    Some(k) => format!("minecraft:{k}"),
                    None => continue,
                };
                let own = !kind_of.starts_with("minecraft:");
                let entity_effect = has_entity_effect(e);
                if !own
                    && !matches!(&*kind_of, "minecraft:ignite" | "minecraft:apply_mob_effect")
                    && !entity_effect
                {
                    continue;
                }
                let mut random = self.world.random.clone();
                let ok = effect.get("requirements").is_none_or(|r| {
                    self.res
                        .stations()
                        .enchantments
                        .condition(r, *level, &ctx, &mut random)
                });
                self.world.random = random;
                if !ok {
                    continue;
                }
                // A mod's own kind: its hook answers, after this loop (the
                // stations borrow is held here).
                if own {
                    hook_calls.push((id.to_string(), kind_of, e.clone(), *level));
                } else if kind_of == "minecraft:ignite" {
                    ignite =
                        ignite.max(horizon_client::enchant::level_value(&e["duration"], *level));
                } else if entity_effect {
                    entity_effects.push((e.clone(), *level));
                } else {
                    mob_effects.push((e.clone(), *level));
                }
            }
        }
        if ignite > 0.0
            && let Some(m) = self.mobs.get_mut(mob)
            && !m.kind.flags.fire_immune
        {
            m.ignite_for_ticks((ignite * 20.0) as i32);
        }
        for (effect, level) in mob_effects {
            self.apply_mob_effect(mob, &effect, level);
        }
        if !entity_effects.is_empty()
            && let Some((id, at)) = self
                .mobs
                .get(mob)
                .map(|m| (m.id, [m.position.x, m.position.y, m.position.z]))
        {
            for (effect, level) in entity_effects {
                self.apply_entity_effect(&effect, level, at, Who::Mob(id), Target::Mob(id));
            }
        }
        for (id, kind_of, data, level) in hook_calls {
            self.native_enchant_effect(&id, &kind_of, &data, level, victim);
        }
        self.post_attack_bursts(&held, &kind);
    }
    /// `EnchantmentHelper.doPostPiercingAttackEffects`: the
    /// `minecraft:post_piercing_attack` effects of the weapon in hand after a
    /// jab (Lunge's dash).
    pub(super) fn post_piercing_attack(&mut self) {
        let Some(held) = self.held().cloned() else {
            return;
        };
        let mut effects = Vec::new();
        for (id, level) in held.enchantments() {
            let Some(def) = self.stations().enchantments.get(id) else {
                continue;
            };
            for entry in def.effects["minecraft:post_piercing_attack"]
                .as_array()
                .into_iter()
                .flatten()
            {
                effects.push((*level, entry["effect"].clone()));
            }
        }
        // Lunge's requirements: not riding, gliding or in water, and a
        // player outside creative with at least 7 food.
        let Some(p) = self.player.as_ref() else {
            return;
        };
        if effects.is_empty()
            || self.riding.is_some()
            || p.fall_flying
            || p.fluids.was_touching_water
            || !(self.creative || p.health.food.food >= 7)
        {
            return;
        }
        for (level, effect) in effects {
            self.apply_piercing_effect(&effect, level);
        }
    }
    /// One `post_piercing_attack` effect on the player: `AllOf`,
    /// `ChangeItemDamage`, `ApplyExhaustion`, `ApplyEntityImpulse` and
    /// `PlaySoundEffect`.
    fn apply_piercing_effect(&mut self, effect: &serde_json::Value, level: u32) {
        let amount = || level_value(&effect["amount"], level);
        match effect["type"].as_str() {
            Some("minecraft:all_of") => {
                for e in effect["effects"].as_array().into_iter().flatten() {
                    self.apply_piercing_effect(e, level);
                }
            }
            Some("minecraft:change_item_damage") => self.damage_held(amount() as u32),
            Some("minecraft:apply_exhaustion") => {
                if let Some(p) = self.player.as_mut() {
                    p.cause_food_exhaustion(amount());
                }
            }
            // The direction turned by the look (`Entity.getLookQuaternion`:
            // pitch about x, then yaw about y), scaled by coordinate_scale
            // and the magnitude, added to the velocity (the guest's client
            // is told of it by `guest_hit_by`).
            Some("minecraft:apply_impulse") => {
                let vec3 = |key: &str| [0, 1, 2].map(|i| effect[key][i].as_f64().unwrap_or(0.0));
                let impulse = impulse_vector(
                    self.yaw,
                    self.pitch,
                    vec3("direction"),
                    vec3("coordinate_scale"),
                    f64::from(level_value(&effect["magnitude"], level)),
                );
                if let Some(p) = self.player.as_mut() {
                    p.velocity = p.velocity.add_vector(impulse);
                }
            }
            // The sound for the level (a list picks by level), heard by all.
            Some("minecraft:play_sound") => {
                let sounds: Vec<&str> = match &effect["sound"] {
                    serde_json::Value::Array(list) => {
                        list.iter().filter_map(|s| s.as_str()).collect()
                    }
                    one => one.as_str().into_iter().collect(),
                };
                let index = (level as usize).saturating_sub(1);
                if let Some(sound) = sounds.get(index.min(sounds.len().saturating_sub(1))) {
                    let float = |key: &str| effect[key].as_f64().unwrap_or(1.0) as f32;
                    let at = self
                        .player
                        .as_ref()
                        .map(|p| [p.position.x, p.position.y, p.position.z]);
                    self.audio.play(sound, at, float("volume"), float("pitch"));
                }
            }
            _ => {}
        }
    }
    /// `ApplyMobEffect.apply`: one of `to_apply` (a single id or a list) for a
    /// random duration and amplifier between the level-based bounds.
    fn apply_mob_effect(&mut self, mob: usize, effect: &serde_json::Value, level: u32) {
        use horizon_client::enchant::level_value;
        let Some(m) = self.mobs.get_mut(mob) else {
            return;
        };
        let ids: Vec<&str> = match &effect["to_apply"] {
            serde_json::Value::String(id) => vec![id.as_str()],
            serde_json::Value::Array(list) => list.iter().filter_map(|v| v.as_str()).collect(),
            _ => Vec::new(),
        };
        if ids.is_empty() {
            return;
        }
        // HolderSet.getRandomElement, then Mth.randomBetween for both values.
        let pick = m.random.next_int_bound(ids.len() as i32).unwrap_or(0) as usize;
        let mut between = |min: &str, max: &str| {
            let (lo, hi) = (
                level_value(&effect[min], level),
                level_value(&effect[max], level),
            );
            m.random.next_float() * (hi - lo) + lo
        };
        let ticks = (between("min_duration", "max_duration") * 20.0).round() as i32;
        let amplifier = (between("min_amplifier", "max_amplifier").round() as i32).max(0);
        if let Some(id) = super::potions::mob_effect_id(ids[pick]) {
            let (new, entity) = (!m.has_effect(id), m.id as i32);
            m.add_effect(id, ticks, amplifier);
            self.mod_effect_added(id, Some(entity), amplifier, new);
        }
    }
    /// `minecraft:post_attack` explode effects on the attacker (wind burst):
    /// a burst at the player's feet that only knocks back and triggers
    /// blocks (`ExplodeEffect` with `block_interaction: trigger`).
    pub(super) fn post_attack_bursts(&mut self, held: &ItemStack, victim: &str) {
        let Some(p) = self.player.as_ref() else {
            return;
        };
        // EntityFlagsPredicate.isFlying: gliding or flying.
        let motion = (p.fall_distance, p.fall_flying || p.flying);
        let feet = [p.position.x, p.position.y, p.position.z];
        let ctx = EffectContext {
            this: Some(victim),
            attacker: Some("minecraft:player"),
            direct_attacker: Some("minecraft:player"),
            is_direct: true,
            items: Some(world_items!(self)),
            direct_motion: Some(motion),
            ..Default::default()
        };
        let mut bursts = Vec::new();
        let mut entity_effects: Vec<(Value, u32)> = Vec::new();
        for (id, level) in held.enchantments() {
            let Some(def) = world_stations!(self).enchantments.get(id) else {
                continue;
            };
            for effect in def.effects["minecraft:post_attack"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let e = &effect["effect"];
                if effect["enchanted"] != "attacker" || effect["affected"] != "attacker" {
                    continue;
                }
                let entity_effect = has_entity_effect(e);
                if !entity_effect
                    && (e["type"] != "minecraft:explode" || e["block_interaction"] != "trigger")
                {
                    continue;
                }
                let ok = effect.get("requirements").is_none_or(|r| {
                    world_stations!(self).enchantments.condition(
                        r,
                        *level,
                        &ctx,
                        &mut self.world.random,
                    )
                });
                if !ok {
                    continue;
                }
                if entity_effect {
                    entity_effects.push((e.clone(), *level));
                    continue;
                }
                let radius = horizon_client::enchant::level_value(&e["radius"], *level).max(0.0);
                // ExplosionDamageCalculator.getKnockbackMultiplier: 1 unless given.
                let knockback = if e["knockback_multiplier"].is_null() {
                    1.0
                } else {
                    horizon_client::enchant::level_value(&e["knockback_multiplier"], *level)
                };
                bursts.push((radius, knockback));
            }
        }
        for (effect, level) in entity_effects {
            self.apply_entity_effect(&effect, level, feet, Who::Player, Target::Player);
        }
        for (radius, knockback) in bursts {
            let _ = self.wind_burst(feet, radius, knockback, false, false);
        }
    }
    /// Thorns on worn armor when the mob `attacker` hits the player: the
    /// `affected: attacker` effect of `Enchantment.doPostAttack` hurts the
    /// entity that caused the hit.
    pub(super) fn thorns(&mut self, attacker: u32) {
        let Some(index) = self.mobs.iter().position(|m| m.id == attacker && m.alive()) else {
            return;
        };
        for damage in self.thorns_damage() {
            let m = &mut self.mobs[index];
            m.hurt(damage, None, &mut self.world.random);
            let center = [m.position.x, m.position.y, m.position.z];
            self.audio
                .play("minecraft:enchant.thorns.hit", Some(center), 1.0, 1.0);
        }
    }
    /// The victim's side of thorns: for each worn piece whose chance comes up,
    /// the damage to deal the attacker (`DamageEntity` min 1, max 5) and the
    /// piece's wear (`ChangeItemDamage` 2).
    pub(super) fn thorns_damage(&mut self) -> Vec<f32> {
        let mut hits = Vec::new();
        for slot in 0..4 {
            let Some(stack) = self.armor[slot].clone() else {
                continue;
            };
            let level = stack.enchantment_level("minecraft:thorns");
            if level == 0 {
                continue;
            }
            let Some(def) = self.stations().enchantments.get("minecraft:thorns") else {
                continue;
            };
            let effect = def.effects["minecraft:post_attack"][0].clone();
            let ctx = EffectContext {
                items: Some(world_items!(self)),
                ..Default::default()
            };
            let mut random = self.world.random.clone();
            let ok = self.stations().enchantments.condition(
                &effect["requirements"],
                level,
                &ctx,
                &mut random,
            );
            self.world.random = random;
            if !ok {
                continue;
            }
            hits.push(1.0 + self.world.random.next_float() * 4.0);
            // ChangeItemDamage -> ItemStack.hurtAndBreak: unbreaking applies.
            let loss = self.wear(&stack, 2);
            if let Some(s) = self.armor[slot].as_mut() {
                s.damage += loss;
                if self
                    .res
                    .items()
                    .get(&s.item)
                    .is_some_and(|i| s.damage >= i.max_damage)
                {
                    self.armor[slot] = None;
                    self.player_equipment_broke(super::armor_slot(slot), &stack);
                    self.apply_equipment();
                }
            }
        }
        hits
    }
    /// `ExperienceOrb.repairPlayerItems`: returns the experience left over.
    pub(super) fn mending(&mut self, amount: u32) -> u32 {
        let mut amount = amount;
        loop {
            // EnchantmentHelper.getRandomItemWith(REPAIR_WITH_XP, damaged), in
            // EquipmentSlot order: the main hand, the off hand, then feet, legs,
            // chest and head (`armor` holds head first).
            let mending = |s: &Option<ItemStack>| {
                s.as_ref()
                    .is_some_and(|s| s.damage > 0 && s.enchantment_level("minecraft:mending") > 0)
            };
            let candidates: Vec<MendSlot> = [MendSlot::Main, MendSlot::Off]
                .into_iter()
                .chain((0..self.armor.len()).rev().map(MendSlot::Armor))
                .filter(|&slot| mending(self.mend_slot(slot)))
                .collect();
            if candidates.is_empty() {
                return amount;
            }
            let slot = candidates[self
                .world
                .random
                .next_int_bound(candidates.len() as i32)
                .unwrap_or(0) as usize];
            let Some(stack) = self.mend_slot(slot).clone() else {
                return amount;
            };
            let ctx = EffectContext {
                items: Some(world_items!(self)),
                ..Default::default()
            };
            let mut to_repair_xp = world_stations!(self).enchantments.modify_value(
                Some(&stack),
                "minecraft:repair_with_xp",
                &ctx,
                &mut self.world.random,
                amount as f32,
            ) as u32;
            let vanilla_repair = to_repair_xp;
            if self.serving.is_some() || self.options.dedicated.is_some() {
                let player = self.native_acting_id();
                self.native_mending_repair(player, &stack, amount, &mut to_repair_xp);
            }
            // A hook can re-enter experience granting or replace the slot. Only
            // repair the same eligible stack, using its current damage.
            let Some(current) = self.mend_slot_mut(slot).as_mut() else {
                return amount;
            };
            let mut original = stack.clone();
            original.damage = current.damage;
            if *current != original
                || current.damage == 0
                || current.enchantment_level("minecraft:mending") == 0
            {
                return amount;
            }
            if to_repair_xp == 0 {
                // Vanilla consumes the XP when its own repair effect returns zero.
                return if vanilla_repair == 0 { 0 } else { amount };
            }
            let repaired = to_repair_xp.min(current.damage);
            if repaired == 0 {
                return amount;
            }
            current.damage -= repaired;
            let item = current.item.to_string();
            let player = (self.serving.is_some() || self.options.dedicated.is_some())
                .then(|| self.native_acting_id());
            let remaining = amount.saturating_sub(
                (u64::from(repaired) * u64::from(amount) / u64::from(to_repair_xp)) as u32,
            );
            if let Some(player) = player
                && let Some(name) = self
                    .native_server_players()
                    .into_iter()
                    .find(|p| p.uuid == player)
                    .map(|p| p.name)
            {
                self.native_player_item_mend(player, &name, &item, repaired, amount);
            }
            if remaining == 0 {
                return 0;
            }
            amount = remaining;
        }
    }
    fn mend_slot(&self, slot: MendSlot) -> &Option<ItemStack> {
        match slot {
            MendSlot::Main => &self.inventory[self.selected],
            MendSlot::Off => &self.offhand,
            MendSlot::Armor(i) => &self.armor[i],
        }
    }
    fn mend_slot_mut(&mut self, slot: MendSlot) -> &mut Option<ItemStack> {
        match slot {
            MendSlot::Main => &mut self.inventory[self.selected],
            MendSlot::Off => &mut self.offhand,
            MendSlot::Armor(i) => &mut self.armor[i],
        }
    }
    /// Bow enchantments at release: (extra base damage, infinity keeps the arrow).
    /// `ammo` is the item being fired: `Enchantment.itemContext` hands it to the
    /// `ammo_use` conditions as the tool, so Infinity only frees plain arrows.
    pub(super) fn bow_enchantments(&mut self, ammo: &str) -> (f64, bool) {
        let Some(bow) = self.held().cloned() else {
            return (0.0, false);
        };
        let e = &world_stations!(self).enchantments;
        let ctx = EffectContext {
            direct_attacker: Some("minecraft:arrow"),
            attacker: Some("minecraft:player"),
            items: Some(world_items!(self)),
            ..Default::default()
        };
        let power = e.modify_value(
            Some(&bow),
            "minecraft:damage",
            &ctx,
            &mut self.world.random,
            0.0,
        );
        let ammo_ctx = EffectContext {
            tool: Some(ammo),
            items: Some(world_items!(self)),
            ..Default::default()
        };
        let infinity = e.has_component(&bow, "minecraft:ammo_use")
            && e.modify_value(
                Some(&bow),
                "minecraft:ammo_use",
                &ammo_ctx,
                &mut self.world.random,
                1.0,
            ) == 0.0;
        (f64::from(power), infinity)
    }
    /// `EnchantmentHelper.onProjectileSpawned` ignite effects of the held bow
    /// (flame): the seconds the new arrow burns for.
    pub(super) fn bow_projectile_ignite(&mut self) -> Option<f32> {
        let bow = self.held().cloned()?;
        let ctx = EffectContext {
            this: Some("minecraft:arrow"),
            items: Some(world_items!(self)),
            ..Default::default()
        };
        let mut ignite: Option<f32> = None;
        for (id, level) in bow.enchantments() {
            let Some(def) = world_stations!(self).enchantments.get(id) else {
                continue;
            };
            for effect in def.effects["minecraft:projectile_spawned"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if effect["effect"]["type"] != "minecraft:ignite" {
                    continue;
                }
                let ok = effect.get("requirements").is_none_or(|r| {
                    world_stations!(self).enchantments.condition(
                        r,
                        *level,
                        &ctx,
                        &mut self.world.random,
                    )
                });
                if ok {
                    let seconds =
                        horizon_client::enchant::level_value(&effect["effect"]["duration"], *level);
                    ignite = Some(ignite.map_or(seconds, |s: f32| s.max(seconds)));
                }
            }
        }
        ignite
    }
    /// Soul Speed (`data/minecraft/enchantment/soul_speed.json`), the parts of
    /// `Enchantment.runLocationChangedEffects` and `tick` that file uses. The
    /// `location_changed` effects run when the player enters a new block, lands,
    /// or its boots change:
    /// - the speed and movement efficiency modifiers turn on over a soul speed
    ///   block (not flying, not riding) and stay on while airborne, then off
    ///   (`enchantment_active_check`);
    /// - the boots lose 1 durability with a 4% chance when on such a block.
    ///
    /// Every fifth tick the player walking on one also gets a soul particle
    /// (returned as its position and velocity, for the caller to show or send
    /// to the players around) and sometimes a sound. Runs for the window's own
    /// player and for each guest on the server (`guest_server_tick`); a remote
    /// client leaves it to its server.
    pub(super) fn tick_soul_speed(&mut self) -> Option<([f64; 3], [f64; 3])> {
        const ID: &str = "minecraft:soul_speed";
        let player = self.player.as_mut()?;
        if player.client_side {
            return None;
        }
        let level = self.armor[3]
            .as_ref()
            .map_or(0, |s| s.enchantment_level(ID));
        let position = player.position;
        let (on_ground, flying) = (player.ground.on_ground, player.flying);
        let moved = position.subtract(player.old_position);
        let (tick, width) = (player.health.tick_count, player.dimensions.width);
        let fx = &mut player.location_effects;
        let on_soul = fx.on_soul_speed_block;
        let block = BlockPos::containing(position);
        let changed_block = fx.block.replace(block) != Some(block);
        let landed = std::mem::take(&mut fx.landed);
        // Changed boots: `stopLocationBasedEffects`, then the effects run again.
        let equipped = std::mem::replace(&mut fx.boots_level, level) != level;
        let was_active = fx.applied_level;
        let mut active = was_active > 0 && !equipped;
        let mut wear = false;
        if level > 0 && (changed_block || landed || equipped) {
            let riding = self.riding.is_some();
            let wanted = !riding && !flying && (on_soul || (active && !on_ground));
            active = wanted;
            // `random_chance` is the first term of the wear's `all_of`: it
            // draws from the level random before the block is looked at.
            let roll = self.world.random.next_float() < 0.04;
            wear = roll && on_ground && on_soul;
        }
        fx.applied_level = if active { level } else { 0 };
        // `Entity.getKnownMovement` horizontal speed of at least 1.0E-5.
        let walking = moved.x * moved.x + moved.z * moved.z >= 1.0e-10;
        let tick_effects = level > 0 && !flying && on_ground && walking && on_soul && tick % 5 == 0;
        // The attribute effects were applied to the player before: swap them.
        if was_active > 0 && (!active || equipped) {
            for (attribute, id, _, op) in
                soul_speed_modifiers(&world_stations!(self).enchantments, was_active)
            {
                let _ = player.set_modifier(&attribute, &id, 0.0, &op, false);
            }
        }
        if active && (was_active == 0 || equipped) {
            for (attribute, id, amount, op) in
                soul_speed_modifiers(&world_stations!(self).enchantments, level)
            {
                let _ = player.set_modifier(&attribute, &id, amount, &op, true);
            }
        }
        if wear && !self.creative {
            self.wear_boots(1);
        }
        if level == 0 {
            return None;
        }
        let r = &mut self.world.random;
        // `spawn_particles`: in the bounding box, 0.1 above the feet, thrown
        // back against the movement (-0.2) and up (0.1).
        let particle = tick_effects.then(|| {
            let x = position.x + (r.next_double() - 0.5) * f64::from(width);
            let z = position.z + (r.next_double() - 0.5) * f64::from(width);
            (
                [x, position.y + 0.1, z],
                [moved.x * -0.2, 0.1, moved.z * -0.2],
            )
        });
        // `play_sound`: its `random_chance` (35%) comes first in its `all_of`,
        // so the level random is drawn every tick the boots are worn; volume
        // 0.6, pitch 0.6 to 1.0.
        if r.next_float() < 0.35 && tick_effects {
            let pitch = r.next_float() * 0.4 + 0.6;
            self.audio.play(
                "minecraft:particle.soul_escape",
                Some([position.x, position.y, position.z]),
                0.6,
                pitch,
            );
        }
        particle
    }
    /// `ItemStack.hurtAndBreak` on the worn boots (`change_item_damage`):
    /// Unbreaking applies, and they break when worn out.
    fn wear_boots(&mut self, amount: u32) {
        let Some(stack) = self.armor[3].clone() else {
            return;
        };
        let loss = self.wear(&stack, amount);
        let max = self
            .res
            .items()
            .get(&stack.item)
            .map_or(0, |info| info.max_damage);
        if max == 0 {
            return;
        }
        let Some(boots) = self.armor[3].as_mut() else {
            return;
        };
        boots.damage += loss;
        if boots.damage >= max {
            self.armor[3] = None;
            // LivingEntity.onEquippedItemBroken: the broken boots.
            self.player_equipment_broke(
                horizon_world::player_inventory::EquipmentSlot::Feet,
                &stack,
            );
            self.apply_equipment();
        }
    }
    /// `EnchantmentHelper.runLocationChangedEffects` for the worn armor of the
    /// player, run on the server once the player has moved: `LivingEntity.baseTick`
    /// runs it when the block position changed, `checkFallDamage` when it lands.
    /// `from` and `was_on_ground` are where and how the tick began.
    pub(super) fn location_changed_effects(&mut self, from: [f64; 3], was_on_ground: bool) {
        let Some(p) = self.player.as_ref() else {
            return;
        };
        let at = [p.position.x, p.position.y, p.position.z];
        let on_ground = p.ground.on_ground;
        let cell = |v: [f64; 3]| v.map(|c| c.floor() as i32);
        if cell(from) == cell(at) && !(on_ground && !was_on_ground) {
            return;
        }
        let riding = self.riding.is_some();
        let effects = location_disks(
            &self.stations().enchantments,
            self.armor.iter().zip(["head", "chest", "legs", "feet"]),
            on_ground,
            riding,
        );
        for (effect, level) in effects {
            self.location_effect(&effect, level, at, Who::Player, Target::Player);
        }
    }
    /// `LivingEntity.onChangedBlock`, landing and `collectEquipmentChanges`
    /// for an armor stand: run location effects before travel (including a
    /// piston push), on landing, and for newly equipped items.
    pub(super) fn armor_stand_location_effects(&mut self, index: usize, landed: bool) {
        let stand = &mut self.armor_stands[index];
        let block = BlockPos::containing(stand.position);
        let moved = !landed && stand.enchantment_block.replace(block) != Some(block);
        let changed: [bool; 6] =
            std::array::from_fn(|i| stand.equipment[i] != stand.enchantment_equipment[i]);
        if !moved && !landed && !changed.iter().any(|c| *c) {
            return;
        }
        let id = stand.id;
        let told: Vec<_> = (0..6)
            .filter(|&i| changed[i])
            .map(|i| {
                let slot = horizon_client::entities::ArmorStand::SLOTS[i];
                (
                    slot,
                    stand.enchantment_equipment[i].clone(),
                    stand.equipment[i].clone(),
                )
            })
            .collect();
        stand.enchantment_equipment.clone_from(&stand.equipment);
        if self.remote.is_none() && !self.options.execution_role.is_client() {
            for (slot, from, to) in told {
                self.native_living_equipment_change(
                    id,
                    "minecraft:armor_stand",
                    slot,
                    from.as_ref(),
                    to.as_ref(),
                );
            }
        }
        let stand = &self.armor_stands[index];
        let at = [stand.position.x, stand.position.y, stand.position.z];
        let stand_id = stand.id;
        let who = Who::Mob(stand_id);
        let equipment = stand
            .equipment
            .iter()
            .zip(horizon_client::entities::ArmorStand::SLOTS)
            .enumerate()
            .filter(|(i, _)| moved || landed || changed[*i])
            .filter(|(_, (stack, _))| {
                moved
                    || landed
                    || !stack.as_ref().is_some_and(|stack| {
                        let data = stack.data();
                        let component = |id| data.and_then(|data| data.other(id));
                        let max_damage = match component("minecraft:max_damage") {
                            Some(horizon_world::nbt::Tag::Int(value)) => *value as u32,
                            _ => self
                                .res
                                .items()
                                .get(&stack.item)
                                .map_or(0, |i| i.max_damage),
                        };
                        max_damage > 0
                            && component("minecraft:unbreakable").is_none()
                            && component("!minecraft:max_damage").is_none()
                            && component("!minecraft:damage").is_none()
                            && stack.damage >= max_damage
                    })
            })
            .map(|(_, item)| item);
        let effects = location_disks(
            &self.stations().enchantments,
            equipment,
            stand.on_ground,
            stand.vehicle.is_some(),
        );
        for (effect, level) in effects {
            self.location_effect(&effect, level, at, who, Target::Stand(stand_id));
        }
    }
    /// One `location_changed` effect: the frost walker disk, or an
    /// `EnchantmentEntityEffect` through its default `onChangedBlock` -> `apply`.
    fn location_effect(
        &mut self,
        effect: &Value,
        level: u32,
        at: [f64; 3],
        who: Who,
        target: Target,
    ) {
        if effect["type"]
            .as_str()
            .map(|t| t.trim_start_matches("minecraft:"))
            == Some("replace_disk")
        {
            self.replace_disk(effect, level, at, who);
        } else {
            self.apply_entity_effect(effect, level, at, who, target);
        }
    }
    /// `Level.setBlock(pos, state, UPDATE_ALL)` and its level events; true
    /// when the block changed (`setBlock`'s return).
    fn place_block(&mut self, pos: [i32; 3], state: BlockStateId) -> bool {
        let placed = self.with_level(|b, level, ticks| {
            b.set_block(
                level,
                ticks,
                BlockPos::new(pos[0], pos[1], pos[2]),
                state,
                horizon_world::level::flags::UPDATE_ALL,
            )
        });
        let _ = self.process_level_events();
        placed
    }
    /// `ReplaceBlock.apply`: replace the block at the offset position when
    /// the `block_state` provider's state differs and the predicate passes,
    /// then post its optional game event.
    fn replace_block(&mut self, effect: &Value, at: [f64; 3], who: Who) {
        let offset = cell_offset(effect);
        let pos = [0, 1, 2].map(|i| at[i].floor() as i32 + offset[i]);
        let registry = self.pack.assets.registry;
        let Some(new) =
            state_provider_state(registry, &effect["block_state"], &mut self.world.random)
        else {
            return;
        };
        if !effect["predicate"].is_null() && !self.disk_predicate(&effect["predicate"], pos, new) {
            return;
        }
        if self.world.block(pos[0], pos[1], pos[2]) == new || !self.place_block(pos, new) {
            return;
        }
        if let Some(event) = effect_game_event(effect) {
            self.post_block_game_event(event, pos, Some(who), Some(new));
        }
    }
    /// `SetBlockProperties.apply`: apply the effect's block state properties at
    /// the offset position, set the block with update-all when it changed, and
    /// post its optional game event.
    fn set_block_properties(&mut self, effect: &Value, at: [f64; 3], who: Who) {
        let offset = cell_offset(effect);
        let pos = [0, 1, 2].map(|i| at[i].floor() as i32 + offset[i]);
        let old = self.world.block(pos[0], pos[1], pos[2]);
        let registry = self.pack.assets.registry;
        let new = apply_block_properties(registry, old, &effect["properties"]);
        if new == old || !self.place_block(pos, new) {
            return;
        }
        if let Some(event) = effect_game_event(effect) {
            self.post_block_game_event(event, pos, Some(who), Some(new));
        }
    }
    /// `RunFunction.apply`: run the named data function at the effect position
    /// as the entity with its rotation, permission 2 and suppressed output.
    fn run_function_effect(&mut self, effect: &Value, at: [f64; 3], target: Target) {
        let Some(name) = effect["function"].as_str() else {
            return;
        };
        let id = if name.contains(':') {
            name.to_owned()
        } else {
            format!("minecraft:{name}")
        };
        self.ensure_datapacks();
        if !self.fns.store.functions.contains_key(&id) {
            log::error!("Enchantment run_function effect failed for non-existent function {id}");
            return;
        }
        let source = function_source(target, at, self.target_rotation(target), self.dim);
        let permission = self.fns.permission.replace(2);
        let callback = self.exec.callback.take();
        self.run_function_by_id(&id, None, source);
        self.exec.callback = callback;
        self.fns.permission = permission;
    }
    /// `AllOf.EntityEffects` over the `EnchantmentEntityEffect`s Horizon runs:
    /// `replace_block`, `set_block_properties` and `run_function`; returns true
    /// when the effect was one of them.
    fn apply_entity_effect(
        &mut self,
        effect: &Value,
        _level: u32,
        at: [f64; 3],
        who: Who,
        target: Target,
    ) -> bool {
        match effect["type"]
            .as_str()
            .map(|t| t.trim_start_matches("minecraft:"))
        {
            Some("all_of") => {
                let effects: Vec<Value> = effect["effects"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .cloned()
                    .collect();
                let mut applied = false;
                for e in effects {
                    applied |= self.apply_entity_effect(&e, _level, at, who, target);
                }
                applied
            }
            Some("replace_block") => {
                self.replace_block(effect, at, who);
                true
            }
            Some("set_block_properties") => {
                self.set_block_properties(effect, at, who);
                true
            }
            Some("run_function") => {
                self.run_function_effect(effect, at, target);
                true
            }
            _ => false,
        }
    }
    /// `ReplaceDisk.apply`: the blocks of the disk around `at` that pass the
    /// predicate become the `block_state` provider's state, and each placement
    /// is a game event.
    fn replace_disk(&mut self, effect: &Value, level: u32, at: [f64; 3], who: Who) {
        let registry = self.pack.assets.registry;
        let Some(new) =
            state_provider_state(registry, &effect["block_state"], &mut self.world.random)
        else {
            return;
        };
        let radius = level_value(&effect["radius"], level) as i32;
        let height = level_value(&effect["height"], level) as i32;
        let offset = cell_offset(effect);
        let center = [0, 1, 2].map(|i| at[i].floor() as i32 + offset[i]);
        let event = effect["trigger_game_event"].as_str() == Some("minecraft:block_place");
        for dy in (height - 1).min(0)..=0 {
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    let pos = [center[0] + dx, center[1] + dy, center[2] + dz];
                    let (x, z) = (
                        f64::from(pos[0]) + 0.5 - at[0],
                        f64::from(pos[2]) + 0.5 - at[2],
                    );
                    if x * x + z * z >= f64::from(radius * radius)
                        || !self.disk_predicate(&effect["predicate"], pos, new)
                        || self.level_set(pos, new).is_err()
                    {
                        continue;
                    }
                    if event {
                        self.post_block_game_event(
                            "minecraft:block_place",
                            pos,
                            Some(who),
                            Some(new),
                        );
                    }
                }
            }
        }
    }
    /// The `BlockPredicate` subset the disk effect uses, tested at `pos`; no
    /// predicate matches everything.
    fn disk_predicate(&mut self, p: &Value, pos: [i32; 3], placed: BlockStateId) -> bool {
        if p.is_null() {
            return true;
        }
        let offset = cell_offset(p);
        let at = [0, 1, 2].map(|i| pos[i] + offset[i]);
        let state = self.world.block(at[0], at[1], at[2]);
        let b = self.res.behaviours();
        let names = |v: &Value| -> Vec<String> {
            match v {
                Value::String(s) => vec![s.clone()],
                Value::Array(a) => a
                    .iter()
                    .filter_map(|n| n.as_str().map(String::from))
                    .collect(),
                _ => Vec::new(),
            }
        };
        match p["type"].as_str().unwrap_or("") {
            "minecraft:all_of" => p["predicates"]
                .as_array()
                .into_iter()
                .flatten()
                .all(|q| self.disk_predicate(q, pos, placed)),
            // `MatchingBlockTagPredicate`
            "minecraft:matching_block_tag" => b
                .tag(p["tag"].as_str().unwrap_or("").trim_start_matches('#'))
                .is_some_and(|t| t.contains(b.block(state))),
            // `MatchingBlocksPredicate`
            "minecraft:matching_blocks" => {
                names(&p["blocks"]).iter().any(|n| n == b.table.name(state))
            }
            // `MatchingFluidsPredicate`: Fluids.WATER is the source.
            "minecraft:matching_fluids" => {
                let fluid = b.fluid(state);
                names(&p["fluids"]).iter().any(|n| match n.as_str() {
                    "minecraft:water" => fluid.kind() == FluidKind::Water && fluid.is_source(),
                    "minecraft:flowing_water" => {
                        fluid.kind() == FluidKind::Water && !fluid.is_source()
                    }
                    _ => false,
                })
            }
            // `UnobstructedPredicate`: no building-blocking entity in the block.
            "minecraft:unobstructed" => self.with_level(|_, level, _| {
                level.is_unobstructed(BlockPos::new(pos[0], pos[1], pos[2]), placed)
            }),
            _ => false,
        }
    }
    /// Whether a worn enchantment gives immunity to `#burn_from_stepping`
    /// damage (frost walker's `minecraft:damage_immunity`).
    pub(crate) fn wears_burn_from_stepping_immunity(&self) -> bool {
        self.armor
            .iter()
            .zip(["head", "chest", "legs", "feet"])
            .any(|(stack, slot)| {
                stack
                    .iter()
                    .flat_map(ItemStack::enchantments)
                    .any(|(id, _)| {
                        self.stations().enchantments.get(id).is_some_and(|def| {
                            def.effects.get("minecraft:damage_immunity").is_some()
                                && def
                                    .slots
                                    .iter()
                                    .any(|s| s == slot || s == "armor" || s == "any")
                        })
                    })
            })
    }
    /// Enchantment attribute modifiers of active equipment, including held Efficiency.
    /// Each piece's modifier id ends with its slot (`EnchantmentAttributeEffect.idForSlot`),
    /// so the same enchantment on two pieces stacks instead of replacing itself.
    pub(super) fn apply_enchantment_attributes(&mut self) {
        let mut wanted: Vec<(String, String, f64, String)> = Vec::new();
        for (stack, slot) in self
            .armor
            .iter()
            .zip(["head", "chest", "legs", "feet"])
            .chain([
                (&self.inventory[self.selected], "mainhand"),
                (&self.offhand, "offhand"),
            ])
        {
            let Some(stack) = stack else { continue };
            for (attr, id, amount, op, group) in self.stations().enchantments.modifier_rows(stack) {
                if super::equipment_modifier_applies(&group, slot) {
                    wanted.push((attr, format!("{id}/{slot}"), amount, op));
                }
            }
        }
        let Some(p) = self.player.as_mut() else {
            return;
        };
        for (attr, id, _, op) in std::mem::take(&mut self.potions.enchant_modifiers) {
            let _ = p.set_modifier_unclamped(&attr, &id, 0.0, &op, false);
        }
        for (attr, id, amount, op) in &wanted {
            let _ = p.set_modifier_unclamped(attr, id, *amount, op, true);
        }
        let _ = p.clamp_health_to_max();
        self.potions.enchant_modifiers = wanted;
    }
}

/// `EnchantmentHelper.runLocationChangedEffects`: the replace-disk effects of
/// active equipment slots, with the wearer's ground/passenger requirements.
fn location_disks<'a>(
    enchantments: &Enchantments,
    equipment: impl IntoIterator<Item = (&'a Option<ItemStack>, &'static str)>,
    on_ground: bool,
    riding: bool,
) -> Vec<(Value, u32)> {
    let mut disks = Vec::new();
    for (stack, slot) in equipment {
        let Some(stack) = stack else { continue };
        for (id, level) in stack.enchantments() {
            let Some(def) = enchantments.get(id) else {
                continue;
            };
            let armor = matches!(slot, "head" | "chest" | "legs" | "feet");
            let hand = matches!(slot, "mainhand" | "offhand");
            if !def.slots.iter().any(|s| {
                s == slot || s == "any" || (s == "armor" && armor) || (s == "hand" && hand)
            }) {
                continue;
            }
            for effect in def.effects["minecraft:location_changed"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if supported_location_effect(&effect["effect"])
                    && location_requirements(&effect["requirements"], on_ground, riding)
                {
                    disks.push((effect["effect"].clone(), *level));
                }
            }
        }
    }
    disks
}

/// Soul Speed's `attribute` effects at `level` (attribute, id, amount, operation),
/// the id taking the boots slot like `EnchantmentAttributeEffect.idForSlot`.
fn soul_speed_modifiers(
    enchantments: &Enchantments,
    level: u32,
) -> Vec<(String, String, f64, String)> {
    let Some(e) = enchantments.get("minecraft:soul_speed") else {
        return Vec::new();
    };
    e.effects["minecraft:location_changed"][0]["effect"]["effects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["type"] == "minecraft:attribute")
        .map(|a| {
            (
                a["attribute"].as_str().unwrap_or("").to_owned(),
                format!("{}/feet", a["id"].as_str().unwrap_or("")),
                f64::from(level_value(&a["amount"], level)),
                a["operation"].as_str().unwrap_or("add_value").to_owned(),
            )
        })
        .collect()
}

/// An effect's or predicate's `offset` vector (zero when absent).
fn cell_offset(v: &Value) -> [i32; 3] {
    let at = |i: usize| {
        v["offset"]
            .get(i)
            .and_then(Value::as_i64)
            .map_or(0, |n| n as i32)
    };
    [at(0), at(1), at(2)]
}
/// The loot-condition subset a `location_changed` effect requires of the
/// wearer: standing on the ground and not riding (frost walker).
fn location_requirements(req: &Value, on_ground: bool, riding: bool) -> bool {
    match req["type"].as_str().unwrap_or("") {
        "" if req.is_null() => true,
        "minecraft:all_of" => req["terms"]
            .as_array()
            .into_iter()
            .flatten()
            .all(|t| location_requirements(t, on_ground, riding)),
        "minecraft:inverted" => !location_requirements(&req["term"], on_ground, riding),
        "minecraft:entity_properties" => {
            let p = &req["predicate"];
            p["minecraft:flags"]["is_on_ground"]
                .as_bool()
                .is_none_or(|v| v == on_ground)
                && (p["minecraft:vehicle"].is_null() || riding)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Dim, commands::Target};
    use super::{
        apply_block_properties, block_break_speed_factor, effect_game_event, function_source,
        has_entity_effect, impulse_vector, state_provider_state, supported_location_effect,
    };
    use horizon_client::mobs::Who;
    use horizon_core::{
        geometry::Vec3,
        random::{LegacyRandom, RandomSource},
    };
    use horizon_world::{
        DATA_VERSION,
        nbt::Tag,
        registry::{BlockRegistry, BlockStateId},
    };
    use serde_json::json;

    fn test_registry() -> BlockRegistry {
        let state = |name: &str, property: Option<(&str, &str)>| {
            let mut fields = vec![("Name", Tag::String(name.into()))];
            if let Some((key, value)) = property {
                fields.push((
                    "Properties",
                    Tag::compound([(key, Tag::String(value.into()))]),
                ));
            }
            Tag::compound(fields)
        };
        BlockRegistry::from_nbt(&Tag::compound([
            ("DataVersion", Tag::Int(DATA_VERSION)),
            (
                "states",
                Tag::List(vec![
                    Tag::String("minecraft:air".into()),
                    state("minecraft:test_block", Some(("axis", "x"))),
                    state("minecraft:test_block", Some(("axis", "y"))),
                    state("minecraft:test_block", Some(("axis", "z"))),
                    state("minecraft:test_slab", Some(("type", "bottom"))),
                    state("minecraft:test_slab", Some(("type", "top"))),
                ]),
            ),
            (
                "defaults",
                Tag::compound([
                    ("minecraft:air", Tag::Int(0)),
                    ("minecraft:test_block", Tag::Int(1)),
                    ("minecraft:test_slab", Tag::Int(4)),
                ]),
            ),
        ]))
        .unwrap()
    }

    /// 1.21.5 `BlockStateProvider.CODEC` writes `{type, state}`; 26.x writes
    /// the state inline as `{id, properties}`.
    #[test]
    fn block_state_providers_read_both_data_shapes() {
        let registry = test_registry();
        let mut random = LegacyRandom::new(42);
        let y = BlockStateId(2);
        let simple = json!({
            "type": "minecraft:simple_state_provider",
            "state": {"Name": "minecraft:test_block", "Properties": {"axis": "y"}}
        });
        assert_eq!(
            state_provider_state(&registry, &simple, &mut random),
            Some(y)
        );
        let inline = json!({"id": "minecraft:test_block", "properties": {"axis": "y"}});
        assert_eq!(
            state_provider_state(&registry, &inline, &mut random),
            Some(y)
        );
        let missing = json!({
            "type": "minecraft:simple_state_provider",
            "state": {"Name": "minecraft:unknown"}
        });
        assert_eq!(state_provider_state(&registry, &missing, &mut random), None);
        // WeightedList.getRandom: nextInt(total) then subtract weights in order.
        let weighted = json!({
            "type": "minecraft:weighted_state_provider",
            "entries": [
                {"data": {"Name": "minecraft:test_block", "Properties": {"axis": "x"}}, "weight": 1},
                {"data": {"Name": "minecraft:test_block", "Properties": {"axis": "y"}}, "weight": 3}
            ]
        });
        let mut expected = LegacyRandom::new(7);
        let pick = if expected.next_int_bound(4).unwrap() < 1 {
            1
        } else {
            2
        };
        assert_eq!(
            state_provider_state(&registry, &weighted, &mut LegacyRandom::new(7)),
            Some(BlockStateId(pick))
        );
        let empty = json!({"type": "minecraft:weighted_state_provider", "entries": []});
        assert_eq!(
            state_provider_state(&registry, &empty, &mut LegacyRandom::new(7)),
            None
        );
    }

    /// `BlockItemStateProperties.apply`: only the block's own properties with
    /// legal values change the state.
    #[test]
    fn block_item_state_properties_apply_known_values_only() {
        let registry = test_registry();
        let x = BlockStateId(1);
        let y = BlockStateId(2);
        assert_eq!(
            apply_block_properties(&registry, x, &json!({"axis": "y"})),
            y
        );
        assert_eq!(
            apply_block_properties(&registry, y, &json!({"axis": "y"})),
            y
        );
        assert_eq!(
            apply_block_properties(&registry, x, &json!({"axis": "nope"})),
            x
        );
        assert_eq!(
            apply_block_properties(&registry, x, &json!({"unknown": "y"})),
            x
        );
        assert_eq!(
            apply_block_properties(&registry, x, &json!({"axis": "y", "unknown": "1"})),
            y
        );
        assert_eq!(
            apply_block_properties(&registry, x, &json!({"type": "top"})),
            x
        );
        assert_eq!(
            apply_block_properties(&registry, BlockStateId(4), &json!({"type": "top"})),
            BlockStateId(5)
        );
    }

    #[test]
    fn effect_events_and_entity_effects_are_recognised() {
        assert_eq!(
            effect_game_event(&json!({"trigger_game_event": "minecraft:block_change"})),
            Some("minecraft:block_change")
        );
        assert_eq!(
            effect_game_event(&json!({"trigger_game_event": "block_place"})),
            Some("minecraft:block_place")
        );
        assert_eq!(
            effect_game_event(&json!({"trigger_game_event": "minecraft:unknown"})),
            None
        );
        assert_eq!(effect_game_event(&json!({})), None);
        let all_of = json!({"type": "minecraft:all_of", "effects": [
            {"type": "minecraft:play_sound"},
            {"type": "minecraft:replace_block"}
        ]});
        assert!(has_entity_effect(&all_of));
        assert!(!has_entity_effect(&json!({"type": "minecraft:explode"})));
        assert!(supported_location_effect(
            &json!({"type": "minecraft:replace_disk"})
        ));
        assert!(supported_location_effect(&all_of));
        assert!(!supported_location_effect(
            &json!({"type": "minecraft:attribute"})
        ));
    }

    #[test]
    fn run_function_source_runs_suppressed_as_the_entity() {
        let source = function_source(
            Target::Player,
            [3.5, 64.0, -2.5],
            [90.0, 30.0],
            Dim::Overworld,
        );
        assert_eq!(source.entity, Some(Target::Player));
        assert_eq!(source.pos, [3.5, 64.0, -2.5]);
        assert_eq!(source.rot, [90.0, 30.0]);
        assert!(source.silent);
        assert!(!source.eyes);
    }

    #[test]
    fn replace_set_properties_and_run_function_effects_act_on_the_world() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut game = crate::game::native_machines::tests::server_game();
        let at = [8.5, 64.0, 8.5];
        let place = json!({
            "type": "minecraft:replace_block",
            "block_state": {
                "type": "minecraft:simple_state_provider",
                "state": {"Name": "minecraft:oak_log", "Properties": {"axis": "x"}}
            },
            "trigger_game_event": "minecraft:block_place"
        });
        game.replace_block(&place, at, Who::Player);
        let placed = game.world.block(8, 64, 8);
        assert_eq!(&*game.res.facts().get(placed).name, "minecraft:oak_log");
        assert_eq!(
            game.pack
                .assets
                .registry
                .state(placed)
                .unwrap()
                .properties
                .get("axis")
                .map(String::as_str),
            Some("x")
        );
        let change = json!({
            "type": "minecraft:set_block_properties",
            "properties": {"axis": "y"},
            "trigger_game_event": "minecraft:block_change"
        });
        game.set_block_properties(&change, at, Who::Player);
        let changed = game.world.block(8, 64, 8);
        assert_eq!(&*game.res.facts().get(changed).name, "minecraft:oak_log");
        assert_eq!(
            game.pack
                .assets
                .registry
                .state(changed)
                .unwrap()
                .properties
                .get("axis")
                .map(String::as_str),
            Some("y")
        );
        let blocked = json!({
            "type": "minecraft:replace_block",
            "predicate": {"type": "minecraft:matching_blocks", "blocks": "minecraft:air"},
            "block_state": {
                "type": "minecraft:simple_state_provider",
                "state": {"Name": "minecraft:stone"}
            }
        });
        game.replace_block(&blocked, at, Who::Player);
        assert_eq!(
            &*game.res.facts().get(game.world.block(8, 64, 8)).name,
            "minecraft:oak_log"
        );
        game.fns.store.functions.insert(
            "test:place".into(),
            horizon_client::datapack::Function {
                id: "test:place".into(),
                lines: vec![horizon_client::datapack::FunctionLine::Command(
                    "setblock 2 64 2 minecraft:stone".into(),
                )],
                parameters: Vec::new(),
            },
        );
        game.build_registries();
        game.run_function_effect(&json!({"function": "test:place"}), at, Target::Player);
        assert_eq!(
            &*game.res.facts().get(game.world.block(2, 64, 2)).name,
            "minecraft:stone"
        );
    }

    /// 1.21.5 `frost_walker.json` writes `block_state` as a
    /// `simple_state_provider` holding frosted ice, not the inline
    /// `{id, properties}` state 26.x writes; `ReplaceDisk` must read it.
    #[test]
    fn replace_disk_reads_a_simple_state_provider_block_state() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut game = crate::game::native_machines::tests::server_game();
        let at = [8.5, 64.0, 8.5];
        let water = game
            .pack
            .assets
            .registry
            .default_state("minecraft:water")
            .unwrap();
        game.world.set(8, 63, 8, water).unwrap();
        let disk = json!({
            "type": "minecraft:replace_disk",
            "block_state": {
                "type": "minecraft:simple_state_provider",
                "state": {
                    "Name": "minecraft:frosted_ice",
                    "Properties": {"age": "0"}
                }
            },
            "height": 1.0,
            "offset": [0, -1, 0],
            "predicate": {
                "type": "minecraft:all_of",
                "predicates": [
                    {"type": "minecraft:matching_blocks", "blocks": "minecraft:water"},
                    {"type": "minecraft:matching_fluids", "fluids": "minecraft:water"}
                ]
            },
            "radius": 1.0,
            "trigger_game_event": "minecraft:block_place"
        });
        game.replace_disk(&disk, 1, at, Who::Player);
        let placed = game.world.block(8, 63, 8);
        assert_eq!(
            &*game.res.facts().get(placed).name,
            "minecraft:frosted_ice"
        );
        assert_eq!(
            game.pack
                .assets
                .registry
                .state(placed)
                .unwrap()
                .properties
                .get("age")
                .map(String::as_str),
            Some("0")
        );
    }

    /// #4094: `BLOCK_BREAK_SPEED` is a multiplier on the destroy speed.
    #[test]
    fn block_break_speed_is_a_destroy_speed_multiplier() {
        assert_eq!(block_break_speed_factor(None), 1.0);
        assert_eq!(block_break_speed_factor(Some(1.0)), 1.0);
        assert_eq!(block_break_speed_factor(Some(0.5)), 0.5);
        assert_eq!(block_break_speed_factor(Some(2.0)), 2.0);
        assert_eq!(8.0 * block_break_speed_factor(Some(0.5)), 4.0);
        assert_eq!(8.0 * block_break_speed_factor(Some(2.0)), 16.0);
    }

    /// Values from 1.21.5's `Mth.sin`/`Mth.cos` on
    /// `degrees * (float)(Math.PI / 180.0)` and the pitch-then-yaw rotation
    /// `ApplyEntityImpulse` uses, computed with the 1.21.5 named server jar.
    #[test]
    fn apply_impulse_turns_the_direction_with_the_mth_sine_table() {
        let close = |got: Vec3, expected: [f64; 3]| {
            assert!(
                (got.x - expected[0]).abs() < 1e-12
                    && (got.y - expected[1]).abs() < 1e-12
                    && (got.z - expected[2]).abs() < 1e-12,
                "got {got:?}, expected {expected:?}"
            );
        };
        close(
            impulse_vector(30.0, 45.0, [0.0, 0.0, 1.0], [1.0, 1.0, 1.0], 1.0),
            [
                -0.353_533_807_331_666_95,
                -0.707_106_769_084_930_4,
                0.612_383_709_579_692_2,
            ],
        );
        close(
            impulse_vector(90.0, 0.0, [1.0, 0.0, 0.0], [1.0, 2.0, 3.0], 2.0),
            [2.449_293_705_170_335_7e-16, 0.0, 6.0],
        );
        close(
            impulse_vector(0.0, 0.0, [1.0, 2.0, 3.0], [0.5, 1.5, 2.5], 1.25),
            [0.625, 3.75, 9.375],
        );
        close(
            impulse_vector(123.4, -37.5, [0.25, -0.5, 0.75], [2.0, 0.5, 1.5], 0.75),
            [
                -1.332_679_864_880_102_4,
                0.022_449_782_118_201_256,
                -0.322_134_541_885_631_6,
            ],
        );
    }
}
