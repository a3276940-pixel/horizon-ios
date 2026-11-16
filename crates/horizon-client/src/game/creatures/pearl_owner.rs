//! `ThrownEnderpearl.onHit` for a pearl whose owner is in another level than
//! the pearl: `ServerPlayer.teleport` of 1.21.5 takes a `TeleportTransition`
//! built on the pearl's level (`new TeleportTransition(level, oldPosition, ..)`),
//! so the owner goes to the pearl's level, to the pearl's coordinates, not to
//! those coordinates in their own level. A pearl that went through a portal,
//! or that waits in a stasis chamber of another level, takes its owner there.

use std::cell::Cell;

use super::super::{Dim, Game, server_travel::LevelTeleport};
use horizon_core::geometry::Vec3;

thread_local! {
    /// The level of the guest whose pearl is landing now (the hub, which holds
    /// it, is out of reach during the guest's turn).
    static OWNER_LEVEL: Cell<Option<Dim>> = const { Cell::new(None) };
}

/// Runs `f`, a guest's pearl landing, with the guest's own level `level`
/// known to the pearl's hit.
pub(in super::super) fn with_owner_level<R>(level: Option<Dim>, f: impl FnOnce() -> R) -> R {
    let outer = OWNER_LEVEL.with(|c| c.replace(level));
    let result = f();
    OWNER_LEVEL.with(|c| c.set(outer));
    result
}

/// The level of the owner whose pearl is landing, when it is not the level in
/// place.
pub(super) fn owner_elsewhere(here: Dim) -> Option<Dim> {
    OWNER_LEVEL.with(Cell::get).filter(|level| *level != here)
}

impl Game<'_> {
    /// `ThrownEnderpearl.onHit` once the owner (the guest in place) is
    /// allowed to teleport and lives in another level: they go to `to` in the
    /// level in place, a new body there with no motion or fall distance
    /// (`run_level_teleports`), keeping their look (`Relative.ROTATION`) and
    /// leaving their vehicle; then `hurtServer(enderPearl, 5)` (`damage`, as
    /// the mods left it) and the teleport sound at `to`.
    pub(super) fn pearl_takes_owner_across(&mut self, to: Vec3, damage: f32) {
        if let Some(conn) = self.lan_acting {
            self.level_teleports.push(LevelTeleport {
                conn,
                dim: self.dim,
                at: [to.x, to.y, to.z],
                rotation: None,
                vehicle: None,
            });
        }
        if damage > 0.0 {
            self.hurt_player_by("minecraft:ender_pearl", damage);
        }
        self.audio.play(
            "minecraft:entity.player.teleport",
            Some([to.x, to.y, to.z]),
            1.0,
            1.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The owner's level is known during the hit and forgotten after it, and
    /// only a level other than the one in place counts.
    #[test]
    fn the_owners_level_is_known_only_during_the_hit() {
        assert_eq!(owner_elsewhere(Dim::Overworld), None);
        let seen = with_owner_level(Some(Dim::Nether), || {
            (
                owner_elsewhere(Dim::Overworld),
                owner_elsewhere(Dim::Nether),
            )
        });
        assert_eq!(seen, (Some(Dim::Nether), None));
        assert_eq!(owner_elsewhere(Dim::Overworld), None);
    }

    /// A hit nested in another keeps the outer one's level afterwards.
    #[test]
    fn nested_hits_restore_the_outer_level() {
        with_owner_level(Some(Dim::End), || {
            with_owner_level(None, || assert_eq!(owner_elsewhere(Dim::Overworld), None));
            assert_eq!(owner_elsewhere(Dim::Overworld), Some(Dim::End));
        });
    }
}
