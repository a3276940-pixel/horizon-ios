//! Native post-collision restitution, including lazy bounce queries and effects.
use crate::registry::BlockStateId;
use horizon_core::{geometry::Vec3, position::BlockPos};

pub struct RestitutionInput {
    pub block: BlockStateId,
    pub collided_x: bool,
    pub collided_z: bool,
    /// The move hit something vertically: its y isn't the resolved one.
    pub vertical_collision: bool,
    pub collision_below: bool,
    pub living: bool,
    pub resolved_movement: Vec3,
    pub fall_distance: f64,
}
pub trait RestitutionWorld {
    type Error;
    fn suppressing_bounce(&mut self) -> Result<bool, Self::Error>;
    fn entity_bounciness(&mut self) -> Result<f64, Self::Error>;
    fn velocity(&mut self) -> Result<Vec3, Self::Error>;
    fn effective_gravity(&mut self) -> Result<f64, Self::Error>;
    fn block_suppresses_bounce(&mut self, block: BlockStateId) -> Result<bool, Self::Error>;
    fn block_bounce_restitution(&mut self, block: BlockStateId) -> Result<f32, Self::Error>;
    fn air_drag(&mut self) -> Result<f32, Self::Error>;
    fn movement_support_position(&mut self) -> Result<BlockPos, Self::Error>;
    fn bounce_on(
        &mut self,
        block: BlockStateId,
        position: BlockPos,
        fall_distance: f64,
    ) -> Result<(), Self::Error>;
    fn bounce_event(&mut self) -> Result<(), Self::Error>;
    /// Native field write after bounce callbacks and before setting velocity.
    fn mark_position_for_sync(&mut self);
    fn set_velocity(&mut self, velocity: Vec3) -> Result<(), Self::Error>;
}
/// 1.21.5's `Entity.move` after the collision: a horizontal collision stops the entity on
/// that axis, then, when it can simulate its movement and hit something vertically, the
/// block under its feet acts (`Block.updateEntityMovementAfterFallOn`). Slime and beds
/// (`block_bounce_restitution` 1 and 0.66F) throw a falling entity back up, by 0.8 of that
/// for one not living, unless it is suppressing the bounce (sneaking); every other block
/// stops its vertical movement. 26.x's bounciness, bounce events and drag don't exist.
pub fn restitute_movement<W: RestitutionWorld>(
    world: &mut W,
    input: RestitutionInput,
    can_simulate: bool,
) -> Result<(), W::Error> {
    let mut velocity = world.velocity()?;
    if input.collided_x || input.collided_z {
        if input.collided_x {
            velocity.x = 0.0;
        }
        if input.collided_z {
            velocity.z = 0.0;
        }
        world.set_velocity(velocity)?;
    }
    if !can_simulate || !input.vertical_collision {
        return Ok(());
    }
    let restitution = world.block_bounce_restitution(input.block)?;
    if restitution > 0.0 && !world.suppressing_bounce()? {
        // SlimeBlock and BedBlock.bounceUp.
        if velocity.y < 0.0 {
            let living = if input.living { 1.0 } else { 0.8 };
            velocity.y = -velocity.y * f64::from(restitution) * living;
        }
    } else {
        // Block.updateEntityMovementAfterFallOn: multiply(1, 0, 1).
        velocity.y *= 0.0;
    }
    world.set_velocity(velocity)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world with one entity: its velocity, whether it sneaks, and the restitution of
    /// block 1 (slime 1, bed 0.66F; any other block 0).
    struct One {
        velocity: Vec3,
        sneaking: bool,
        restitution: f32,
    }
    impl RestitutionWorld for One {
        type Error = ();
        fn suppressing_bounce(&mut self) -> Result<bool, ()> {
            Ok(self.sneaking)
        }
        fn entity_bounciness(&mut self) -> Result<f64, ()> {
            Ok(0.0)
        }
        fn velocity(&mut self) -> Result<Vec3, ()> {
            Ok(self.velocity)
        }
        fn effective_gravity(&mut self) -> Result<f64, ()> {
            Ok(0.08)
        }
        fn block_suppresses_bounce(&mut self, _: BlockStateId) -> Result<bool, ()> {
            Ok(false)
        }
        fn block_bounce_restitution(&mut self, b: BlockStateId) -> Result<f32, ()> {
            Ok(if b == BlockStateId(1) {
                self.restitution
            } else {
                0.0
            })
        }
        fn air_drag(&mut self) -> Result<f32, ()> {
            Ok(1.0)
        }
        fn movement_support_position(&mut self) -> Result<BlockPos, ()> {
            Ok(BlockPos::new(0, 0, 0))
        }
        fn bounce_on(&mut self, _: BlockStateId, _: BlockPos, _: f64) -> Result<(), ()> {
            Ok(())
        }
        fn bounce_event(&mut self) -> Result<(), ()> {
            Ok(())
        }
        fn mark_position_for_sync(&mut self) {}
        fn set_velocity(&mut self, v: Vec3) -> Result<(), ()> {
            self.velocity = v;
            Ok(())
        }
    }

    fn after(
        v: Vec3,
        restitution: f32,
        sneaking: bool,
        living: bool,
        x: bool,
        vertical: bool,
    ) -> Vec3 {
        let mut w = One {
            velocity: v,
            sneaking,
            restitution,
        };
        let input = RestitutionInput {
            block: BlockStateId(1),
            collided_x: x,
            collided_z: false,
            vertical_collision: vertical,
            collision_below: vertical && v.y < 0.0,
            living,
            resolved_movement: Vec3::new(0.0, 0.0, 0.0),
            fall_distance: 0.0,
        };
        restitute_movement(&mut w, input, true).unwrap();
        w.velocity
    }

    /// SlimeBlock, BedBlock and Block.updateEntityMovementAfterFallOn of 1.21.5.
    #[test]
    fn blocks_act_after_a_fall_as_1_21_5() {
        let falling = Vec3::new(0.2, -0.5, 0.1);
        // Slime: the speed back up, 0.8 of it for an item or arrow.
        assert_eq!(after(falling, 1.0, false, true, false, true).y, 0.5);
        assert_eq!(after(falling, 1.0, false, false, false, true).y, 0.5 * 0.8);
        // Bed: times 0.66F, a float widened.
        assert_eq!(
            after(falling, 0.66, false, true, false, true).y,
            0.5 * f64::from(0.66f32)
        );
        // Sneaking on slime, or any other block: stopped (y * 0.0 keeps the sign).
        assert_eq!(
            after(falling, 1.0, true, true, false, true).y.to_bits(),
            (-0.0f64).to_bits()
        );
        assert_eq!(
            after(falling, 0.0, false, true, false, true).y.to_bits(),
            (-0.0f64).to_bits()
        );
        // Going up into a ceiling over slime: unchanged; over stone: stopped.
        let rising = Vec3::new(0.0, 0.3, 0.0);
        assert_eq!(after(rising, 1.0, false, true, false, true).y, 0.3);
        assert_eq!(after(rising, 0.0, false, true, false, true).y, 0.0);
        // A horizontal collision stops that axis, with no bounce, and the rest keeps going.
        let v = after(falling, 1.0, false, true, true, false);
        assert_eq!((v.x, v.y, v.z), (0.0, -0.5, 0.1));
    }
}
