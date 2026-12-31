//! Vexes (`Vex`): summoned by evokers, flying through walls around their
//! bound origin, charging at their target, and wasting away after their
//! limited life.
use super::{
    Damage, DamageKind, Mob, MobEvent, Species, Who,
    anim::{Poses, State},
    control::Operation,
    goals::{
        Cx, Float, Goal, HurtByTarget, LookAtPlayer, MOVE, NearestTarget, goal_clone, reduced,
    },
};
use horizon_core::geometry::trig::{self, Mth};
use horizon_core::{geometry::Vec3, random::RandomSource};
use horizon_world::nbt::Tag;
use std::f32::consts::PI;

// Vex state: `flag` charging, `counter2` the owner's mob id (0 none),
// `home` the bound origin, `egg_time` the life left (-1 unlimited).
/// The transient tag key carrying `Vex.owner` through `restoreFrom`: the
/// owner is not saved to disk, only copied when a vex crosses dimensions.
const RESTORE_OWNER: &str = "horizon:vex_owner";

/// `Vex.restoreFrom`: puts back the old vex's owner, which `Vex` does not save
/// to NBT. `add_restore_owner` writes this transient key into a moving tag and
/// `restore_from` consumes it after loading the new entity.
pub fn restore_from(m: &mut Mob, tag: &mut Tag) {
    if m.species() != Species::Vex {
        return;
    }
    if let Tag::Compound(c) = tag
        && let Some(Tag::Int(owner)) = c.remove(&RESTORE_OWNER.into())
    {
        m.extra.counter2 = owner;
    }
}
/// The old side of `Vex.restoreFrom`: write the vex's owner id into the tag
/// carried across the dimension by `Entity.teleportCrossDimension`.
pub fn add_restore_owner(m: &Mob, tag: &mut Tag) {
    if m.species() == Species::Vex
        && m.extra.counter2 != 0
        && let Tag::Compound(c) = tag
    {
        c.insert(RESTORE_OWNER.into(), Tag::Int(m.extra.counter2));
    }
}

pub fn register(m: &mut Mob) {
    m.no_gravity = true;
    m.ai.mov.kind = super::control::MoveKind::Custom;
    m.extra.set_main_hand(Some("minecraft:iron_sword".into()));
    if m.extra.egg_time == 0 {
        m.extra.egg_time = -1;
    }
    let g = &mut m.ai.goals;
    g.add(0, Float);
    g.add(4, Charge);
    g.add(8, RandomMove);
    g.add(9, LookAtPlayer::new(3.0).probability(1.0));
    g.add(10, LookAtPlayer::mobs(8.0));
    // `HurtByTargetGoal(this, Raider.class)`: raiders are ignored, vexes are not.
    let mut hurt = HurtByTarget::new().alert();
    hurt.ignore = vec![
        Species::Pillager,
        Species::Vindicator,
        Species::Evoker,
        Species::Illusioner,
        Species::Witch,
        Species::Ravager,
    ];
    m.ai.targets.add(1, hurt);
    m.ai.targets.add(2, CopyOwnerTarget);
    m.ai.targets.add(3, NearestTarget::player(true));
}
fn has_wanted(m: &Mob) -> bool {
    m.ai.mov.operation == Operation::MoveTo
}
fn set_wanted(m: &mut Mob, at: [f64; 3], speed: f64) {
    m.ai.mov.wanted = at;
    m.ai.mov.speed_modifier = speed;
    m.ai.mov.operation = Operation::MoveTo;
}
/// `VexChargeAttackGoal`.
#[derive(Clone, Debug)]
struct Charge;
impl Goal for Charge {
    goal_clone!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some(t) = m.target_info(cx.w).filter(|t| t.alive) else {
            return false;
        };
        !has_wanted(m)
            && m.random.next_int_bound(reduced(7)).unwrap_or(1) == 0
            && m.distance_sqr(t.position) > 4.0
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        has_wanted(m) && m.extra.flag && m.target_info(cx.w).is_some_and(|t| t.alive)
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(t) = m.target_info(cx.w) {
            set_wanted(m, [t.position.x, t.eye_y, t.position.z], 1.0);
        }
        m.extra.flag = true;
        cx.events.push(MobEvent::Sound(
            "entity.vex.charge",
            [m.position.x, m.position.y, m.position.z],
            1.0,
            1.0,
        ));
    }
    fn stop(&mut self, m: &mut Mob, _cx: &mut Cx) {
        m.extra.flag = false;
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let (Some(who), Some(t)) = (m.ai.target, m.target_info(cx.w)) else {
            return;
        };
        if m.bounds().intersects(t.bounds) {
            super::ai::do_hurt_target(m, who, cx);
            m.extra.flag = false;
        } else if m.distance_sqr(t.position) < 9.0 {
            set_wanted(m, [t.position.x, t.eye_y, t.position.z], 1.0);
        }
    }
}
/// `VexRandomMoveGoal`: drift to an empty block near the bound origin.
#[derive(Clone, Debug)]
struct RandomMove;
impl Goal for RandomMove {
    goal_clone!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, _cx: &mut Cx) -> bool {
        !has_wanted(m) && m.random.next_int_bound(reduced(7)).unwrap_or(1) == 0
    }
    fn can_continue(&mut self, _m: &mut Mob, _cx: &mut Cx) -> bool {
        false
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        // Ticked once: the goal never continues.
        let origin = m.extra.home.unwrap_or([
            m.position.x.floor() as i32,
            m.position.y.floor() as i32,
            m.position.z.floor() as i32,
        ]);
        for _ in 0..3 {
            let r = &mut m.random;
            let p = [
                origin[0] + r.next_int_bound(15).unwrap_or(7) - 7,
                origin[1] + r.next_int_bound(11).unwrap_or(5) - 5,
                origin[2] + r.next_int_bound(15).unwrap_or(7) - 7,
            ];
            if cx.w.facts.is_air(cx.w.world.block(p[0], p[1], p[2])) {
                let at = [
                    f64::from(p[0]) + 0.5,
                    f64::from(p[1]) + 0.5,
                    f64::from(p[2]) + 0.5,
                ];
                set_wanted(m, at, 0.25);
                if m.ai.target.is_none() {
                    m.look_at_speed(at, 180.0, 20.0);
                }
                break;
            }
        }
    }
}
/// `VexCopyOwnerTargetGoal`: the evoker's target.
#[derive(Clone, Debug)]
struct CopyOwnerTarget;
impl Goal for CopyOwnerTarget {
    goal_clone!();
    fn flags(&self) -> u8 {
        super::goals::TARGET
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let owner = m.extra.counter2 as u32;
        owner != 0
            && cx
                .w
                .others
                .iter()
                .find(|s| s.id == owner)
                .and_then(|s| s.target)
                .is_some_and(|t| t != Who::Mob(m.id))
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.target_info(cx.w).is_some_and(|t| t.alive)
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let owner = m.extra.counter2 as u32;
        m.ai.target =
            cx.w.others
                .iter()
                .find(|s| s.id == owner)
                .and_then(|s| s.target);
    }
}
/// `VexMoveControl`: accelerate straight at the wanted point.
pub fn move_control(m: &mut Mob) {
    if m.ai.mov.operation != Operation::MoveTo {
        return;
    }
    let [wx, wy, wz] = m.ai.mov.wanted;
    let d = Vec3::new(wx - m.position.x, wy - m.position.y, wz - m.position.z);
    let len = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
    let b = m.bounds();
    let (lo, hi) = (b.min_position(), b.max_position());
    let size = ((hi.x - lo.x) + (hi.y - lo.y) + (hi.z - lo.z)) / 3.0;
    if len < size {
        m.ai.mov.operation = Operation::Wait;
        m.velocity = m.velocity.scale(0.5);
        return;
    }
    m.velocity = m
        .velocity
        .add_vector(d.scale(m.ai.mov.speed_modifier * 0.05 / len));
    let yaw = match m.extra.point.filter(|_| m.ai.target.is_some()) {
        Some(t) => facing_yaw(t[0] - m.position.x, t[2] - m.position.z),
        None => facing_yaw(m.velocity.x, m.velocity.z),
    };
    m.yaw = yaw;
    m.body_yaw = yaw;
}
/// `VexMoveControl`'s yaw: `-(float) Mth.atan2(x, z) * 57.295776F`, in float.
fn facing_yaw(x: f64, z: f64) -> f32 {
    -(trig::atan2(x, z) as f32) * trig::RAD_TO_DEG
}
/// `Vex` travel with `noPhysics`: straight through blocks, air friction.
pub fn travel(m: &mut Mob) -> bool {
    m.position = m.position.add_vector(m.velocity);
    m.velocity = Vec3::new(
        m.velocity.x * 0.91,
        m.velocity.y * 0.98,
        m.velocity.z * 0.91,
    );
    m.on_ground = false;
    true
}
/// `Vex.tick`: the limited life costs a heart a second once spent.
pub fn ai_step(m: &mut Mob, w: &super::MobWorld) {
    m.extra.point = m
        .target_info(w)
        .map(|t| [t.position.x, t.position.y, t.position.z]);
    if m.extra.egg_time > 0 {
        m.extra.egg_time -= 1;
        if m.extra.egg_time == 0 {
            m.extra.egg_time = 20;
            m.damage(1.0, Damage::of(DamageKind::Generic));
        }
    }
}
/// `VexModel.setupAnim`.
pub fn anim(m: &Mob, s: &State, p: &mut Poses) {
    p.yrot("head", s.y_rot.to_radians());
    p.xrot("head", s.x_rot.to_radians());
    let bob = (s.age * 5.5 * horizon_core::geometry::trig::DEG_TO_RAD).mcos() * 0.1;
    p.zrot("right_arm", PI / 5.0 + bob);
    p.zrot("left_arm", -(PI / 5.0 + bob));
    if m.extra.flag {
        p.xrot("body", 0.0);
        // setArmsCharging
        let (right, left) = (m.extra.main_hand.is_some(), m.extra.off_hand.is_some());
        if !right && !left {
            p.xrot("right_arm", -1.221_730_5);
            p.yrot("right_arm", PI / 12.0);
            p.zrot("right_arm", -0.471_238_88 - bob);
            p.xrot("left_arm", -1.221_730_5);
            p.yrot("left_arm", -PI / 12.0);
            p.zrot("left_arm", 0.471_238_88 + bob);
        } else {
            let sword = (std::f64::consts::PI * 7.0 / 6.0) as f32;
            if right {
                p.xrot("right_arm", sword);
                p.yrot("right_arm", PI / 12.0);
                p.zrot("right_arm", -0.471_238_88 - bob);
            }
            if left {
                p.xrot("left_arm", sword);
                p.yrot("left_arm", -PI / 12.0);
                p.zrot("left_arm", 0.471_238_88 + bob);
            }
        }
    } else {
        p.xrot("body", PI / 20.0);
    }
    let deg = horizon_core::geometry::trig::DEG_TO_RAD;
    let wing = 1.099_557_4 + (s.age * 45.836_624 * deg).mcos() * deg * 16.2;
    p.yrot("left_wing", wing);
    p.yrot("right_wing", -wing);
    p.xrot("left_wing", 0.471_238_88);
    p.zrot("left_wing", -0.471_238_88);
    p.xrot("right_wing", 0.471_238_88);
    p.zrot("right_wing", 0.471_238_88);
}
/// The vex's texture: brighter while charging.
pub fn texture(m: &Mob) -> &'static str {
    if m.extra.flag {
        "entity/illager/vex_charging"
    } else {
        "entity/illager/vex"
    }
}

#[cfg(test)]
mod angle_tests {
    use super::facing_yaw;

    /// `VexMoveControl.tick`'s `-(float) Mth.atan2(x, z) * 57.295776F` under HotSpot.
    #[test]
    fn the_yaw_is_the_float_product_of_mths_arctangent() {
        assert_eq!(facing_yaw(0.31, -0.77).to_bits(), 0xc31e1215);
        assert_eq!(facing_yaw(-1.4, 0.2).to_bits(), 0x42a3bd65);
    }
}

#[cfg(test)]
mod restore_tests {
    use super::*;
    use crate::mobs::sensor_scan_tests::kind;
    use std::sync::Arc;

    fn mob(species: Species, owner: i32) -> Mob {
        let mut kind = kind();
        let k = Arc::make_mut(&mut kind);
        k.species = species;
        k.id = match species {
            Species::Vex => "minecraft:vex".into(),
            _ => "minecraft:cow".into(),
        };
        let mut m = Mob::new(1, kind, Vec3::ZERO, 0.0);
        m.extra.counter2 = owner;
        m
    }

    #[test]
    fn a_vex_keeps_its_owner_across_a_dimension_move() {
        let old = mob(Species::Vex, 42);
        let mut tag = Tag::Compound(Default::default());
        add_restore_owner(&old, &mut tag);
        assert_eq!(tag.get(RESTORE_OWNER), Some(&Tag::Int(42)));

        let mut new = mob(Species::Vex, 0);
        restore_from(&mut new, &mut tag);
        assert_eq!(new.extra.counter2, 42, "`Vex.restoreFrom` copies the owner");
        assert!(
            tag.get(RESTORE_OWNER).is_none(),
            "the transient key is consumed"
        );

        // No owner writes nothing; a plain load keeps its own default.
        let fresh = mob(Species::Vex, 0);
        let mut plain = Tag::Compound(Default::default());
        add_restore_owner(&fresh, &mut plain);
        assert!(plain.get(RESTORE_OWNER).is_none());
        let mut keep = mob(Species::Vex, 7);
        restore_from(&mut keep, &mut plain);
        assert_eq!(keep.extra.counter2, 7);

        // A non-vex neither writes nor consumes the key.
        let mut cow = mob(Species::Cow, 0);
        let mut cow_tag = Tag::Compound(Default::default());
        add_restore_owner(&old, &mut cow_tag);
        restore_from(&mut cow, &mut cow_tag);
        assert_eq!(cow.extra.counter2, 0);
        assert!(cow_tag.get(RESTORE_OWNER).is_some());
    }
}
