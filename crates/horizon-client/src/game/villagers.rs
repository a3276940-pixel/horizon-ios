//! What villagers do with each other and with the player: gossip and
//! reputation, sharing food and wares, picking up dropped items, making
//! babies, calling iron golems and the prices they ask.
use super::Game;
use horizon_client::{
    gossip::{self, GossipType},
    items::ItemStack,
    mobs::{Mob, Species, Who, spawning, villager, villager_brain},
};
use horizon_core::geometry::Vec3;

fn block_of(p: Vec3) -> [i32; 3] {
    [p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32]
}
fn apply_hurt_gossip(e: &mut villager::Ext, alive: bool, hits: &[(Who, [i32; 4])]) -> usize {
    let mut angry = 0;
    for &(attacker, uuid) in hits {
        e.gossips.add(
            uuid,
            GossipType::MinorNegative,
            gossip::REPUTATION_CHANGE_PER_EVENT,
        );
        if alive && attacker == Who::Player {
            angry += 1;
        }
    }
    angry
}
impl Game<'_> {
    fn villager_index(&self, id: u32) -> Option<usize> {
        self.mobs
            .iter()
            .position(|m| m.id == id && m.species() == Species::Villager)
    }
    fn item_max_stack(&self, item: &str) -> u32 {
        self.items().get(item).map_or(64, |i| i.max_stack)
    }
    /// `WorkAtPoi.start`'s restock asked before the offers exist:
    /// `shouldRestock`'s `getOffers` rolls them here, then its counters,
    /// catch-up demand and `restock` run on the new offers.
    pub(super) fn merchant_restock_offers(&mut self, mob: u32) {
        let Some(index) = self.mobs.iter().position(|m| m.id == mob) else {
            return;
        };
        let (game_time, day_time) = (self.world.game_time, self.world.day_time);
        // Vanilla `shouldRestock` rolls a not-yet-made offer list only when
        // it asks for the offers: catch-up demand on a new day, or
        // `needsToRestock` when restocking is allowed. Otherwise the offers
        // stay unrolled; only the check day time is stamped.
        let rolls = self.mobs[index].extra.trade.as_ref().map_or_else(
            || horizon_client::merchant::Trader::default().restock_rolls_offers(game_time, day_time),
            |t| t.restock_rolls_offers(game_time, day_time),
        );
        if !rolls {
            match &mut self.mobs[index].extra.trade {
                Some(t) => t.check_day = day_time,
                None => {
                    self.mobs[index].extra.trade =
                        Some(Box::new(horizon_client::merchant::Trader {
                            unset: true,
                            check_day: day_time,
                            ..Default::default()
                        }));
                }
            }
            return;
        }
        self.ensure_offers(index);
        let Some(t) = self.mobs[index].extra.trade.as_mut().filter(|t| !t.unset) else {
            return;
        };
        let restock = t.should_restock(game_time, day_time);
        if restock {
            t.restock(game_time);
        }
    }
    /// `WorkAtComposter.useWorkstation`: at a composter the farmer makes
    /// bread, then composts seeds.
    pub(super) fn villager_work_at_composter(&mut self, id: u32, pos: [i32; 3]) {
        let Some(i) = self.villager_index(id) else {
            return;
        };
        if self.composter_level(pos).is_none() {
            return;
        }
        self.villager_make_bread(i);
        self.villager_compost_items(i, pos);
    }
    /// `WorkAtComposter.makeBread`: up to three loaves from nine wheat while
    /// the villager holds at most 36 bread; what does not fit drops.
    fn villager_make_bread(&mut self, i: usize) {
        let max_stack = self.item_max_stack("minecraft:bread");
        let e = villager::ext_mut(&mut self.mobs[i]);
        if e.count_item("minecraft:bread") > 36 {
            return;
        }
        let loaves = (e.count_item("minecraft:wheat") / 3).min(3);
        if loaves == 0 {
            return;
        }
        e.remove_item("minecraft:wheat", loaves * 3);
        let left = e.add_item(ItemStack::new("minecraft:bread", loaves), max_stack);
        if let Some(rest) = left {
            // spawnAtLocation(level, stack, 0.5F)
            let p = self.mobs[i].position;
            self.spawn_item(rest, [p.x, p.y + 0.5, p.z], [0.0, 0.2, 0.0], 10);
        }
    }
    /// `BehaviorUtils.throwItem`: toss a stack from a villager's hand toward
    /// a point.
    fn villager_throw(&mut self, from: Vec3, eye: f64, to: Vec3, stack: ItemStack) {
        let at = [from.x, eye - 0.3, from.z];
        let d = Vec3::new(to.x - from.x, to.y - from.y, to.z - from.z).normalize();
        self.spawn_item(stack, at, [d.x * 0.3, d.y * 0.3, d.z * 0.3], 10);
    }

    /// `TradeWithVillager.tick` for one pair: gossip (at most once in 1200
    /// ticks for both), then surplus food and wanted wares tossed over.
    pub(super) fn villager_meet(&mut self, a: u32, b: u32) {
        let (Some(ia), Some(ib)) = (self.villager_index(a), self.villager_index(b)) else {
            return;
        };
        let now = self.world.game_time;
        let items = world_items!(self);
        let meeting = villager::meet(&mut self.mobs, ia, ib, now, |item| {
            items.get(item).map_or(64, |i| i.max_stack)
        });
        for stack in meeting.thrown {
            self.villager_throw(meeting.from, meeting.eye, meeting.to, stack);
        }
        if meeting.gossiped {
            self.villager_golem_check(a, 5);
        }
    }

    /// `Villager.spawnGolemIfNeeded`: when enough villagers nearby that
    /// slept recently and saw no golem agree, an iron golem appears.
    pub(super) fn villager_golem_check(&mut self, id: u32, needed: usize) {
        let Some(i) = self.villager_index(id) else {
            return;
        };
        let now = self.world.game_time;
        let Some(near) = villager::golem_summoners(&self.mobs, i, now, needed) else {
            return;
        };
        if self.try_spawn_iron_golem(block_of(self.mobs[i].position)) {
            for j in near {
                villager_brain::golem_detected(&mut self.mobs[j], now);
            }
        }
    }
    /// `SpawnUtil.trySpawnMob(IRON_GOLEM, ...)`: a golem near `start`, with
    /// the ambient sound `trySpawnMob` plays.
    fn try_spawn_iron_golem(&mut self, start: [i32; 3]) -> bool {
        let Some(kind) = self.res.mob_types().get("minecraft:iron_golem").cloned() else {
            return false;
        };
        let id = self.next_entity.get() + 1;
        let mut random = self.world.random.clone();
        let golem = villager::summon_golem(
            &self.mob_world_base(&[]),
            start,
            &mut random,
            Some(self.border.geometry()),
            |random, at, yaw| {
                let mut m = Mob::new(id, kind.clone(), at, yaw);
                villager::finalize_summoned_golem(&mut m, random);
                m
            },
        );
        self.world.random = random;
        let Some(mut golem) = golem else {
            return false;
        };
        golem.id = self.next_entity.alloc_one();
        let sound = golem.kind.sounds[0];
        if !sound.is_empty() {
            let at = golem.center();
            self.audio
                .play(&format!("minecraft:{sound}"), Some(at), 1.0, 1.0);
        }
        self.mobs.push(golem);
        self.native_mobs_joined(self.mobs.len() - 1, false);
        true
    }

    /// `VillagerMakeLove.tryToGiveBirth`: both eat, a free bed within 48
    /// blocks is taken for the child, who is a baby villager of one of
    /// three villager types.
    pub(super) fn villager_birth(
        &mut self,
        parent: u32,
        partner: u32,
        child: Option<([i32; 3], Option<u8>)>,
    ) {
        let (Some(ia), Some(ib)) = (self.villager_index(parent), self.villager_index(partner))
        else {
            return;
        };
        villager::ext_mut(&mut self.mobs[ib]).eat_and_digest();
        let from = self.mobs[ia].position;
        let Some((bed, variant)) = child else {
            // VillagerMakeLove: entity event 13 for the partner, then the parent.
            for i in [ib, ia] {
                let id = self.mobs[i].id;
                self.mob_event_particles(id, 13);
            }
            return;
        };
        let variant = variant.unwrap_or_else(|| {
            let facts = self.biome_facts(
                from.x.floor() as i32,
                from.y.floor() as i32,
                from.z.floor() as i32,
            );
            spawning::villager_type(&facts)
        });
        self.mobs[ib].extra.age = 6000;
        let Some(id) =
            self.spawn_mob_for("minecraft:villager", [from.x, from.y, from.z], true, true)
        else {
            return;
        };
        super::server_mods::lifetime::on_spawned_mob(
            self,
            id,
            horizon_server_mods::tis_lifetime::SpawnReason::Breeding,
            None,
        );
        if let Some(child) = self.mobs.iter_mut().find(|m| m.id == id) {
            child.extra.variant = variant;
            child.extra.variant2 = villager::NONE;
            child.extra.age = -24000;
            child.extra.bed = Some(bed);
        }
        // VillagerMakeLove.giveBirth: entity event 12 for the child.
        self.mob_event_particles(id, 12);
    }
    /// `Level.broadcastEntityEvent` of an event whose `handleEntityEvent`
    /// draws particles about the mob (villager 12, 13 and 14, taming 6 and 7,
    /// love 18): the guests get the byte, and this game draws it as its own
    /// client would.
    pub(super) fn mob_event_particles(&mut self, id: u32, event: i8) {
        let Some(m) = self.mobs.iter().find(|m| m.id == id) else {
            return;
        };
        let at = [m.position.x, m.position.y, m.position.z];
        self.lan_entity_event(id as i32, event, at);
        self.entity_event_particles(id, event);
    }
    /// `handleEntityEvent(event)`'s particles about mob `id`
    /// (`Villager`, `TamableAnimal`, `AbstractHorse`, `Animal`, `Allay`).
    pub(super) fn entity_event_particles(&mut self, id: u32, event: i8) {
        let Some(m) = self.mobs.iter().find(|m| m.id == id) else {
            return;
        };
        if let Some((kind, burst)) =
            horizon_client::particles::entity_event_burst(&m.kind.id, event as u8)
        {
            self.particles_around_mob(id, kind, burst);
        }
    }
    /// `particles::around_self` about mob `id`.
    pub(super) fn particles_around_mob(
        &mut self,
        id: u32,
        kind: &'static str,
        burst: horizon_client::particles::Burst,
    ) {
        let Some(m) = self.mobs.iter().find(|m| m.id == id) else {
            return;
        };
        let feet = [m.position.x, m.position.y, m.position.z];
        let size = [f64::from(m.width()), f64::from(m.height())];
        self.particles_around(kind, feet, size, burst);
    }
    /// `particles::around_self` on the client: the particle engine's random
    /// stands in for the client entity's, so no server draw moves.
    pub(super) fn particles_around(
        &mut self,
        kind: &'static str,
        feet: [f64; 3],
        size: [f64; 2],
        burst: horizon_client::particles::Burst,
    ) {
        let Some(ty) = horizon_client::particles::ParticleType::from_name(kind) else {
            return;
        };
        let options = horizon_client::particles::ParticleOptions::simple(ty);
        let mut spawned = Vec::new();
        horizon_client::particles::around_self(
            self.particles.random(),
            feet,
            size[0],
            size[1],
            burst,
            |p, v| spawned.push((p, v)),
        );
        for (p, v) in spawned {
            self.particles.add(&options, p, v);
        }
    }

    /// `NearestItemSensor.doTick` for the villagers whose sensor is due: the
    /// nearest dropped item within 32 blocks that `Villager.wantsToPickUp`
    /// accepts and the villager sees, or none. The sensor stores the memory
    /// for every villager, as vanilla does; `GoToWantedItem.create` then gates
    /// targeting on `canPickUpLoot()`.
    pub(super) fn villager_item_sense(&mut self) {
        if self.dropped.is_empty() {
            for m in &mut self.mobs {
                if m.species() == Species::Villager && villager_brain::take_item_scan(m) {
                    villager_brain::set_wanted_item(m, None);
                }
            }
            return;
        }
        let picks_up = self
            .res
            .items()
            .item_tags
            .get("minecraft:villager_picks_up")
            .cloned();
        let mut due = Vec::new();
        for (i, m) in self.mobs.iter_mut().enumerate() {
            if m.species() == Species::Villager && villager_brain::take_item_scan(m) {
                due.push(i);
            }
        }
        if due.is_empty() {
            return;
        }
        let w = self.mob_world_base(&[]);
        let mut found = Vec::new();
        for i in due {
            let m = &self.mobs[i];
            let area = m.bounds().inflate(Vec3::new(32.0, 16.0, 32.0));
            let requested = villager::requested_items(m);
            let eye = Vec3::new(m.position.x, m.eye_y(), m.position.z);
            let mut best: Option<(f64, Vec3)> = None;
            for e in &self.dropped {
                let d = e.position.distance_squared(m.position);
                if best.is_some_and(|(b, _)| d >= b)
                    || !e.bounds().intersects(area)
                    || d >= 32.0 * 32.0
                {
                    continue;
                }
                let item = &e.stack.item;
                let wants = villager::food_points(item) > 0
                    || picks_up.as_ref().is_some_and(|t| t.contains(&**item))
                    || requested.contains(&&**item);
                let fits =
                    villager::ext(m).is_none_or(|x| x.can_add(&e.stack, self.item_max_stack(item)));
                // ItemEntity's eye height is 0.2125.
                let at = Vec3::new(e.position.x, e.position.y + 0.2125, e.position.z);
                if wants && fits && w.line_of_sight(eye, at) {
                    best = Some((d, e.position));
                }
            }
            found.push((i, best.map(|(_, p)| [p.x, p.y, p.z])));
        }
        for (i, at) in found {
            villager_brain::set_wanted_item(&mut self.mobs[i], at);
        }
    }
    /// `Mob.aiStep` item pickup for villagers (`InventoryCarrier`): food,
    /// seeds and what their profession wants, from within a block.
    pub(super) fn villager_pickups(&mut self) {
        if self.dropped.is_empty() || !self.ui.rules.bool("mob_griefing") {
            return;
        }
        let picks_up = self
            .res
            .items()
            .item_tags
            .get("minecraft:villager_picks_up")
            .cloned();
        for i in 0..self.mobs.len() {
            let m = &self.mobs[i];
            if m.species() != Species::Villager || !m.alive() {
                continue;
            }
            let mob_kind = m.kind.id.clone();
            let (pos, half) = (m.position, f64::from(m.width()) / 2.0 + 1.0);
            let top = f64::from(m.height());
            let requested = villager::requested_items(m);
            let mut j = 0;
            while j < self.dropped.len() {
                let e = &self.dropped[j];
                let near = (e.position.x - pos.x).abs() <= half
                    && (e.position.z - pos.z).abs() <= half
                    && e.position.y >= pos.y - 0.25
                    && e.position.y <= pos.y + top;
                let item = e.stack.item.clone();
                let wants = villager::food_points(&item) > 0
                    || picks_up.as_ref().is_some_and(|t| t.contains(&*item))
                    || requested.contains(&&*item);
                if !near || e.pickup_delay > 0 || !wants {
                    j += 1;
                    continue;
                }
                let max = self.item_max_stack(&item);
                let stack = self.dropped[j].stack.clone();
                if !villager::ext_mut(&mut self.mobs[i]).can_add(&stack, max) {
                    j += 1;
                    continue;
                }
                let before = self.dropped[j].clone();
                let rest = villager::ext_mut(&mut self.mobs[i]).add_item(stack, max);
                if rest.as_ref().is_none_or(|r| r.count < before.stack.count) {
                    let id = self.mobs[i].id;
                    self.add_pickup(
                        super::pickups::Taken::Item(Box::new(before)),
                        super::pickups::Collector::Mob(id),
                    );
                }
                match rest {
                    None => {
                        self.remove_dropped_reason(
                            j,
                            horizon_server_mods::tis_lifetime::RemovalReason::MobPickup(
                                mob_kind.clone(),
                            ),
                        );
                    }
                    Some(rest) => {
                        self.dropped[j].stack.count = rest.count;
                        j += 1;
                    }
                }
            }
        }
    }

    /// The UUID of the player who last hurt a mob (`last_hurt_by_player`:
    /// None for the host, else the guest's connection): the reputation a
    /// villager keeps is that player's, the one trading looks up.
    pub(super) fn player_uuid_of(&self, who: Option<u32>) -> Option<[i32; 4]> {
        let uuid = match who {
            None => return self.level.player_uuid,
            // While that guest acts its own UUID is swapped in.
            Some(conn) if self.lan_acting == Some(conn) => self.lan_acting_uuid?,
            Some(conn) => self.lan.as_ref()?.hub.guest(conn)?.uuid,
        };
        Some(horizon_client::lan::playerdata::uuid_ints(uuid))
    }
    /// `NeutralMob.readPersistentAngerSaveData` after a mob loads: a saved
    /// `angry_at` UUID naming a guest in this level binds the mob to them
    /// (`mob_players`); one naming a loaded mob becomes that target; a legacy
    /// save naming the single player on a dedicated server stays angry at an
    /// absent UUID instead of being handed to the nearest guest (#25283).
    pub(super) fn resolve_mob_anger_after_load(&mut self, m: &mut Mob) {
        let left = horizon_client::mobs::anger_left(m.extra.anger_end, self.world.game_time);
        if left > 0 {
            m.extra.anger = left;
        }
        if let Some(uuid) = m.ai.angry_at_ref {
            let guest = self.lan.as_ref().and_then(|host| {
                host.hub
                    .guests
                    .iter()
                    .find(|g| {
                        host.hub.here(g)
                            && horizon_client::lan::playerdata::uuid_ints(g.uuid) == uuid
                    })
                    .map(|g| g.conn)
            });
            if let Some(conn) = guest {
                if let Some(host) = self.lan.as_mut() {
                    host.mob_players.insert(m.id, conn);
                }
                m.extra.angry_at = Some(Who::Player);
                m.ai.angry_at_ref = None;
            } else if let Some(mob_id) = self.mob_by_uuid(uuid) {
                m.extra.angry_at = Some(Who::Mob(mob_id));
            }
        } else if m.extra.angry_at == Some(Who::Player)
            && self.options.execution_role == super::execution_role::ExecutionRole::DedicatedServer
        {
            // A dedicated server has no player of its own: the saved name is
            // an absent UUID, kept as that UUID, not handed to the nearest guest.
            m.extra.angry_at = Some(Who::Mob(0));
            m.ai.angry_at_ref = Some(horizon_client::entity_nbt::player_uuid());
        }
        if m.extra.anger > 0
            && let Some(who) = m.extra.angry_at
            && who != Who::Mob(0)
            && !m.built_by_player()
        {
            m.ai.target = Some(who);
        }
    }
    /// Retry resolved `angry_at` references of loaded mobs against the guests
    /// and mobs now present: a guest who joined or a mob whose chunk loaded
    /// after this one becomes the target, as the UUID finally names them.
    pub(super) fn resolve_angry_at_refs(&mut self) {
        // A dedicated server has no player of its own: a mob angry at
        // `Who::Player` with no guest bound names a player who is not here,
        // kept as that absent UUID instead of the nearest guest.
        if self.options.execution_role == super::execution_role::ExecutionRole::DedicatedServer {
            let single = horizon_client::entity_nbt::player_uuid();
            if let Some(host) = self.lan.as_ref() {
                let bound = &host.mob_players;
                for m in &mut self.mobs {
                    if m.extra.angry_at == Some(Who::Player)
                        && m.ai.angry_at_ref.is_none()
                        && !bound.contains_key(&m.id)
                    {
                        m.extra.angry_at = Some(Who::Mob(0));
                        m.ai.angry_at_ref = Some(single);
                        if m.ai.target == Some(Who::Player) {
                            m.ai.target = None;
                        }
                    }
                }
            }
        }
        let ids: Vec<u32> = self
            .mobs
            .iter()
            .filter(|m| m.ai.angry_at_ref.is_some())
            .map(|m| m.id)
            .collect();
        for id in ids {
            let Some(i) = self.mobs.iter().position(|m| m.id == id) else {
                continue;
            };
            let Some(uuid) = self.mobs[i].ai.angry_at_ref else {
                continue;
            };
            let left = horizon_client::mobs::anger_left(
                self.mobs[i].extra.anger_end,
                self.world.game_time,
            );
            if left > 0 {
                self.mobs[i].extra.anger = left;
            }
            // A legacy save naming the single player on a dedicated server is
            // an absent UUID, not a guest to look up.
            if uuid == horizon_client::entity_nbt::player_uuid() {
                continue;
            }
            let guest = self.lan.as_ref().and_then(|host| {
                host.hub
                    .guests
                    .iter()
                    .find(|g| {
                        host.hub.here(g)
                            && horizon_client::lan::playerdata::uuid_ints(g.uuid) == uuid
                    })
                    .map(|g| g.conn)
            });
            if let Some(conn) = guest {
                if let Some(host) = self.lan.as_mut() {
                    host.mob_players.insert(id, conn);
                }
                let m = &mut self.mobs[i];
                m.extra.angry_at = Some(Who::Player);
                m.ai.angry_at_ref = None;
                if m.extra.anger > 0 && !m.built_by_player() {
                    m.ai.target = Some(Who::Player);
                }
            } else if let Some(mob_id) = self.mob_by_uuid(uuid) {
                let m = &mut self.mobs[i];
                m.extra.angry_at = Some(Who::Mob(mob_id));
                if m.extra.anger > 0 && !m.built_by_player() {
                    m.ai.target = Some(Who::Mob(mob_id));
                }
            }
        }
        self.resolve_warden_angers();
    }
    /// `Warden.readAdditionalSaveData` + `AngerManagement.convertFromUuids`:
    /// resolve the anger suspects saved by UUID against the players and mobs
    /// in the level, each tick as `resolve_angry_at_refs` runs.
    pub(super) fn resolve_warden_angers(&mut self) {
        let ids: Vec<u32> = self
            .mobs
            .iter()
            .filter(|m| {
                m.extra
                    .warden
                    .as_ref()
                    .is_some_and(|st| !st.anger.unresolved().is_empty())
            })
            .map(|m| m.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let single_player = self.level.player_uuid;
        let default_player = horizon_client::entity_nbt::player_uuid();
        let guest_uuids: Vec<[i32; 4]> = self
            .lan
            .as_ref()
            .map(|host| {
                host.hub
                    .guests
                    .iter()
                    .filter(|g| host.hub.here(g))
                    .map(|g| horizon_client::lan::playerdata::uuid_ints(g.uuid))
                    .collect()
            })
            .unwrap_or_default();
        for mob_id in ids {
            let Some(i) = self.mobs.iter().position(|m| m.id == mob_id) else {
                continue;
            };
            let pending: Vec<[i32; 4]> = self.mobs[i]
                .extra
                .warden
                .as_ref()
                .map(|st| st.anger.unresolved().iter().map(|(u, _)| *u).collect())
                .unwrap_or_default();
            let mut resolved: Vec<([i32; 4], Option<Who>)> = Vec::with_capacity(pending.len());
            for uuid in pending {
                let who = if Some(uuid) == single_player
                    || uuid == default_player
                    || guest_uuids.contains(&uuid)
                {
                    Some(Who::Player)
                } else {
                    self.mob_by_uuid(uuid).map(Who::Mob)
                };
                resolved.push((uuid, who));
            }
            if let Some(st) = self.mobs[i].extra.warden.as_mut() {
                let changed = st.anger.convert_from_uuids(|uuid| {
                    resolved
                        .iter()
                        .find(|(u, _)| *u == uuid)
                        .and_then(|(_, who)| *who)
                });
                if changed {
                    st.client_anger = st.anger.active_anger(st.target());
                }
            }
        }
    }
    /// Stamp the acting player's UUID onto the newest queued player hit on a
    /// villager, when a hit lands through a path whose damage carried no UUID.
    pub(super) fn stamp_villager_hurt_by_player(&mut self, id: u32, uuid: [i32; 4]) {
        if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
            horizon_client::mobs::ai::stamp_pending_hurt_by_player(m, uuid);
        }
    }
    /// `Villager.customServerAiStep`'s deferred trade level-up: the timer
    /// `villager_brain::tick` counts down to 0 while the villager is not
    /// trading; `increaseMerchantCareer` then adds the next level's offers
    /// and regeneration.
    fn villager_career_level_up(&mut self) {
        let ids: Vec<u32> = self
            .mobs
            .iter()
            .filter(|m| {
                m.species() == Species::Villager
                    && m.alive()
                    && !m.extra.flag2
                    && m.extra.trade.as_deref().is_some_and(|t| {
                        t.increase_profession_level_on_update && t.update_merchant_timer == 0
                    })
            })
            .map(|m| m.id)
            .collect();
        for id in ids {
            let Some(index) = self.villager_index(id) else {
                continue;
            };
            let level = i32::from(self.mobs[index].extra.variant3.max(1));
            if let Some(t) = self.mobs[index].extra.trade.as_mut() {
                t.increase_profession_level_on_update = false;
                t.update_merchant_timer = 0;
            }
            if !horizon_client::merchant::can_level_up(level) {
                continue;
            }
            let next = level + 1;
            self.mobs[index].extra.variant3 = next as u8;
            let offers = self.villager_career_offers(index, next);
            if let Some(t) = self.mobs[index].extra.trade.as_mut() {
                t.offers.extend(offers);
            }
            self.mobs[index].add_effect("minecraft:regeneration", 200, 0);
        }
    }
    /// `Villager.setLastHurtByMob` and `ServerLevel.onReputationEvent`: each
    /// accepted hit counts against that hit's attacker with the villager that
    /// was hit, and player hits on a living villager emit the angry-villager
    /// event (#22108).
    pub(super) fn villager_reputation_tick(&mut self) {
        let mut angry = Vec::new();
        for i in 0..self.mobs.len() {
            if self.mobs[i].species() != Species::Villager
                || self.mobs[i].ai.pending_hurt_by.is_empty()
            {
                continue;
            }
            let at = self.mobs[i].id;
            let pending = std::mem::take(&mut self.mobs[i].ai.pending_hurt_by);
            let mut resolved: Vec<(Who, [i32; 4])> = Vec::new();
            for (attacker, stamped) in pending {
                let uuid = match attacker {
                    Who::Player => stamped.or_else(|| {
                        let hurt_by = self.last_hurt_by_player.get(&at).copied().flatten();
                        self.player_uuid_of(hurt_by)
                    }),
                    Who::Mob(id) => Some(self.mob_uuid(id)),
                };
                if let Some(uuid) = uuid {
                    resolved.push((attacker, uuid));
                }
            }
            let alive = self.mobs[i].alive();
            let e = villager::ext_mut(&mut self.mobs[i]);
            let events = apply_hurt_gossip(e, alive, &resolved);
            if events > 0 {
                angry.extend(std::iter::repeat_n(at, events));
            }
        }
        // Villager.setLastHurtByMob: entity event 13.
        for id in angry {
            self.mob_event_particles(id, 13);
        }
        // This runs every tick after the mobs ticked: apply the deferred
        // trade level-ups whose `customServerAiStep` timer just ran out.
        self.villager_career_level_up();
    }
    /// `Villager.tellWitnessesThatIWasMurdered`: the villagers that saw a
    /// player kill one remember it as a major wrong.
    /// `killer` is the guest connection that last hurt it (None: the host).
    pub(super) fn villager_murdered(&mut self, victim: &Mob, by_player: bool, killer: Option<u32>) {
        if victim.species() != Species::Villager || !by_player {
            return;
        }
        let Some(uuid) = self.player_uuid_of(killer) else {
            return;
        };
        let eye = Vec3::new(victim.position.x, victim.eye_y(), victim.position.z);
        let witnesses: Vec<usize> = {
            let w = self.mob_world_base(&[]);
            self.mobs
                .iter()
                .enumerate()
                .filter(|(_, m)| {
                    m.id != victim.id
                        && m.species() == Species::Villager
                        && m.alive()
                        && (m.position.x - victim.position.x).abs() <= 16.0
                        && (m.position.y - victim.position.y).abs() <= 16.0
                        && (m.position.z - victim.position.z).abs() <= 16.0
                        && w.line_of_sight(eye, Vec3::new(m.position.x, m.eye_y(), m.position.z))
                })
                .map(|(i, _)| i)
                .collect()
        };
        for i in witnesses {
            villager::ext_mut(&mut self.mobs[i]).gossips.add(
                uuid,
                GossipType::MajorNegative,
                gossip::REPUTATION_CHANGE_PER_EVENT,
            );
        }
    }
    /// `ReputationEventType.TRADE`: each trade earns a little trust.
    pub(super) fn villager_traded(&mut self, id: u32) {
        if let Some(uuid) = self.level.player_uuid {
            self.villager_traded_by(id, uuid);
        }
    }
    /// The TRADE reputation event from the player `uuid` (a guest's too).
    pub(super) fn villager_traded_by(&mut self, id: u32, uuid: [i32; 4]) {
        let Some(i) = self.villager_index(id) else {
            return;
        };
        villager::ext_mut(&mut self.mobs[i]).gossips.add(
            uuid,
            GossipType::Trading,
            gossip::REPUTATION_CHANGE_PER_TRADE,
        );
        // Villager.customServerAiStep after a trade: entity event 14.
        self.mob_event_particles(id, 14);
    }
    /// `Villager.getPlayerReputation` of the local player.
    pub(super) fn villager_reputation(&self, id: u32) -> i32 {
        let Some(uuid) = self.level.player_uuid else {
            return 0;
        };
        self.villager_reputation_of(id, uuid)
    }
    /// `Villager.getPlayerReputation` of the player `uuid`.
    pub(super) fn villager_reputation_of(&self, id: u32, uuid: [i32; 4]) -> i32 {
        self.villager_index(id)
            .and_then(|i| villager::ext(&self.mobs[i]))
            .map_or(0, |e| e.gossips.reputation(uuid))
    }
    /// The Hero of the Village amplifier of the player, if any.
    pub(super) fn hero_amplifier(&self) -> Option<i32> {
        self.potions.effects.amplifier("hero_of_the_village")
    }
    /// `AbstractBedBlock.kickVillagerOutOfBed`: the first sleeping villager
    /// whose box touches the bed's head block wakes up
    /// (`Villager.stopSleeping`). Whether one did.
    pub(super) fn kick_villager_out_of_bed(&mut self, head: [i32; 3]) -> bool {
        let min = Vec3::new(f64::from(head[0]), f64::from(head[1]), f64::from(head[2]));
        let max = Vec3::new(min.x + 1.0, min.y + 1.0, min.z + 1.0);
        let Some(i) = self.mobs.iter().position(|m| {
            m.species() == Species::Villager
                && villager::sleeping(m)
                && m.bounds().intersects_corners(min, max)
        }) else {
            return false;
        };
        let id = self.mobs[i].id;
        self.wake_villager(id);
        true
    }
    /// `LivingEntity.stopSleeping` for the villager `id`, outside its own
    /// tick: it stands up and its bed is no longer occupied.
    pub(super) fn wake_villager(&mut self, id: u32) {
        let Some(i) = self.mobs.iter().position(|m| m.id == id) else {
            return;
        };
        let mut mobs = std::mem::take(&mut self.mobs);
        let mut events = Vec::new();
        villager::stop_sleeping(&mut mobs[i], &self.mob_world_base(&[]), &mut events);
        villager_brain::woken(&mut mobs[i], self.world.game_time);
        self.mobs = mobs;
        if let Err(e) = self.handle_mob_events(events) {
            log::warn!("waking villager {id}: {e}");
        }
    }
}

#[cfg(test)]
mod entity_event_particle_tests {
    /// The raid sweat (42) and the dolphin's treasure hearts (38) are in the
    /// table that now decides which entity events draw particles.
    #[test]
    fn the_table_draws_the_raid_sweat_and_the_dolphin_event() {
        let kind = |entity, event| {
            horizon_client::particles::entity_event_burst(entity, event).map(|(k, _)| k)
        };
        assert_eq!(kind("villager", 42), Some("splash"));
        assert_eq!(kind("dolphin", 38), Some("happy_villager"));
        assert_eq!(kind("villager", 2), None);
    }
}

#[cfg(test)]
mod hurt_gossip_tests {
    use super::*;

    #[test]
    fn same_tick_player_and_mob_hits_both_add_gossip_and_only_player_angers() {
        let mut e = villager::Ext::default();
        let a = [1, 2, 3, 4];
        let b = [5, 6, 7, 8];
        let c = [9, 10, 11, 12];
        let angry = apply_hurt_gossip(
            &mut e,
            true,
            &[(Who::Player, a), (Who::Mob(2), b), (Who::Player, c)],
        );
        assert_eq!(angry, 2, "only player hits anger the villager");
        assert_eq!(
            e.gossips.get(a, GossipType::MinorNegative),
            gossip::REPUTATION_CHANGE_PER_EVENT
        );
        assert_eq!(
            e.gossips.get(b, GossipType::MinorNegative),
            gossip::REPUTATION_CHANGE_PER_EVENT
        );
        assert_eq!(
            e.gossips.get(c, GossipType::MinorNegative),
            gossip::REPUTATION_CHANGE_PER_EVENT
        );
    }
}
