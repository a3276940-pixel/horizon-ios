//! Crossbows (`CrossbowItem`): charging with the start/middle/end sounds
//! (Quick Charge), loading arrows or a held firework rocket into
//! `charged_projectiles` (Multishot loads three), and shooting critical
//! arrows at power 3.15, or rockets at 1.6 for three durability, with the
//! fanned Multishot angles and their shot pitches. `Player.getProjectile`
//! finds the ammo for bows and crossbows.
use super::{Game, shield::OFFHAND_SLOT, view_vector};
use horizon_client::{
    enchant::EffectContext,
    items::ItemStack,
    mobs::Who,
    projectiles::{Projectile, ProjectileKind},
};
use horizon_core::{geometry::Vec3, random::RandomSource};

const CROSSBOW: &str = "minecraft:crossbow";
const FIREWORK_ROCKET: &str = "minecraft:firework_rocket";
const ARROW: &str = "minecraft:arrow";

/// What `getProjectile` returned: the ammunition and, while it is still the
/// stack found in the inventory, the slot it is taken from.
pub(super) struct Ammo {
    pub(super) stack: ItemStack,
    pub(super) slot: Option<usize>,
}

/// `ProjectileWeaponItem.ARROW_ONLY`, for the arrows Horizon shoots.
fn is_arrow(stack: &ItemStack) -> bool {
    matches!(
        &*stack.item,
        "minecraft:arrow" | "minecraft:spectral_arrow" | "minecraft:tipped_arrow"
    )
}

/// `Player.getProjectile`: what `weapon` supports in the off hand, then in
/// the main hand (`getHeldProjectile`; crossbows also take firework rockets
/// there), else the first arrows in the inventory. The slot of the stack.
fn projectile_slot(
    weapon: &str,
    hands: [(usize, Option<&ItemStack>); 2],
    inventory: &[Option<ItemStack>],
) -> Option<usize> {
    let held = |s: &ItemStack| is_arrow(s) || weapon == CROSSBOW && &*s.item == FIREWORK_ROCKET;
    hands
        .into_iter()
        .find_map(|(slot, s)| s.is_some_and(held).then_some(slot))
        .or_else(|| {
            inventory
                .iter()
                .position(|s| s.as_ref().is_some_and(is_arrow))
        })
}

/// `CrossbowItem.onUseTick`'s loading sounds for a charge now at `charge`
/// (of `getChargeDuration`) that has played `played` so far: the start and
/// middle sounds each play once the charge reaches their point, and both
/// count as unheard again while the charge is under the first one. A tick
/// that jumped the charge past a point still plays that point's sound, as
/// vanilla's two flags do. Returns the flags for the next tick and the
/// sounds to play now.
fn charge_sounds(
    charge: f32,
    played: [bool; 2],
    sounds: [&'static str; 3],
) -> ([bool; 2], Option<&'static str>, Option<&'static str>) {
    let mut played = if charge < 0.2 { [false; 2] } else { played };
    let mut play = [None; 2];
    for (i, point) in [0.2, 0.5].into_iter().enumerate() {
        if charge >= point && !played[i] && !sounds[i].is_empty() {
            played[i] = true;
            play[i] = Some(sounds[i]);
        }
    }
    (played, play[0], play[1])
}

impl Game<'_> {
    pub(super) fn charge_ticks(stack: &ItemStack) -> u32 {
        // crossbow_charge_time: 1.25 s, minus 0.25 s per Quick Charge level.
        let seconds = 1.25 - 0.25 * stack.enchantment_level("minecraft:quick_charge") as f32;
        (seconds.max(0.0) * 20.0).floor() as u32
    }
    fn charging_sounds(stack: &ItemStack) -> [&'static str; 3] {
        match stack.enchantment_level("minecraft:quick_charge") {
            0 => [
                "minecraft:item.crossbow.loading_start",
                "minecraft:item.crossbow.loading_middle",
                "minecraft:item.crossbow.loading_end",
            ],
            1 => [
                "minecraft:item.crossbow.quick_charge_1",
                "",
                "minecraft:item.crossbow.loading_end",
            ],
            2 => [
                "minecraft:item.crossbow.quick_charge_2",
                "",
                "minecraft:item.crossbow.loading_end",
            ],
            _ => [
                "minecraft:item.crossbow.quick_charge_3",
                "",
                "minecraft:item.crossbow.loading_end",
            ],
        }
    }
    /// `Player.getProjectile` for `weapon` (`projectile_slot`).
    pub(super) fn projectile_slot(&self, weapon: &str) -> Option<usize> {
        let hands = [OFFHAND_SLOT, self.selected].map(|slot| (slot, self.stack_in(slot)));
        projectile_slot(weapon, hands, &self.inventory)
    }
    /// `Player.getProjectile` for `weapon`, as `LivingGetProjectileEvent` leaves
    /// it: a creative player without arrows has `hasInfiniteMaterials`' arrow.
    pub(super) fn get_projectile(&mut self, weapon: &ItemStack) -> Option<Ammo> {
        let slot = self.projectile_slot(&weapon.item);
        let vanilla = match slot {
            Some(i) => self.stack_in(i).cloned(),
            None => self.creative.then(|| ItemStack::new(ARROW, 1)),
        };
        if horizon_client::mod_api::mods().is_empty() {
            return vanilla.map(|stack| Ammo { stack, slot });
        }
        let mut projectile = vanilla.clone();
        // A client predicting its own use has the profile it logged in with.
        let player = match self
            .remote
            .as_ref()
            .filter(|_| self.lan_acting_uuid.is_none())
        {
            Some(r) => r.profile(),
            None => horizon_client::lan::playerdata::ints_uuid(self.acting_player_uuid()),
        };
        let name = self.own_profile_name();
        self.native_living_get_projectile(
            Some(player),
            &name,
            None,
            "minecraft:player",
            weapon,
            &mut projectile,
        );
        let slot = slot.filter(|_| projectile == vanilla);
        projectile.map(|stack| Ammo { stack, slot })
    }
    /// `AbstractSkeleton.performRangedAttack`'s `getProjectile`: the arrow
    /// `mob` shot becomes the replaced ammunition's (`ProjectileUtil.getMobArrow`).
    pub(super) fn mob_bow_ammo(&mut self, mob: u32, weapon: &ItemStack, arrow: &mut Projectile) {
        if horizon_client::mod_api::mods().is_empty() {
            return;
        }
        let Some(shooter) = self.mobs.iter().find(|m| m.id == mob) else {
            return;
        };
        let kind = shooter.kind.id.clone();
        let vanilla = Self::mob_vanilla_ammo(&shooter.extra, weapon);
        let mut projectile = Some(vanilla.clone());
        self.native_living_get_projectile(None, "", Some(mob), &kind, weapon, &mut projectile);
        let Some(ammo) = projectile.filter(|ammo| *ammo != vanilla && is_arrow(ammo)) else {
            return;
        };
        Self::arrow_from_ammo(&ammo, arrow);
    }
    /// `Monster.getProjectile`: the projectile `weapon` supports in the off
    /// hand, then the main hand (`getHeldProjectile`), else a new arrow.
    fn mob_vanilla_ammo(extra: &horizon_client::mobs::Extra, weapon: &ItemStack) -> ItemStack {
        let supported =
            |s: &ItemStack| is_arrow(s) || &*weapon.item == CROSSBOW && &*s.item == FIREWORK_ROCKET;
        extra
            .off_hand
            .as_deref()
            .map(|item| ItemStack::new(item, 1))
            .into_iter()
            .chain(extra.main_hand_stack().cloned())
            .find(supported)
            .unwrap_or_else(|| ItemStack::new(ARROW, 1))
    }
    /// `ProjectileUtil.getMobArrow`: `arrow` carries `ammo`'s item and effect.
    pub(super) fn arrow_from_ammo(ammo: &ItemStack, arrow: &mut Projectile) {
        if let ProjectileKind::Arrow { effect, .. } = &mut arrow.kind {
            if &*ammo.item == "minecraft:spectral_arrow" {
                *effect = Some(("minecraft:glowing", 200));
            } else if effect.is_none()
                && let Some(tipped) = super::dispenser::tipped_effect(ammo)
            {
                // Stray.getArrow and Bogged.getArrow add their effect to the tipped arrow.
                *effect = Some(tipped);
            }
        }
        if let Some(a) = arrow.arrow.as_mut() {
            a.set_item(&horizon_client::arrows::drawn_ammo(ammo, false));
        }
    }
    /// `CrossbowItem.onUseTick`'s `getProjectile` for a mob that finished
    /// charging `weapon` (pillagers and piglins: `Monster.getProjectile`). The
    /// replaced ammunition is what the crossbow holds; none leaves it uncharged
    /// and returns false (`tryLoadProjectiles`).
    pub(super) fn mob_crossbow_ammo(&mut self, mob: u32, weapon: &ItemStack) -> bool {
        let Some(shooter) = self.mobs.iter().find(|m| m.id == mob) else {
            return false;
        };
        let kind = shooter.kind.id.clone();
        let mut projectile = Some(Self::mob_vanilla_ammo(&shooter.extra, weapon));
        self.native_living_get_projectile(None, "", Some(mob), &kind, weapon, &mut projectile);
        // A crossbow takes arrows and firework rockets only.
        let projectile = projectile.filter(|ammo| is_arrow(ammo) || &*ammo.item == FIREWORK_ROCKET);
        let Some(shooter) = self.mobs.iter_mut().find(|m| m.id == mob) else {
            return false;
        };
        // `CrossbowItem.tryLoadProjectiles` stamps the loaded projectiles on
        // the crossbow stack itself, in the weapon-holding hand.
        let slot = horizon_client::mobs::illager::crossbow_slot(shooter);
        let Some(mut crossbow) = horizon_client::mobs::finalize::item_stack(shooter, slot) else {
            return false;
        };
        if &*crossbow.item != CROSSBOW {
            return false;
        }
        let loaded = projectile.is_some();
        crossbow.data_mut().charged = projectile
            .iter()
            .map(|ammo| horizon_client::arrows::drawn_ammo(ammo, false))
            .collect();
        crossbow.tidy();
        horizon_client::mobs::finalize::set_item_stack(shooter, slot, crossbow);
        loaded
    }
    /// `CrossbowItem.use`: shoot when charged, else start charging.
    pub(super) fn use_crossbow(&mut self, stack: &ItemStack) -> bool {
        if &*stack.item != CROSSBOW {
            return false;
        }
        // Use is not re-triggered while the crossbow is still held charging.
        if self.using.is_some() {
            return true;
        }
        if stack.data().is_some_and(|d| !d.charged.is_empty()) {
            self.shoot_crossbow();
        } else if self.get_projectile(stack).is_some() {
            self.start_using_item();
        }
        true
    }
    /// `CrossbowItem.onUseTick` for the charge in progress.
    pub(super) fn tick_crossbow(&mut self, slot: usize, ticks: u32, stack: &ItemStack) {
        // getUseDuration - the ticks left, as a mod's Start or Tick left them.
        let held = self.ticks_held(stack, ticks);
        self.using = Some((slot, ticks + 1));
        let charge = Self::charge_ticks(stack).max(1) as f32;
        let now = (held + 1) as f32 / charge;
        let sounds = Self::charging_sounds(stack);
        let at = self
            .player
            .as_ref()
            .map(|p| [p.position.x, p.position.y, p.position.z]);
        let (played, start, middle) = charge_sounds(now, self.crossbow_sounds, sounds);
        self.crossbow_sounds = played;
        if let Some(sound) = start {
            self.audio.play(sound, at, 0.5, 1.0);
        }
        if let Some(sound) = middle {
            self.audio.play(sound, at, 0.5, 1.0);
        }
        let charged = stack.data().is_some_and(|d| !d.charged.is_empty());
        if now >= 1.0 && !charged {
            // tryLoadProjectiles / ProjectileWeaponItem.draw.
            let shots = if stack.enchantment_level("minecraft:multishot") > 0 {
                3
            } else {
                1
            };
            let Some(ammo) = self.get_projectile(stack) else {
                return;
            };
            if !self.creative
                && let Some(i) = ammo.slot
            {
                let cell = self.stack_in_mut(i);
                if let Some(s) = cell.as_mut() {
                    s.count -= 1;
                    if s.count == 0 {
                        *cell = None;
                    }
                }
            }
            let ammo = ammo.stack;
            // useAmmo: the extra multishot arrows and creative's are intangible.
            let drawn = (0..shots)
                .map(|i| horizon_client::arrows::drawn_ammo(&ammo, self.creative || i > 0))
                .collect();
            if let Some(bow) = self.stack_in_mut(slot).as_mut() {
                bow.data_mut().charged = drawn;
            }
            let pitch = 1.0 / (self.world.random.next_float() * 0.5 + 1.0) + 0.2;
            self.audio.play(sounds[2], at, 1.0, pitch);
        }
    }
    /// `CrossbowItem.performShooting`.
    fn shoot_crossbow(&mut self) {
        let Some(eye) = self.eye_position() else {
            return;
        };
        let Some(bow) = self.held_mut().as_mut() else {
            return;
        };
        let charged = std::mem::take(&mut bow.data_mut().charged);
        bow.tidy();
        let weapon = bow.clone();
        // AbstractArrow's constructor: `getPiercingCount` of the weapon.
        let pierce = self
            .res
            .stations()
            .enchantments
            .modify_value(
                Some(&weapon),
                "minecraft:projectile_piercing",
                &EffectContext::default(),
                &mut self.world.random,
                0.0,
            )
            .clamp(0.0, 127.0) as u8;
        let count = charged.len();
        // getShootingPower: a rocket among them slows every shot.
        let power = if charged.iter().any(|s| &*s.item == FIREWORK_ROCKET) {
            1.6
        } else {
            3.15
        };
        // ProjectileWeaponItem.shoot: angles fanned 10 degrees apart.
        let spread = if count > 1 { 10.0 } else { 0.0 };
        let view = view_vector(self.yaw, self.pitch);
        let up = view_vector(self.yaw, self.pitch - 90.0);
        let angles = fan_angles(count, spread);
        for (index, ammo) in charged.iter().enumerate() {
            let dir = crossbow_direction(view, up, angles[index]);
            // createProjectile: a rocket shot at an angle from 0.15 under the
            // eyes, spread by its own random; three durability.
            let rocket = &*ammo.item == FIREWORK_ROCKET;
            if rocket {
                let at = Vec3::new(eye[0], eye[1] - f64::from(0.15f32), eye[2]);
                let mut shot = Projectile::new(ProjectileKind::Snowball, at, None);
                shot.shoot(&mut super::dispenser::entity_random(), dir, power, 1.0);
                self.launch_angled_rocket(at, shot.velocity, ammo, Some(Who::Player));
            }
            if !rocket {
                let effect = super::dispenser::tipped_effect(ammo).or_else(|| {
                    (&*ammo.item == "minecraft:spectral_arrow")
                        .then_some(("minecraft:glowing", 200))
                });
                let kind = ProjectileKind::Arrow {
                    base_damage: 2.0,
                    critical: true,
                    effect,
                };
                let mut arrow = Projectile::new(
                    kind,
                    Vec3::new(eye[0], eye[1] - 0.1, eye[2]),
                    Some(Who::Player),
                );
                if let Some(a) = arrow.arrow.as_mut() {
                    a.set_item(ammo);
                    a.set_owner(Some(Who::Player));
                    a.fired_from_weapon = Some(weapon.clone());
                    a.pierce = pierce;
                }
                arrow.shoot(&mut self.world.random, dir, power, 1.0);
                self.add_projectile(arrow);
                let (player, name, projectile) = (
                    horizon_client::lan::playerdata::ints_uuid(self.acting_player_uuid()),
                    self.acting_player_name().to_owned(),
                    self.next_entity.get(),
                );
                self.native_entity_shoot_bow(player, &name, projectile, power as f32);
            }
            self.player_projectile_shot();
            let pitch = if index == 0 {
                1.0
            } else {
                let high = index & 1 == 1;
                1.0 / (self.world.random.next_float() * 0.5 + 1.8) + if high { 0.63 } else { 0.43 }
            };
            // CrossbowItem.performShooting: at the shooter's getX/Y/Z (feet).
            let feet = self
                .player
                .as_ref()
                .map_or(eye, |pl| [pl.position.x, pl.position.y, pl.position.z]);
            self.audio
                .play("minecraft:item.crossbow.shoot", Some(feet), 1.0, pitch);
            self.damage_held(if rocket { 3 } else { 1 });
        }
        // CrossbowItem.performShooting: SHOT_CROSSBOW with the crossbow, which
        // is an empty stack (no match) when the shots broke it.
        if let Some(stack) = self.held().cloned() {
            self.trigger_item("minecraft:shot_crossbow", &stack);
        }
    }
}

/// `ProjectileWeaponItem.shoot`'s angle for each of `count` projectiles, fanned `spread` degrees,
/// all in float: `(count - 1) % 2 * f / 2.0F + h * ((i + 1) / 2) * f` with `h` flipping sign.
fn fan_angles(count: usize, spread: f32) -> Vec<f32> {
    let f = if count == 1 {
        0.0
    } else {
        2.0 * spread / (count - 1) as f32
    };
    let g = ((count - 1) % 2) as f32 * f / 2.0;
    let mut h = 1.0_f32;
    (0..count)
        .map(|i| {
            let angle = g + h * ((i + 1) / 2) as f32 * f;
            h = -h;
            angle
        })
        .collect()
}

/// `CrossbowItem.shootProjectile`'s shot direction: JOML's `Vector3f(view).rotate(Quaternionf()
/// .setAngleAxis(angle * 0.017453292F, up))` in float, widened for `Projectile.shoot`. With no
/// angle the direction is the view vector rounded to float.
fn crossbow_direction(view: [f64; 3], up: [f64; 3], degrees: f32) -> [f64; 3] {
    // `Quaternionf.setAngleAxis(double, ...)`: `Math.sin(angle / 2)`, the axis scaled by it and
    // `Math.cosFromSin`, each cast to float.
    let angle = f64::from(degrees * 0.017_453_292_f32);
    let half = angle * 0.5;
    let sin = horizon_core::jmath::sin(half);
    let (x, y, z) = (
        (up[0] * sin) as f32,
        (up[1] * sin) as f32,
        (up[2] * sin) as f32,
    );
    // `Math.cosFromSin(sin, angle)` without fast math.
    let magnitude = (1.0 - sin * sin).sqrt();
    let shifted = half + std::f64::consts::FRAC_PI_2;
    let tau = std::f64::consts::PI * 2.0;
    let mut wrapped = shifted - f64::from((shifted / tau) as i32) * tau;
    if wrapped < 0.0 {
        wrapped += tau;
    }
    let w = (if wrapped >= std::f64::consts::PI {
        -magnitude
    } else {
        magnitude
    }) as f32;
    // `Quaternionf.transform(x, y, z, dest)`; JOML's `Math.fma` is `a * b + c` here.
    let [vx, vy, vz] = view.map(|c| c as f32);
    let fma = |a: f32, b: f32, c: f32| a * b + c;
    let (x2, y2, z2, w2) = (x * x, y * y, z * z, w * w);
    let (xy, xz, yz) = (x * y, x * z, y * z);
    let (xw, zw, yw) = (x * w, z * w, y * w);
    let k = 1.0 / (x2 + y2 + z2 + w2);
    [
        fma(
            (x2 - y2 - z2 + w2) * k,
            vx,
            fma(2.0 * (xy - zw) * k, vy, 2.0 * (xz + yw) * k * vz),
        ),
        fma(
            2.0 * (xy + zw) * k,
            vx,
            fma((y2 - x2 - z2 + w2) * k, vy, 2.0 * (yz - xw) * k * vz),
        ),
        fma(
            2.0 * (xz - yw) * k,
            vx,
            fma(2.0 * (yz + xw) * k, vy, (z2 - x2 - y2 + w2) * k * vz),
        ),
    ]
    .map(f64::from)
}

#[cfg(test)]
mod tests {
    use super::{crossbow_direction, fan_angles};

    /// 1.21.5's JOML under HotSpot: the shot direction for each fan angle, from the player's view.
    #[test]
    fn the_shot_direction_is_joml_s_float_rotation() {
        let cases: [([f32; 2], [f32; 3], [[u64; 3]; 3]); 3] = [
            (
                [12.5, 33.25],
                [0.0, -10.0, 10.0],
                [
                    [0xbfe12092e0000000, 0xbfcbb296e0000000, 0x3fea208880000000],
                    [0xbfe5839420000000, 0xbfcb46e120000000, 0x3fe6af16e0000000],
                    [0xbfd870b440000000, 0xbfcb46e120000000, 0x3fecc6c220000000],
                ],
            ),
            (
                [-47.0, 170.5],
                [0.0, -10.0, 10.0],
                [
                    [0xbfbcd2a080000000, 0x3fe76733c0000000, 0xbfe585bde0000000],
                    [0x3faee9f0c0000000, 0x3fe70c2fc0000000, 0xbfe61ce220000000],
                    [0xbfd20e8100000000, 0x3fe70c2fc0000000, 0xbfe4472e60000000],
                ],
            ),
            (
                [80.0, -123.0],
                [0.0, -10.0, 10.0],
                [
                    [0x3fc2a5b3e0000000, 0xbfef837820000000, 0xbfb8378cc0000000],
                    [0x3fce780240000000, 0xbfef08e8a0000000, 0x3faadde600000000],
                    [0x3fa909b9c0000000, 0xbfef08e8a0000000, 0xbfce90e460000000],
                ],
            ),
        ];
        for ([pitch, yaw], angles, expected) in cases {
            let v = |pitch: f32| {
                let v = horizon_world::view_direction::view_vector(pitch, yaw);
                [v.x, v.y, v.z]
            };
            let (view, up) = (v(pitch), v(pitch - 90.0));
            for (angle, bits) in angles.into_iter().zip(expected) {
                let got = crossbow_direction(view, up, angle).map(f64::to_bits);
                assert_eq!(got, bits, "pitch {pitch} yaw {yaw} angle {angle}");
            }
        }
    }

    #[test]
    fn the_projectiles_fan_out_as_1_21_5_counts_them() {
        let bits = |n, spread| {
            fan_angles(n, spread)
                .iter()
                .map(|a| a.to_bits() as i32)
                .collect::<Vec<_>>()
        };
        assert_eq!(bits(1, 0.0), [0]);
        assert_eq!(bits(2, 10.0), [1092616192, -1054867456]);
        assert_eq!(bits(3, 10.0), [0, -1054867456, 1092616192]);
        assert_eq!(
            bits(5, 10.0),
            [0, -1063256064, 1084227584, -1054867456, 1092616192]
        );
    }

    use super::*;

    /// A game on the prepared resources with a creative player.
    fn game_with_player(root: &std::path::Path) -> (Game<'static>, [f64; 3]) {
        use crate::game::{Audio, Options, Progress, Settings, load_resources};
        let settings = Settings::default();
        let loaded = load_resources(
            root.to_path_buf(),
            None,
            root,
            &settings,
            std::time::Instant::now(),
            false,
            true,
            &Progress::new(),
            &mut |_, _| unreachable!(),
        )
        .unwrap();
        let mut options = Options::parse(std::iter::empty()).unwrap().unwrap();
        options.resources = root.to_path_buf();
        options.execution_role = crate::game::execution_role::ExecutionRole::IntegratedServer;
        let res: &'static _ = Box::leak(Box::new(loaded.resources));
        let mut game = Game::new(
            res,
            loaded.pack,
            loaded.gui.unwrap(),
            options,
            settings,
            Audio::silent(root),
            None,
        )
        .unwrap();
        game.creative = true;
        game.player = Some(
            horizon_client::motion::PlayerMotion::new(
                game.motion,
                horizon_core::geometry::Vec3::new(10.5, 64.0, -3.25),
            )
            .unwrap(),
        );
        let p = game.player.as_ref().expect("a player").position;
        game.audio.capture = Some(Vec::new());
        (game, [p.x, p.y, p.z])
    }

    /// `BowItem.releaseUsing` and `CrossbowItem.performShooting` play the shot
    /// with no player at the shooter's `getX/Y/Z`, the feet. At the eye, a
    /// source a few cm from the listener pans hard to one ear while strafing
    /// (#8448).
    #[test]
    #[ignore = "needs prepared resources in HORIZON_TEST_RESOURCES"]
    fn bow_and_crossbow_shots_sound_at_the_feet_not_the_eye() {
        let root = std::path::PathBuf::from(std::env::var_os("HORIZON_TEST_RESOURCES").unwrap());
        let (mut game, feet) = game_with_player(&root);
        let eye = game.eye_position().unwrap();
        assert_ne!(eye, feet);

        let bow = ItemStack::new("minecraft:bow", 1);
        game.release_bow(&bow, 20);
        let shot = game.audio.capture.take().unwrap_or_default();
        let at: Vec<_> = shot
            .iter()
            .filter(|s| s.event == "minecraft:entity.arrow.shoot")
            .map(|s| s.position)
            .collect();
        assert_eq!(at, vec![feet]);

        game.audio.capture = Some(Vec::new());
        let mut crossbow = ItemStack::new("minecraft:crossbow", 1);
        crossbow.data_mut().charged = vec![ItemStack::new(ARROW, 1)];
        *game.held_mut() = Some(crossbow);
        game.shoot_crossbow();
        let shot = game.audio.capture.take().unwrap_or_default();
        let at: Vec<_> = shot
            .iter()
            .filter(|s| s.event == "minecraft:item.crossbow.shoot")
            .map(|s| s.position)
            .collect();
        assert_eq!(at, vec![feet]);
    }

    /// A charge that crosses a point between two ticks plays that point's
    /// sound, and one a mod's tick jumps over (`native_living_entity_use_item_tick`
    /// cutting the ticks left) still plays every point it passed, as
    /// `CrossbowItem.onUseTick`'s two flags do.
    #[test]
    fn a_jumped_charge_still_plays_the_loading_sounds_it_passed() {
        let sounds = [
            "minecraft:item.crossbow.loading_start",
            "minecraft:item.crossbow.loading_middle",
            "minecraft:item.crossbow.loading_end",
        ];
        // Each step: the charge and the sounds it plays, from the flags the
        // step before left.
        let mut played = [false; 2];
        let mut step = |charge: f32| {
            let (next, start, middle) = charge_sounds(charge, played, sounds);
            played = next;
            [start, middle]
        };
        assert_eq!(step(0.1), [None, None]);
        assert_eq!(step(0.25), [Some(sounds[0]), None]);
        assert_eq!(step(0.25), [None, None]);
        assert_eq!(step(0.55), [None, Some(sounds[1])]);
        assert_eq!(step(1.0), [None, None]);
        // A charge below the first point is a new charge: both sound again.
        assert_eq!(step(0.1), [None, None]);
        assert_eq!(step(0.6), [Some(sounds[0]), Some(sounds[1])]);
        // One tick from the start past every point, as a mod's tick makes it.
        assert_eq!(step(0.1), [None, None]);
        assert_eq!(step(0.9), [Some(sounds[0]), Some(sounds[1])]);
        // Quick Charge 1 and up have no middle sound.
        let quick = [sounds[0], "", sounds[2]];
        assert_eq!(
            charge_sounds(0.9, [false; 2], quick),
            ([true, false], Some(sounds[0]), None)
        );
    }

    #[test]
    fn held_projectiles_come_before_the_inventory() {
        let stack = |item: &str| Some(ItemStack::new(item, 1));
        let (crossbow, rocket, arrow) = (
            stack(CROSSBOW),
            stack(FIREWORK_ROCKET),
            stack("minecraft:arrow"),
        );
        let mut inventory = vec![None; 36];
        inventory[5] = arrow.clone();
        // The weapon in hotbar slot 0, `off` in the off hand.
        let slot = |weapon, off: &Option<ItemStack>, inventory: &[Option<ItemStack>]| {
            let hands = [(OFFHAND_SLOT, off.as_ref()), (0, crossbow.as_ref())];
            projectile_slot(weapon, hands, inventory)
        };
        // The off hand's rocket loads a crossbow; a bow only takes arrows.
        assert_eq!(slot(CROSSBOW, &rocket, &inventory), Some(OFFHAND_SLOT));
        assert_eq!(slot("minecraft:bow", &rocket, &inventory), Some(5));
        assert_eq!(
            slot("minecraft:bow", &arrow, &inventory),
            Some(OFFHAND_SLOT)
        );
        assert_eq!(slot(CROSSBOW, &None, &inventory), Some(5));
        // A rocket in the inventory is not ammo.
        inventory[5] = rocket.clone();
        assert_eq!(slot(CROSSBOW, &None, &inventory), None);
        // The main hand's rocket, with the crossbow in the off hand.
        let hands = [(OFFHAND_SLOT, crossbow.as_ref()), (3, rocket.as_ref())];
        assert_eq!(projectile_slot(CROSSBOW, hands, &inventory), Some(3));

        // Spectral and tipped arrows in off hand or inventory are recognized.
        let spectral = stack("minecraft:spectral_arrow");
        let tipped = stack("minecraft:tipped_arrow");
        inventory[7] = spectral.clone();
        assert_eq!(slot("minecraft:bow", &None, &inventory), Some(7));
        assert_eq!(
            slot("minecraft:bow", &tipped, &inventory),
            Some(OFFHAND_SLOT)
        );
        inventory[7] = None;
        assert_eq!(slot("minecraft:bow", &None, &inventory), None);
    }

    /// `CrossbowItem.tryLoadProjectiles`, through the game's `CrossbowLoad`
    /// handling: the loaded arrow lands on the crossbow in the weapon-holding
    /// hand — the off hand here — never on the main-hand sword; and an empty
    /// main hand still loads.
    #[test]
    #[ignore = "needs prepared resources in HORIZON_TEST_RESOURCES"]
    fn a_mob_loads_its_offhand_crossbow_not_its_main_hand() {
        use crate::game::native_machines::tests::server_game;
        use horizon_client::mobs::Mob;
        use horizon_core::geometry::Vec3;
        let offhand = horizon_client::mobs::finalize::OFFHAND;
        let mut game = server_game();
        let pillager = game
            .res
            .mob_types()
            .get("minecraft:pillager")
            .unwrap()
            .clone();
        let mut mob = Mob::new(42, pillager, Vec3::ZERO, 0.0);
        mob.extra
            .set_main_hand_stack(Some(ItemStack::new("minecraft:iron_sword", 1)));
        horizon_client::mobs::finalize::set_item_stack(
            &mut mob,
            offhand,
            ItemStack::new(CROSSBOW, 1),
        );
        game.mobs.push(mob);
        let weapon = ItemStack::new(CROSSBOW, 1);
        assert!(
            game.mob_crossbow_ammo(42, &weapon),
            "off-hand crossbow loaded"
        );
        let mob = game.mobs.iter().find(|m| m.id == 42).unwrap();
        let off = horizon_client::mobs::finalize::item_stack(mob, offhand).unwrap();
        assert_eq!(off.data().unwrap().charged.len(), 1);
        assert_eq!(&*off.data().unwrap().charged[0].item, ARROW);
        assert_eq!(
            &*mob.extra.main_hand_stack().unwrap().item,
            "minecraft:iron_sword"
        );

        // Empty main hand: still loads from the off hand.
        let mob = game.mobs.iter_mut().find(|m| m.id == 42).unwrap();
        mob.extra.set_main_hand_stack(None);
        horizon_client::mobs::finalize::set_item_stack(mob, offhand, ItemStack::new(CROSSBOW, 1));
        assert!(
            game.mob_crossbow_ammo(42, &weapon),
            "an empty main hand still loads"
        );
        let mob = game.mobs.iter().find(|m| m.id == 42).unwrap();
        let off = horizon_client::mobs::finalize::item_stack(mob, offhand).unwrap();
        assert_eq!(off.data().unwrap().charged.len(), 1);
        assert!(mob.extra.main_hand_stack().is_none());
    }
}
