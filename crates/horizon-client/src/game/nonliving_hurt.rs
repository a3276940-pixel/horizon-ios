//! What a cactus does to the entities that are not living: `CactusBlock.entityInside`
//! hurts every entity inside it, so a boat (`AbstractBoat.tick`'s two
//! `applyEffectsFromBlocks`), a minecart (its behaviour's) and an experience
//! orb (`ExperienceOrb.tick`'s) wear down in one, as an item already does.
use super::*;

/// The cactus blocks a box less 1e-5 is in: what `Entity.checkInsideBlocks`
/// visits, each block once.
pub(super) fn cactus_cells(game: &Game, bounds: Aabb) -> Vec<[i32; 3]> {
    let e = f64::from(1.0e-5_f32);
    let b = bounds.deflate(Vec3::new(e, e, e));
    let (lo, hi) = (b.min_position(), b.max_position());
    let facts = game.res.facts();
    let mut cells = Vec::new();
    for x in lo.x.floor() as i32..=hi.x.floor() as i32 {
        for y in lo.y.floor() as i32..=hi.y.floor() as i32 {
            for z in lo.z.floor() as i32..=hi.z.floor() as i32 {
                if &*facts.get(game.world.block(x, y, z)).name == "minecraft:cactus" {
                    cells.push([x, y, z]);
                }
            }
        }
    }
    cells
}

impl Game<'_> {
    /// Whether the vehicle `id` is `Invulnerable` (`isInvulnerableToBase`: a
    /// cactus is no bypass source).
    fn vehicle_invulnerable(&self, id: u32) -> bool {
        self.persist
            .raw
            .get(&id)
            .is_some_and(|tag| horizon_client::entity_nbt::flag(tag, "Invulnerable"))
    }
    /// The cactus hits of `AbstractBoat.tick`'s two `applyEffectsFromBlocks`:
    /// `CactusBlock.entityInside` hurts the boat for 1 in every cactus its box
    /// meets on its move (where it started, then where it got to), each once
    /// per call. True when a hit broke it.
    pub(super) fn boat_cactus_tick(&mut self, i: usize) -> bool {
        let b = &self.boats[i];
        let (id, steps) = (
            b.id,
            [super::boats::Boat::bounds_at(b.previous), b.bounds()],
        );
        if self.vehicle_invulnerable(id) {
            return false;
        }
        for _ in 0..2 {
            let mut seen: Vec<[i32; 3]> = Vec::new();
            for bounds in steps {
                for cell in cactus_cells(self, bounds) {
                    if seen.contains(&cell) {
                        continue;
                    }
                    seen.push(cell);
                    if self.hurt_boat(i, 1.0, false) {
                        return true;
                    }
                }
            }
        }
        false
    }
    /// The cactus hits cart `id` met in this tick's `applyEffectsFromBlocks`:
    /// `VehicleEntity.hurtServer` for 1 each, which an `Invulnerable` cart
    /// ignores. A hit that breaks it ends them.
    pub(super) fn cart_cactus_tick(&mut self, id: u32) {
        let Some(i) = self.carts.iter().position(|c| c.id == id) else {
            return;
        };
        let hits = std::mem::take(&mut self.carts[i].cactus_hits);
        for _ in 0..if self.vehicle_invulnerable(id) {
            0
        } else {
            hits
        } {
            let Some(i) = self.carts.iter().position(|c| c.id == id) else {
                return;
            };
            self.hurt_cart(i, 1.0, false, false);
        }
    }
    /// `ExperienceOrb.tick`'s `applyEffectsFromBlocks` after its move: each
    /// cactus its box is in takes a point off its 5 health
    /// (`ExperienceOrb.hurtServer`). True when that destroyed it.
    pub(super) fn orb_cactus_hits(&mut self, i: usize) -> bool {
        if self.remote.is_some() {
            return false;
        }
        let bounds = self.orbs[i].bounds();
        let hits = cactus_cells(self, bounds).len();
        (0..hits).any(|_| self.orbs[i].hurt(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::super::native_machines::tests::server_game;
    use super::*;

    /// `CactusBlock.entityInside` hurts a boat for 1 (10 damage) in each of
    /// `AbstractBoat.tick`'s two `applyEffectsFromBlocks`, breaking it past
    /// 40, and an orb for a point of its 5 health a tick.
    #[test]
    fn a_cactus_wears_down_a_boat_and_an_orb() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut game = server_game();
        let cactus = game
            .pack
            .assets
            .registry
            .default_state("minecraft:cactus")
            .unwrap();
        game.world.set(10, 70, 8, cactus).unwrap();
        game.boats.push(super::super::boats::Boat::new(
            1,
            "oak".into(),
            Vec3::new(10.5, 70.0, 8.5),
            0.0,
        ));
        assert!(!game.boat_cactus_tick(0));
        assert_eq!(game.boats[0].damage, 20.0);
        assert!(!game.boat_cactus_tick(0));
        assert_eq!(game.boats[0].damage, 40.0);
        assert!(game.boat_cactus_tick(0), "past 40 it breaks");
        assert!(game.boats.is_empty());

        game.orbs.push(horizon_client::entities::ExperienceOrb {
            rotation: [0.0, 0.0],
            join: Default::default(),
            no_gravity: false,
            id: 2,
            position: Vec3::new(10.5, 70.0, 8.5),
            previous: Vec3::new(10.5, 70.0, 8.5),
            velocity: Vec3::new(0.0, 0.0, 0.0),
            value: 1,
            age: 0,
            on_ground: false,
            count: 1,
            ticks: 0,
            health: 5,
        });
        for left in [4, 3, 2, 1] {
            assert!(!game.orb_cactus_hits(0));
            assert_eq!(game.orbs[0].health, left);
        }
        assert!(game.orb_cactus_hits(0), "the fifth point destroys it");
    }
}
