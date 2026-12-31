//! PURPOSE: ticks experience orbs, primed TNT and falling blocks in the order
//! they joined the level, between the other kinds' batches.
//! WHY: `ServerLevel.tick` ticks every entity in join order, one kind among
//! the rest; these three used to tick as three fixed batches (orbs after the
//! mobs, falling blocks and TNT after the gateways), so a TNT that joined
//! before a boat blew up after the boat moved (#6509, tick order slice 2).
//! REFS: vanilla `ServerLevel.tick` (`entityTickList.forEach`),
//! `EntityTickList`; `join_seq.rs`; `tools/test_tick_order_parity.py`.
//! LOGS: none. READS-BY: `Game::tick_world`, `tick_mobs`.
//! ENDS-WHEN: every kind ticks from the join-order walk.

use super::{Game, Result};
use horizon_client::join_seq::{JoinSeq, Joined};
use horizon_client::projectiles::{Projectile, ProjectileKind};
use horizon_core::geometry::{Aabb, Vec3};
use horizon_core::random::RandomSource as _;

/// What this tick has ticked of the three kinds.
#[derive(Default, Clone)]
pub(super) struct OrderedTicks {
    /// Joins at or above this started after the tick began; they tick next tick.
    born: JoinSeq,
    /// The last join number ticked, if any: later ones are still to come.
    pub(super) done: Option<JoinSeq>,
    /// Joins below this have had their spawn packet; the ones above joined
    /// since (a summoned falling block, a lit TNT) and tick after it goes out.
    pub(super) announced: JoinSeq,
    /// For each batch of another kind, in tick order (see [`Batch`]): the
    /// lowest join number among it and every batch after it.
    suffix_min: [JoinSeq; Batch::COUNT],
    /// The orbs' lava random, made on first use.
    lava_random: Option<horizon_core::random::LegacyRandom>,
    /// The level random's draw that turns the projectiles a breeze deflects
    /// this tick, drawn at the first projectile (`tick_one_projectile`).
    pub(super) breeze_jitter: Option<f32>,
    /// Projectiles that joined after this tick began tick now too, in the one
    /// run that ticks them (`run_ordered_projectiles`).
    born_projectiles: bool,
    /// Carts (`tick_carts`) waiting for an arrow that joined before them and
    /// can hit them this tick, ticked after the level's projectiles.
    pub(super) deferred_carts: Vec<u32>,
    /// Boats (`tick_boats`) waiting for a projectile or trident that joined
    /// before them and can reach them this tick.
    pub(super) deferred_boats: Vec<u32>,
    /// Tridents (`tick_tridents`) waiting for an earlier mob or exploding
    /// TNT, or a mob's trident waiting for a later tick slot.
    pub(super) deferred_tridents: Vec<JoinSeq>,
    /// Firework rockets (`tick_rockets`) waiting for an earlier primed TNT
    /// that explodes this tick.
    pub(super) deferred_rockets: Vec<JoinSeq>,
    /// Projectiles ticked before the mobs (`pre_tick_projectiles_for_mobs`)
    /// so `run_ordered_projectiles` does not tick them a second time.
    pub(super) pre_ticked_projectiles: horizon_client::fast_hash::FxHashSet<JoinSeq>,
    /// The level's entities out of the tick order or back in it at its end:
    /// each level keeps its own (`levels.rs` swaps it in with the lists).
    pub(super) restarts: TickRestarts,
}

/// `EntityTickList` beyond the join order, for one level's orbs, primed TNT
/// and falling blocks.
#[derive(Default, Clone)]
pub(super) struct TickRestarts {
    /// The entities (by join number) in chunks that do not tick entities,
    /// with when they were first found there: they are out of the tick list
    /// until their chunk ticks (`onTickingEnd`).
    idle: horizon_client::fast_hash::FxHashMap<JoinSeq, u64>,
    /// Counts the entities found idle, in the order they were.
    idle_clock: u64,
    /// The entities that started ticking again since they joined, by join
    /// number: `EntityTickList.add` put them at the end of the tick order,
    /// at this number.
    restarted: horizon_client::fast_hash::FxHashMap<JoinSeq, JoinSeq>,
}

impl OrderedTicks {
    /// Where the entity that joined as `join` is in the tick order: where it
    /// joined, or where it last started ticking again.
    pub(super) fn tick_key(&self, join: JoinSeq) -> JoinSeq {
        self.restarts.restarted.get(&join).copied().unwrap_or(join)
    }
    /// Whether the entity that joined as `earlier` is still to tick this
    /// tick, before the one that joined as `later`.
    pub(super) fn pending_before(&self, earlier: JoinSeq, later: JoinSeq) -> bool {
        earlier < later
            && earlier < self.born
            && earlier < self.announced
            && self.done.is_none_or(|done| earlier > done)
    }
}

/// The batches of the other kinds, in the order they tick.
#[derive(Clone, Copy)]
pub(super) enum Batch {
    ArmorStands,
    Boats,
    Carts,
    Tridents,
    Rockets,
    Items,
    Mobs,
}

impl Batch {
    const COUNT: usize = 7;
}

#[derive(Clone, Copy)]
enum Pending {
    Orb,
    Tnt,
    Falling,
    Projectile,
}

/// The lowest join number in a batch, or none when it is empty.
pub(super) fn first_join<T: Joined>(list: &[T]) -> Option<JoinSeq> {
    list.iter().map(Joined::join_seq).min()
}

/// Where the entity that joined as `join` is in `list`, if still there. A list
/// is usually in join order (spawns append), so a binary search finds it; a
/// list put back out of order falls back to the walk.
pub(super) fn find_join<T: Joined>(list: &[T], join: JoinSeq) -> Option<usize> {
    match list.binary_search_by_key(&join, Joined::join_seq) {
        // Join numbers are unique, so a hit is the entity even in a list out of order.
        Ok(i) => Some(i),
        Err(_) => list.iter().position(|e| e.join_seq() == join),
    }
}

impl Game<'_> {
    /// `PersistentEntitySectionManager.startTicking`: an idle orb, primed TNT
    /// or falling block whose chunk now ticks entities (a piston pushed it into
    /// one, or the chunk's tickets changed) goes to the end of the tick order
    /// (`EntityTickList.add`, a linked map: a new key goes last), behind
    /// everything that ticked meanwhile. Those that start together keep the
    /// order they went idle in.
    fn restart_woken_entities(&mut self) {
        if self.ordered.restarts.idle.is_empty() && self.ordered.restarts.restarted.is_empty() {
            return;
        }
        let entity_ticking = self.entity_ticking_area();
        let position = |game: &Self, join: JoinSeq| {
            find_join(&game.tnts, join)
                .map(|i| game.tnts[i].position)
                .or_else(|| find_join(&game.falling, join).map(|i| game.falling[i].position))
                .or_else(|| find_join(&game.orbs, join).map(|i| game.orbs[i].position))
        };
        let idle = std::mem::take(&mut self.ordered.restarts.idle);
        let mut woken = Vec::new();
        for (join, since) in idle {
            match position(self, join) {
                Some(at) if entity_ticking(at.x.floor() as i32, at.z.floor() as i32) => {
                    woken.push((since, join));
                }
                Some(_) => {
                    self.ordered.restarts.idle.insert(join, since);
                }
                None => {}
            }
        }
        woken.sort_unstable();
        for (_, join) in woken {
            self.ordered
                .restarts
                .restarted
                .insert(join, JoinSeq::restart());
        }
        let gone: Vec<JoinSeq> = self
            .ordered
            .restarts
            .restarted
            .keys()
            .copied()
            .filter(|&join| position(self, join).is_none())
            .collect();
        for join in gone {
            self.ordered.restarts.restarted.remove(&join);
        }
    }

    /// `onTickingEnd`: the entity that joined as `join` is in a chunk that
    /// does not tick entities, out of the tick order until it ticks again.
    fn went_idle(&mut self, join: JoinSeq) {
        let restarts = &mut self.ordered.restarts;
        if !restarts.idle.contains_key(&join) {
            restarts.idle_clock += 1;
            restarts.idle.insert(join, restarts.idle_clock);
        }
    }

    /// A level tick starts: what has joined so far ticks this tick.
    pub(super) fn begin_ordered_ticks(&mut self) {
        self.restart_woken_entities();
        let firsts = [
            first_join(&self.armor_stands),
            first_join(&self.boats),
            first_join(&self.carts),
            first_join(&self.tridents),
            first_join(&self.rockets),
            first_join(&self.dropped),
            first_join(&self.mobs),
        ];
        // A batch ticks whole, so an entity of the three kinds goes after the
        // last batch that holds anything that joined before it.
        let mut suffix_min = [JoinSeq::MAX; Batch::COUNT];
        let mut lowest = JoinSeq::MAX;
        for (slot, first) in suffix_min.iter_mut().zip(firsts).rev() {
            lowest = lowest.min(first.unwrap_or(JoinSeq::MAX));
            *slot = lowest;
        }
        self.ordered = OrderedTicks {
            announced: self.ordered.announced,
            born: JoinSeq::upcoming(),
            done: None,
            suffix_min,
            lava_random: None,
            breeze_jitter: None,
            born_projectiles: false,
            deferred_carts: Vec::new(),
            deferred_boats: Vec::new(),
            deferred_tridents: Vec::new(),
            deferred_rockets: Vec::new(),
            pre_ticked_projectiles: Default::default(),
            restarts: std::mem::take(&mut self.ordered.restarts),
        };
    }

    /// Ticks, one at a time in join order, every orb, primed TNT and falling
    /// block that joined before `cut` and has not ticked this tick.
    pub(super) fn run_ordered_ticks(&mut self, cut: JoinSeq, late: bool) -> Result<()> {
        let mut first_error = None;
        let mut followed = None;
        let mut events = false;
        let entity_ticking = self.entity_ticking_area();
        // Who ticks in this run, sorted once: entities that join meanwhile are
        // at or above `born`, so the set cannot grow, only lose the removed.
        let (done, born, announced) =
            (self.ordered.done, self.ordered.born, self.ordered.announced);
        let wanted = |j: JoinSeq| done.is_none_or(|d| j > d) && j < cut && j < born;
        let born_projectiles = self.ordered.born_projectiles;
        let wanted_projectile =
            |j: JoinSeq| done.is_none_or(|d| j > d) && j < cut && (born_projectiles || j < born);
        let mut pending: Vec<(JoinSeq, Pending, JoinSeq)> = Vec::new();
        let ordered = &self.ordered;
        let mut offer = |join: JoinSeq, kind: Pending| {
            let j = ordered.tick_key(join);
            // Orbs are announced after their tick, always; TNT and falling
            // blocks that joined since the last packets wait for them.
            let right_pass = match kind {
                Pending::Orb => !late,
                _ => late == (j >= announced),
            };
            if right_pass && wanted(j) {
                pending.push((j, kind, join));
            }
        };
        self.orbs.iter().for_each(|e| offer(e.join, Pending::Orb));
        self.tnts.iter().for_each(|e| offer(e.join, Pending::Tnt));
        self.falling
            .iter()
            .for_each(|e| offer(e.join, Pending::Falling));
        if !late {
            for p in self.creatures.projectiles.iter() {
                if wanted_projectile(p.join)
                    && !self.ordered.pre_ticked_projectiles.contains(&p.join)
                {
                    pending.push((p.join, Pending::Projectile, p.join));
                }
            }
        }
        pending.sort_unstable_by_key(|&(j, _, _)| j);
        for (key, kind, join) in pending {
            // A projectile born this tick does not move what the orbs, TNT and
            // falling blocks wait for.
            if key < born {
                self.ordered.done = Some(key);
            }
            // ServerLevel.tick: only entities in entity-ticking chunks tick.
            match kind {
                Pending::Projectile => {
                    // ServerLevel.tick: a projectile in a chunk that does not tick entities
                    // is out of the tick list; Horizon flies them wherever they are.
                    if let Err(e) = self.tick_one_projectile(join) {
                        first_error.get_or_insert(e);
                    }
                }
                Pending::Tnt => {
                    let Some(i) = find_join(&self.tnts, join) else {
                        continue;
                    };
                    let at = self.tnts[i].position;
                    if entity_ticking(at.x.floor() as i32, at.z.floor() as i32) {
                        if let Err(e) = self.tick_one_tnt(i) {
                            first_error.get_or_insert(e);
                        }
                    } else {
                        self.went_idle(join);
                    }
                }
                Pending::Falling => {
                    let Some(i) = find_join(&self.falling, join) else {
                        continue;
                    };
                    let at = self.falling[i].position;
                    if entity_ticking(at.x.floor() as i32, at.z.floor() as i32) {
                        events = true;
                        if let Err(e) = self.tick_one_falling(i) {
                            first_error.get_or_insert(e);
                        }
                    } else {
                        self.went_idle(join);
                    }
                }
                Pending::Orb => {
                    let Some(i) = find_join(&self.orbs, join) else {
                        continue;
                    };
                    // ServerLevel.tick: only entities in entity-ticking chunks tick.
                    let at = self.orbs[i].position;
                    if !entity_ticking(at.x.floor() as i32, at.z.floor() as i32) {
                        self.went_idle(join);
                        continue;
                    }
                    let followed = followed.get_or_insert_with(|| self.orb_followed());
                    let o = &mut self.orbs[i];
                    let distance = |feet: &[f64; 3]| -> f64 {
                        (feet[0] - o.position.x).powi(2)
                            + (feet[1] - o.position.y).powi(2)
                            + (feet[2] - o.position.z).powi(2)
                    };
                    let target = followed
                        .iter()
                        .filter(|(feet, _)| distance(feet) < 64.0)
                        .min_by(|a, b| distance(&a.0).total_cmp(&distance(&b.0)))
                        .map(|(_, target)| *target);
                    // An orb has no random of its own here: lava draws from one
                    // made on first use, apart from the level stream.
                    let random = &mut self.ordered.lava_random;
                    let mut next_float = || {
                        random
                            .get_or_insert_with(super::dispenser::entity_random)
                            .next_float()
                    };
                    let stays = {
                        let audio = &mut self.audio;
                        let mut on_sound = |pos: [f64; 3], pitch: f32| {
                            audio.play("minecraft:entity.generic.burn", Some(pos), 0.4, pitch);
                        };
                        o.tick(
                            &self.world,
                            self.res.facts(),
                            self.collision,
                            target,
                            self.remote.is_none(),
                            &mut next_float,
                            Some(self.border.geometry()),
                            &self.res.motion().fluids,
                            &mut on_sound,
                        )
                    };
                    // PowderSnowBlock.entityInside during the move, before an
                    // orb that is done is removed.
                    let snow = (o.previous, o.position, o.bounds(), o.velocity);
                    self.entity_powder_snow_particles(snow.0, snow.1, snow.2, snow.3, false);
                    // `ExperienceOrb.tick`'s `applyEffectsFromBlocks`: a cactus pricks it.
                    if !stays || self.orb_cactus_hits(i) {
                        self.orbs.remove(i);
                    }
                }
            }
        }
        if events && let Err(e) = self.process_level_events() {
            first_error.get_or_insert(e);
        }
        first_error.map_or(Ok(()), Err)
    }

    /// The projectiles still to tick after the mobs, one at a time in join
    /// order with the orbs, primed TNT and falling blocks that joined among
    /// them: what joined after the last of them waits for the end of the tick.
    pub(super) fn run_ordered_projectiles(&mut self) -> Result<()> {
        let Some(last) = self
            .creatures
            .projectiles
            .iter()
            .map(Joined::join_seq)
            .max()
        else {
            return Ok(());
        };
        self.ordered.born_projectiles = true;
        let result = self.run_ordered_ticks(last.successor(), false);
        self.ordered.born_projectiles = false;
        result
    }

    /// Before a batch of another kind ticks: the three kinds' entities that
    /// joined before everything still to tick in the batches from this one on.
    pub(super) fn ordered_before(&mut self, batch: Batch) -> Result<()> {
        let cut = self.ordered.suffix_min[batch as usize];
        if cut == JoinSeq::MAX {
            return Ok(());
        }
        self.run_ordered_ticks(cut, false)
    }

    /// Whether projectile `p` would hit `bounds` this tick (an arrow's or a
    /// plain projectile's entity search, with its 0.3-block margin and the
    /// block clip stopping it).
    pub(super) fn projectile_hits_bounds(&self, p: &Projectile, bounds: Aabb) -> bool {
        if p.stuck
            || matches!(
                p.kind,
                ProjectileKind::WindCharge | ProjectileKind::BreezeWindCharge
            )
        {
            return false;
        }
        if let Some(a) = p.arrow.as_ref()
            && (a.in_ground || a.no_physics)
        {
            return false;
        }
        let (from, movement) = (p.position, p.velocity);
        let area = p
            .bounds()
            .expand_towards(movement)
            .inflate(Vec3::new(1.0, 1.0, 1.0));
        if !bounds.intersects(area) {
            return false;
        }
        let end = horizon_client::arrows::clip_block_hit(
            &self.world,
            self.res.facts(),
            self.collision,
            from,
            movement,
        )
        .map_or(from.add_vector(movement), |hit| hit.0);
        bounds
            .inflate(Vec3::new(0.3, 0.3, 0.3))
            .clip(from, end)
            .is_some()
    }

    /// Whether a wind charge's burst this tick could reach `bounds`: its path
    /// inflated by the burst's diameter (distance <= radius * 2 from the
    /// burst centre).
    pub(super) fn wind_charge_reaches(&self, p: &Projectile, bounds: Aabb) -> bool {
        let radius = if matches!(p.kind, ProjectileKind::BreezeWindCharge) {
            3.0
        } else {
            1.2
        };
        let diameter = f64::from(radius * 2.0);
        let from = p.position;
        let to = from.add_vector(p.velocity);
        let expanded = bounds.inflate(Vec3::new(diameter, diameter, diameter));
        expanded.contains(from) || expanded.contains(to) || expanded.clip(from, to).is_some()
    }

    /// Whether an entity whose tick is about to run as part of an earlier fixed
    /// batch (`boat`, `cart`) must wait for a projectile or trident that joined
    /// before it and reaches it this tick.
    pub(super) fn waits_for_earlier_projectile(&self, target: JoinSeq, bounds: Aabb) -> bool {
        for p in &self.creatures.projectiles {
            if !self.ordered.pending_before(p.join, target) {
                continue;
            }
            let reaches = if matches!(
                p.kind,
                ProjectileKind::WindCharge | ProjectileKind::BreezeWindCharge
            ) {
                self.wind_charge_reaches(p, bounds)
            } else {
                self.projectile_hits_bounds(p, bounds)
            };
            if reaches {
                return true;
            }
        }
        for t in &self.tridents {
            if t.join < target && self.trident_could_hit_bounds(t, bounds) {
                return true;
            }
        }
        false
    }

    /// Ticks, before the mob batch, projectiles that joined before a mob they
    /// will hit this tick (`ServerLevel.tick` ticks entities in join order).
    /// A projectile that also meets an earlier mob waits for the mob batch.
    pub(super) fn pre_tick_projectiles_for_mobs(&mut self) -> Result<()> {
        let mut joins = Vec::new();
        for p in self.creatures.projectiles.iter() {
            if matches!(
                p.kind,
                ProjectileKind::WindCharge | ProjectileKind::BreezeWindCharge
            ) || p.stuck
                || self.ordered.pre_ticked_projectiles.contains(&p.join)
            {
                continue;
            }
            if let Some(a) = p.arrow.as_ref()
                && (a.in_ground || a.no_physics)
            {
                continue;
            }
            let mut hits_later = false;
            let mut hits_earlier = false;
            for m in &self.mobs {
                if !m.alive() || m.removed || !self.projectile_hits_bounds(p, m.bounds()) {
                    continue;
                }
                if m.join < p.join {
                    hits_earlier = true;
                    break;
                }
                if self.ordered.pending_before(p.join, m.join) {
                    hits_later = true;
                }
            }
            if hits_later && !hits_earlier {
                joins.push(p.join);
            }
        }
        joins.sort_unstable();
        joins.dedup();
        for join in joins {
            if self.ordered.pre_ticked_projectiles.contains(&join)
                || find_join(&self.creatures.projectiles, join).is_none()
            {
                continue;
            }
            self.ordered.pre_ticked_projectiles.insert(join);
            self.tick_one_projectile(join)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{OrderedTicks, find_join};
    use horizon_client::join_seq::{JoinList, JoinSeq, Joined as _};

    #[derive(Clone)]
    struct E {
        join: JoinSeq,
    }
    horizon_client::impl_joined!(E);

    /// The run looks each entity up by join number: in a list in join order,
    /// one put back out of order, and after the entity left.
    #[test]
    fn find_join_finds_by_number_in_or_out_of_order() {
        let mut list = JoinList::default();
        for _ in 0..5 {
            list.push(E {
                join: JoinSeq::UNJOINED,
            });
        }
        let joins: Vec<JoinSeq> = list.iter().map(|e| e.join_seq()).collect();
        for (i, &j) in joins.iter().enumerate() {
            assert_eq!(find_join(&list, j), Some(i));
        }
        list.swap(0, 4);
        list.swap(1, 3);
        assert_eq!(find_join(&list, joins[0]), Some(4));
        assert_eq!(find_join(&list, joins[4]), Some(0));
        assert_eq!(find_join(&list, joins[1]), Some(3));
        let gone = list.remove(2).join_seq();
        assert_eq!(find_join(&list, gone), None);
    }

    /// `EntityTickList.add` puts an entity that starts ticking again at the
    /// end: its key is a number above everything that joined, its join stays.
    #[test]
    fn a_restarted_entity_ticks_at_its_restart_number() {
        let mut ordered = OrderedTicks::default();
        let first = JoinSeq::restart();
        let second = JoinSeq::restart();
        assert_eq!(ordered.tick_key(first), first);
        let at_end = JoinSeq::restart();
        ordered.restarts.restarted.insert(first, at_end);
        assert_eq!(ordered.tick_key(first), at_end);
        assert!(ordered.tick_key(first) > ordered.tick_key(second));
        assert_eq!(ordered.tick_key(second), second);
    }

    /// An entity that joined before another and has not ticked yet comes
    /// before it; one already ticked, or not yet due this tick, does not.
    #[test]
    fn a_pending_entity_comes_before_a_later_join() {
        let mut ordered = OrderedTicks::default();
        ordered.born = JoinSeq::MAX;
        ordered.announced = JoinSeq::MAX;
        let earlier = JoinSeq::restart();
        let later = JoinSeq::restart();
        assert!(ordered.pending_before(earlier, later));
        assert!(!ordered.pending_before(later, earlier));
        ordered.done = Some(earlier);
        assert!(!ordered.pending_before(earlier, later));
        ordered.done = None;
        ordered.born = earlier;
        assert!(!ordered.pending_before(earlier, later));
        ordered.born = JoinSeq::MAX;
        ordered.announced = earlier;
        assert!(!ordered.pending_before(earlier, later));
    }

    /// A walk cut after the last projectile includes it and nothing joined later.
    #[test]
    fn a_successor_cut_includes_its_entity_only() {
        let joined = JoinSeq::restart();
        let later = JoinSeq::restart();
        let cut = joined.successor();
        assert!(joined < cut);
        assert!(later >= cut);
        assert_eq!(JoinSeq::MAX.successor(), JoinSeq::MAX);
    }
}
