//! Fall damage of living entities and the player: 1.21.5's `LivingEntity.causeFallDamage`,
//! `calculateFallDamage` and `Player.causeFallDamage` with the player's impulse context.
use horizon_core::geometry::Vec3;

/// `Player`'s `currentImpulseImpactPos`, `ignoreFallDamageFromCurrentImpulse` and
/// `currentImpulseContextResetGraceTime`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImpulseContext {
    pub reset_grace_time: i32,
    pub impact_position: Option<Vec3>,
    pub ignore_fall_damage: bool,
}
impl ImpulseContext {
    /// `Player.setIgnoreFallDamageFromCurrentImpulse`: the grace time is 40 ticks while the
    /// fall is ignored, and cleared otherwise. The impact position is not touched.
    pub fn set_ignore_fall_damage(&mut self, ignore: bool) {
        self.ignore_fall_damage = ignore;
        self.reset_grace_time = if ignore { 40 } else { 0 };
    }
    /// `currentImpulseImpactPos = position`.
    pub fn set_impact_position(&mut self, position: Vec3) {
        self.impact_position = Some(position);
    }
    /// `Player.resetCurrentImpulseContext`.
    pub fn reset(&mut self) {
        self.reset_grace_time = 0;
        self.impact_position = None;
        self.ignore_fall_damage = false;
    }
    /// `Player.tryResetCurrentImpulseContext`.
    pub fn try_reset(&mut self) {
        if self.reset_grace_time == 0 {
            self.reset();
        }
    }
    /// `Player.tick`: the grace time runs down.
    pub fn tick(&mut self) {
        if self.reset_grace_time > 0 {
            self.reset_grace_time -= 1;
        }
    }
    /// `Player.causeFallDamage`'s `currentImpulseImpactPos != null &&
    /// ignoreFallDamageFromCurrentImpulse`.
    pub fn ignores_fall_damage(&self) -> bool {
        self.impact_position.is_some() && self.ignore_fall_damage
    }
}
/// `LivingEntity.hasLandedInLiquid`: `getDeltaMovement().y() < 1.0E-5F && isInLiquid()`.
pub fn has_landed_in_liquid(delta_y: f64, in_liquid: bool) -> bool {
    delta_y < f64::from(1.0e-5_f32) && in_liquid
}
pub trait LivingFallWorld {
    type Error;
    type Sound: Copy;
    fn impact_position(&self) -> Option<Vec3>;
    /// `ignoreFallDamageFromCurrentImpulse`.
    fn ignore_fall_damage_from_impulse(&self) -> bool;
    fn y(&self) -> f64;
    fn reset_impulse(&mut self) -> Result<(), Self::Error>;
    fn try_reset_impulse(&mut self) -> Result<(), Self::Error>;
    fn immune_to_fall_damage(&mut self) -> Result<bool, Self::Error>;
    fn propagate_fall_to_passengers(
        &mut self,
        distance: f64,
        multiplier: f32,
    ) -> Result<(), Self::Error>;
    fn safe_fall_distance(&mut self) -> Result<f64, Self::Error>;
    fn fall_damage_multiplier(&mut self) -> Result<f64, Self::Error>;
    /// A host may adjust a mod block's landing damage before sounds and hurt.
    fn modify_fall_damage(&mut self, _distance: f64, damage: f32) -> Result<f32, Self::Error> {
        Ok(damage)
    }
    /// Select the entity type's small/big fall sound. Big applies above four.
    fn fall_sound(&mut self, big: bool) -> Result<Self::Sound, Self::Error>;
    fn play_fall_sound(&mut self, sound: Self::Sound) -> Result<(), Self::Error>;
    fn play_block_fall_sound(&mut self) -> Result<(), Self::Error>;
    /// Dispatch native Entity.hurt semantics (server-only), preserving its source.
    fn hurt(&mut self, damage: f32) -> Result<(), Self::Error>;
}
pub fn calculate_fall_damage<W: LivingFallWorld>(
    world: &mut W,
    distance: f64,
    multiplier: f32,
) -> Result<i32, W::Error> {
    if world.immune_to_fall_damage()? {
        return Ok(0);
    }
    let power = distance + 1.0e-6 - world.safe_fall_distance()?;
    Ok((power * f64::from(multiplier) * world.fall_damage_multiplier()?).floor() as i32)
}
fn java_min(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        a
    } else if b.is_nan() {
        b
    } else if a == 0.0 && b == 0.0 {
        f64::from_bits(a.to_bits() | b.to_bits())
    } else {
        a.min(b)
    }
}
/// `Entity.causeFallDamage` then `LivingEntity.causeFallDamage`: riders get the fall (unless
/// the entity is fall damage immune), the damage is `calculateFallDamage`, and a positive one
/// sounds, hurts and returns true. Entity-type overrides (horses, llamas, frogs, goats...) are
/// a separate dispatch layer. The same damage source must be retained by the provider for
/// riders and the final hurt call.
pub fn cause_living_fall_damage<W: LivingFallWorld>(
    world: &mut W,
    distance: f64,
    multiplier: f32,
) -> Result<bool, W::Error> {
    // Base Entity.causeFallDamage returns false, even after notifying riders.
    if !world.immune_to_fall_damage()? {
        world.propagate_fall_to_passengers(distance, multiplier)?;
    }
    let damage = calculate_fall_damage(world, distance, multiplier)?;
    let damage = world.modify_fall_damage(distance, damage as f32)?;
    if damage > 0.0 {
        let sound = world.fall_sound(damage > 4.0)?;
        world.play_fall_sound(sound)?;
        world.play_block_fall_sound()?;
        world.hurt(damage)?;
        Ok(true)
    } else {
        Ok(false)
    }
}
/// `Player.causeFallDamage` after the creative-flight exemption and the statistic: a fall
/// that a wind charge or mace smash waived is cut to the height above its impact position,
/// then `LivingEntity.causeFallDamage` runs when something is left to fall. A hurting fall
/// ends the impulse context; any other gives the riders the whole fall again (a second time
/// after `Entity.causeFallDamage`'s own notice when the fall was positive).
pub fn cause_player_fall_damage<W: LivingFallWorld>(
    world: &mut W,
    distance: f64,
    multiplier: f32,
) -> Result<bool, W::Error> {
    let waived = match world.impact_position() {
        Some(impact) if world.ignore_fall_damage_from_impulse() => Some(impact),
        _ => None,
    };
    let fall = if let Some(impact) = waived {
        let fall = java_min(distance, impact.y - world.y());
        if fall <= 0.0 {
            world.reset_impulse()?;
        } else {
            world.try_reset_impulse()?;
        }
        fall
    } else {
        distance
    };
    if fall > 0.0 && cause_living_fall_damage(world, fall, multiplier)? {
        world.reset_impulse()?;
        Ok(true)
    } else {
        world.propagate_fall_to_passengers(distance, multiplier)?;
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_core::geometry::Vec3;

    /// A player with 1.21.5's default attributes (safe fall distance 3, multiplier 1).
    struct Landing {
        replacement: Option<f32>,
        impulse: ImpulseContext,
        y: f64,
        safe: f64,
        multiplier: f64,
        damage: f32,
        sounds: usize,
        passengers: Vec<(f64, f32)>,
    }
    impl Landing {
        fn new() -> Self {
            Self {
                replacement: None,
                impulse: ImpulseContext::default(),
                y: 64.0,
                safe: 3.0,
                multiplier: 1.0,
                damage: 0.0,
                sounds: 0,
                passengers: Vec::new(),
            }
        }
    }
    impl LivingFallWorld for Landing {
        type Error = ();
        type Sound = bool;
        fn impact_position(&self) -> Option<Vec3> {
            self.impulse.impact_position
        }
        fn ignore_fall_damage_from_impulse(&self) -> bool {
            self.impulse.ignore_fall_damage
        }
        fn y(&self) -> f64 {
            self.y
        }
        fn reset_impulse(&mut self) -> Result<(), ()> {
            self.impulse.reset();
            Ok(())
        }
        fn try_reset_impulse(&mut self) -> Result<(), ()> {
            self.impulse.try_reset();
            Ok(())
        }
        fn immune_to_fall_damage(&mut self) -> Result<bool, ()> {
            Ok(false)
        }
        fn propagate_fall_to_passengers(&mut self, d: f64, m: f32) -> Result<(), ()> {
            self.passengers.push((d, m));
            Ok(())
        }
        fn safe_fall_distance(&mut self) -> Result<f64, ()> {
            Ok(self.safe)
        }
        fn fall_damage_multiplier(&mut self) -> Result<f64, ()> {
            Ok(self.multiplier)
        }
        fn modify_fall_damage(&mut self, _: f64, damage: f32) -> Result<f32, ()> {
            assert_eq!((self.sounds, self.damage), (0, 0.0));
            Ok(self.replacement.unwrap_or(damage))
        }
        fn fall_sound(&mut self, big: bool) -> Result<bool, ()> {
            Ok(big)
        }
        fn play_fall_sound(&mut self, _: bool) -> Result<(), ()> {
            self.sounds += 1;
            Ok(())
        }
        fn play_block_fall_sound(&mut self) -> Result<(), ()> {
            self.sounds += 1;
            Ok(())
        }
        fn hurt(&mut self, damage: f32) -> Result<(), ()> {
            self.damage = damage;
            Ok(())
        }
    }

    #[test]
    fn landing_damage_is_changed_before_sounds_and_hurt() {
        for (replacement, expected) in [(None, 10.0), (Some(2.0), 2.0), (Some(0.0), 0.0)] {
            let mut w = Landing::new();
            w.replacement = replacement;
            assert_eq!(
                cause_living_fall_damage(&mut w, 13.0, 1.0),
                Ok(expected > 0.0)
            );
            assert_eq!(w.damage, expected);
            assert_eq!(w.sounds, if expected > 0.0 { 2 } else { 0 });
        }
    }

    /// `calculateFallDamage` = `floor((distance + 1.0E-6 - safe) * modifier * multiplier)`.
    #[test]
    fn fall_damage_is_floor_of_power_times_modifier_and_multiplier() {
        let mut w = Landing::new();
        // Values worked out by hand from the formula: 3 blocks are safe, and the 1.0E-6 makes
        // exactly 4.0 hurt 1; hay is 0.2 (10 * 0.2 = 2.0000000298...), slime 0.0.
        for (distance, modifier, expected) in [
            (3.0, 1.0, 0),
            (3.99999, 1.0, 0),
            (4.0, 1.0, 1),
            (13.0, 1.0, 10),
            (13.0, 0.2, 2),
            (13.0, 0.0, 0),
            (3.0 + 2.5, 2.0, 5),
        ] {
            assert_eq!(
                calculate_fall_damage(&mut w, distance, modifier).unwrap(),
                expected,
                "{distance} x {modifier}"
            );
        }
        // A horse (safe 6, multiplier 0.5), a fox (safe 5), a jump boost II player (safe 5).
        w.safe = 6.0;
        w.multiplier = 0.5;
        assert_eq!(calculate_fall_damage(&mut w, 16.0, 1.0).unwrap(), 5);
        w.safe = 5.0;
        w.multiplier = 1.0;
        assert_eq!(calculate_fall_damage(&mut w, 8.0, 1.0).unwrap(), 3);
    }

    #[test]
    fn a_player_hurt_by_a_fall_passes_it_to_riders_once_and_ends_the_impulse() {
        let mut w = Landing::new();
        // Another explosion's impact position (no flag) waives nothing.
        w.impulse.set_impact_position(Vec3::new(0.0, 80.0, 0.0));
        assert_eq!(cause_player_fall_damage(&mut w, 13.0, 1.0), Ok(true));
        assert_eq!(w.passengers, [(13.0, 1.0)]);
        assert_eq!(w.damage, 10.0);
        assert_eq!(w.impulse, ImpulseContext::default());
    }

    /// `Player.causeFallDamage` calls `propagateFallToPassengers` again after the entity's own
    /// notice when the fall did not hurt.
    #[test]
    fn a_harmless_fall_reaches_riders_twice() {
        let mut w = Landing::new();
        assert_eq!(cause_player_fall_damage(&mut w, 2.0, 1.0), Ok(false));
        assert_eq!(w.passengers, [(2.0, 1.0), (2.0, 1.0)]);
        // A waived fall that reaches the ground reaches them once, with the whole fall.
        let mut w = Landing::new();
        w.impulse.set_impact_position(Vec3::new(0.0, 64.0, 0.0));
        w.impulse.set_ignore_fall_damage(true);
        assert_eq!(cause_player_fall_damage(&mut w, 20.0, 1.0), Ok(false));
        assert_eq!(w.passengers, [(20.0, 1.0)]);
        assert_eq!(w.impulse, ImpulseContext::default());
    }

    #[test]
    fn a_wind_charge_waives_the_fall_above_its_impact_position() {
        // Burst at y=70, landing at y=64 after falling 20 blocks: min(20, 6) = 6 -> 3 damage,
        // and the grace time keeps the context until the landing hurts.
        let mut w = Landing::new();
        w.impulse.set_impact_position(Vec3::new(0.0, 70.0, 0.0));
        w.impulse.set_ignore_fall_damage(true);
        assert_eq!(cause_player_fall_damage(&mut w, 20.0, 1.0), Ok(true));
        assert_eq!(w.damage, 3.0);
        assert_eq!(w.passengers, [(6.0, 1.0)]);
        // Landing below the impact: no fall left at all.
        let mut w = Landing::new();
        w.impulse.set_impact_position(Vec3::new(0.0, 64.0, 0.0));
        w.impulse.set_ignore_fall_damage(true);
        assert_eq!(cause_player_fall_damage(&mut w, 20.0, 1.0), Ok(false));
        assert_eq!(w.damage, 0.0);
        // Without the flag the impact position waives nothing.
        let mut w = Landing::new();
        w.impulse.set_impact_position(Vec3::new(0.0, 70.0, 0.0));
        assert_eq!(cause_player_fall_damage(&mut w, 20.0, 1.0), Ok(true));
        assert_eq!(w.damage, 17.0);
    }

    #[test]
    fn the_grace_time_keeps_the_context_until_it_runs_down() {
        let mut i = ImpulseContext::default();
        i.set_impact_position(Vec3::new(0.5, 64.0, 0.5));
        i.set_ignore_fall_damage(true);
        assert_eq!(i.reset_grace_time, 40);
        i.try_reset();
        assert!(i.ignores_fall_damage());
        for _ in 0..40 {
            i.tick();
        }
        assert_eq!(i.reset_grace_time, 0);
        i.try_reset();
        assert_eq!(i, ImpulseContext::default());
        // Clearing the flag clears the grace time but not the impact position.
        let mut i = ImpulseContext::default();
        i.set_ignore_fall_damage(true);
        i.set_impact_position(Vec3::new(1.0, 2.0, 3.0));
        i.set_ignore_fall_damage(false);
        assert_eq!(i.reset_grace_time, 0);
        assert_eq!(i.impact_position, Some(Vec3::new(1.0, 2.0, 3.0)));
        assert!(!i.ignores_fall_damage());
    }

    #[test]
    fn landing_in_a_liquid_needs_no_rise() {
        assert!(has_landed_in_liquid(-0.08, true));
        assert!(has_landed_in_liquid(0.0, true));
        assert!(!has_landed_in_liquid(0.2, true));
        assert!(!has_landed_in_liquid(-0.08, false));
        // 1.0E-5F as a double is a little below 1.0E-5.
        assert!(!has_landed_in_liquid(1.0e-5, true));
    }
}
