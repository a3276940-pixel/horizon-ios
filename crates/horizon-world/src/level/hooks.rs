//! `neighborChanged`, `onPlace`, `affectNeighborsAfterRemoval` and
//! `updateIndirectNeighbourShapes` for the overriding vanilla classes.
use super::{
    LevelAccess, LevelEvent, Sim,
    classes::Class,
    states::BlockId,
    update::{below, rel},
};
use crate::registry::BlockStateId;
use horizon_core::{geometry::Direction, position::BlockPos, random::RandomSource};

impl<L: LevelAccess + ?Sized> Sim<'_, L> {
    /// `BlockState.handleNeighborChanged`.
    pub fn neighbor_changed(
        &mut self,
        state: BlockStateId,
        pos: BlockPos,
        changed: BlockId,
        moved: bool,
    ) {
        self.neighbor_changed_oriented(state, pos, changed, None, moved);
    }
    pub fn neighbor_changed_oriented(
        &mut self,
        state: BlockStateId,
        pos: BlockPos,
        changed: BlockId,
        orientation: Option<super::orientation::Orientation>,
        moved: bool,
    ) {
        self.level
            .observe_neighbor_changed(pos, state, changed, moved);
        let b = self.b;
        let block = b.block(state);
        let chain = &b.data(state).chain;
        for &class in chain.iter() {
            match class {
                Class::AbstractSkull => self.skull_neighbor_changed(pos, state),
                Class::BaseRail => self.rail_neighbor_changed(pos, state, changed, moved),
                Class::Bell => self.bell_neighbor_changed(pos, state),
                Class::BigDripleaf => {
                    if self.has_neighbor_signal(pos) {
                        self.big_dripleaf_reset_tilt(pos, state);
                    }
                }
                Class::Command => {
                    // CommandBlock.setPoweredAndUpdate
                    let signal = self.has_neighbor_signal(pos);
                    if let Some((was_powered, automatic)) =
                        self.level.set_command_block_powered(pos, signal)
                        && signal
                        && !was_powered
                        && !automatic
                        && !b.is_block(state, b.named.chain_command_block)
                    {
                        self.schedule_tick(pos, block, 1);
                    }
                }
                // StructureBlock.neighborChanged: the caller owns the block entity.
                Class::Structure => self.emit(LevelEvent::BlockEvent {
                    pos,
                    state,
                    kind: "structure_block",
                }),
                // TestBlock.neighborChanged: the caller owns the block entity.
                Class::TestBlock => self.emit(LevelEvent::BlockEvent {
                    pos,
                    state,
                    kind: "test_block",
                }),
                Class::CopperBulb => self.copper_bulb_check(pos, state),
                Class::Crafter => self.crafter_neighbor_changed(pos, state),
                Class::Diode => self.diode_neighbor_changed(pos, state),
                Class::Dispenser => self.dispenser_neighbor_changed(pos, state),
                Class::Door => self.door_neighbor_changed(pos, state, changed),
                Class::FenceGate => self.gate_neighbor_changed(pos, state),
                Class::FrostedIce => {
                    if b.block_data(changed).is(Class::FrostedIce)
                        && self.frosted_ice_fewer_neighbours_than(pos, 2)
                    {
                        self.frosted_ice_melt(pos, state);
                    }
                }
                Class::Hopper => self.hopper_check_powered(pos, state),
                Class::Liquid => self.liquid_block_changed(pos, state),
                Class::Note => self.note_neighbor_changed(pos, state),
                Class::PistonBase => self.piston_check_if_extend(pos, state),
                Class::PistonHead => {
                    if self.can_survive(state, pos) {
                        let base = rel(pos, b.facing(state).opposite());
                        self.neighbor_changed_at_oriented(
                            base,
                            changed,
                            orientation.map(|o| o.with_front(b.facing(state).opposite())),
                        );
                    }
                }
                Class::RedstoneLamp => self.lamp_neighbor_changed(pos, state),
                Class::RedstoneTorch => self.torch_neighbor_changed(pos, state),
                Class::RedstoneWire => {
                    // Alternate Current's `onWireUpdated`, at HEAD of `neighborChanged`.
                    if let Some(order) = self.level.alternate_current()
                        && !self.level.is_client_side()
                        && self.ac_on_wire_updated(order, pos, state, orientation)
                    {
                        return;
                    }
                    // RedStoneWireBlock.neighborChanged: a client's wire keeps the power the
                    // server sent (#17535).
                    if self.level.is_client_side()
                        || self.level.redstone_experiments() && changed == b.named.redstone_wire
                    {
                        return;
                    }
                    if self.can_survive(state, pos) {
                        self.wire_update_power(pos, state, orientation, false);
                    } else {
                        self.drop_resources(state, pos);
                        self.remove_block(pos, false);
                    }
                }
                Class::Shelf => self.shelf_neighbor_changed(pos, state),
                Class::Sponge => self.sponge_try_absorb(pos),
                Class::Tnt => self.tnt_check(pos),
                Class::TrapDoor => self.trapdoor_neighbor_changed(pos, state),
                _ => continue,
            }
            let _ = block;
            return;
        }
    }

    /// `BlockState.onPlace`.
    pub fn on_place(&mut self, state: BlockStateId, pos: BlockPos, old: BlockStateId, moved: bool) {
        let b = self.b;
        let block = b.block(state);
        let same = b.block(old) == block;
        let chain = &b.data(state).chain;
        for &class in chain.iter() {
            match class {
                Class::Fire => {
                    self.base_fire_on_place(pos, state, same);
                    let delay = 30 + self.random().next_int_bound(10).unwrap_or(0);
                    self.schedule_tick(pos, block, delay);
                }
                Class::BaseFire => self.base_fire_on_place(pos, state, same),
                Class::DetectorRail | Class::BaseRail => {
                    if !same {
                        let updated = self.rail_update_state(pos, state, moved);
                        if class == Class::DetectorRail {
                            self.detector_rail_check_pressed(pos, updated);
                        }
                    }
                }
                Class::Brushable => {
                    self.schedule_tick(pos, block, 2);
                }
                // 1.21.5 `SoulSandBlock`/`MagmaBlock.onPlace`.
                Class::SoulSand | Class::Magma => {
                    self.schedule_tick(pos, block, 20);
                }
                Class::Composter => {
                    if b.table.int(state, b.props.level) == 7 {
                        self.schedule_tick(pos, block, 20);
                    }
                }
                Class::CopperBulb => {
                    if !same {
                        self.copper_bulb_check(pos, state);
                    }
                }
                Class::CoralFan | Class::CoralPlant | Class::CoralWallFan => {
                    self.coral_try_schedule_die_tick(state, pos)
                }
                Class::Diode => self.diode_update_neighbors_in_front(pos, state),
                Class::FallingBlock => {
                    let delay = if b.data(state).is(Class::DragonEgg) {
                        5
                    } else {
                        2
                    };
                    self.schedule_tick(pos, block, delay);
                }
                Class::Frogspawn => {
                    let delay = self.random().next_int_between(3600, 12000).unwrap_or(3600);
                    self.schedule_tick(pos, block, delay);
                }
                Class::FrostedIce => {
                    let delay = self
                        .random()
                        .next_int_between_inclusive(60, 120)
                        .unwrap_or(60);
                    self.schedule_tick(pos, block, delay);
                }
                Class::Hopper => {
                    if !same {
                        self.hopper_check_powered(pos, state);
                    }
                }
                Class::LightningRod => {
                    if !same
                        && b.table.bool(state, b.props.powered)
                        && !self.ticks.has_block_tick(pos, block)
                    {
                        self.schedule_tick(pos, block, 8);
                    }
                }
                Class::Liquid => self.liquid_block_changed(pos, state),
                Class::PistonBase => {
                    if !same && self.moving_piston(pos).is_none() {
                        self.piston_check_if_extend(pos, state);
                    }
                }
                Class::PotentSulfur => self.potent_sulfur_on_place(pos, state),
                Class::Observer => {
                    if !same
                        && b.table.bool(state, b.props.powered)
                        && !self.ticks.has_block_tick(pos, block)
                    {
                        let next = b.table.set_bool(state, b.props.powered, false);
                        self.set_block(pos, next, 18);
                        self.observer_update_in_front(pos, next);
                    }
                }
                Class::RedstoneTorch => self.torch_notify_neighbors(pos, state),
                Class::RedstoneWire => {
                    // RedStoneWireBlock.updateShape: a client's wire keeps the power the
                    // server sent (#17535).
                    if !same && !self.level.is_client_side() {
                        if let Some(order) = self.level.alternate_current()
                            && !self.level.is_client_side()
                        {
                            self.ac_on_wire_added(order, pos, state);
                        }
                        self.wire_update_power(pos, state, None, true);
                        for direction in [Direction::Up, Direction::Down] {
                            self.update_neighbors_at(rel(pos, direction), block);
                        }
                        self.wire_update_neighbors_of_neighboring_wires(pos);
                    }
                }
                Class::Scaffolding => {
                    self.schedule_tick(pos, block, 1);
                }
                Class::Shelf => self.shelf_on_place(pos, state, old),
                // CarvedPumpkinBlock.onPlace: a pumpkin placed by any means may
                // complete a golem; the caller builds it.
                Class::CarvedPumpkin if !same => self.emit(LevelEvent::BlockEvent {
                    pos,
                    state,
                    kind: "golem",
                }),
                Class::SnifferEgg => {
                    let boosted = b.is_block(self.below_state(pos), b.named.moss_block);
                    if boosted {
                        self.level_event(3009, pos, 0);
                    }
                    self.game_event_state(pos, "minecraft:block_place", state);
                    let delay = if boosted { 12000 } else { 24000 } / 3;
                    let jitter = self.random().next_int_bound(300).unwrap_or(0);
                    self.schedule_tick(pos, block, delay + jitter);
                }
                Class::SculkSensor => {
                    if !same
                        && b.table.int(state, b.props.power) > 0
                        && !self.ticks.has_block_tick(pos, block)
                    {
                        self.set_block(pos, b.table.set_int(state, b.props.power, 0), 18);
                    }
                }
                Class::Sponge => {
                    if !same {
                        self.sponge_try_absorb(pos);
                    }
                }
                Class::WetSponge => {
                    if self.level.dimension() == super::Dimension::Nether {
                        self.set_block_and_update(pos, b.default_of(b.named.sponge));
                        self.level_event(2009, pos, 0);
                        let pitch = (1.0 + self.random().next_float() * 0.2) * 0.7;
                        self.emit(super::LevelEvent::Sound {
                            pos,
                            sound: "minecraft:block.wet_sponge.dries".into(),
                            volume: 1.0,
                            pitch,
                        });
                    }
                }
                Class::Target => {
                    if !same
                        && b.table.int(state, b.props.power) > 0
                        && !self.ticks.has_block_tick(pos, block)
                    {
                        self.set_block(pos, b.table.set_int(state, b.props.power, 0), 18);
                    }
                }
                Class::Tnt => {
                    if !same {
                        self.tnt_check(pos);
                    }
                }
                Class::TripWire => {
                    if !same {
                        self.tripwire_update_source(pos, state);
                    }
                }
                Class::TurtleEgg => {
                    if b.in_set(self.below_state(pos), &b.tags.sand) {
                        self.level_event(2012, pos, 15);
                    }
                }
                _ => continue,
            }
            return;
        }
    }

    /// `BlockState.affectNeighborsAfterRemoval`.
    pub fn affect_neighbors_after_removal(
        &mut self,
        state: BlockStateId,
        pos: BlockPos,
        moved: bool,
    ) {
        let b = self.b;
        let block = b.block(state);
        let chain = &b.data(state).chain;
        for &class in chain.iter() {
            match class {
                Class::AbstractFurnace
                | Class::Barrel
                | Class::BrewingStand
                | Class::Chest
                | Class::ChiseledBookShelf
                | Class::Crafter
                | Class::CreakingHeart
                | Class::DecoratedPot
                | Class::Dispenser
                | Class::Hopper
                | Class::Jukebox
                | Class::ShulkerBox
                | Class::CopperGolemStatue => self.update_neighbour_for_output_signal(pos, block),
                Class::Shelf => {
                    self.update_neighbour_for_output_signal(pos, block);
                    self.shelf_after_powering_down(pos, state);
                }
                Class::BasePressurePlate => {
                    if !moved && self.plate_signal_for_state(state) > 0 {
                        self.plate_update_neighbours(pos, block);
                    }
                }
                Class::BaseRail => {
                    if !moved {
                        if self.rail_shape(state).starts_with("ascending") {
                            self.update_neighbors_at(super::update::above(pos), block);
                        }
                        if !b.data(state).is(Class::Rail) {
                            self.update_neighbors_at(pos, block);
                            self.update_neighbors_at(below(pos), block);
                        }
                    }
                }
                Class::Button | Class::Lever => {
                    if !moved && b.table.bool(state, b.props.powered) {
                        self.attached_update_neighbours(pos, state);
                    }
                }
                Class::LightningRod => {
                    if b.table.bool(state, b.props.powered) {
                        self.lightning_rod_update_neighbors(pos, state);
                    }
                }
                Class::PistonHead => {
                    let base_pos = rel(pos, b.facing(state).opposite());
                    let base = self.state(base_pos);
                    if self.piston_head_fitting_base(state, base) {
                        self.destroy_block(base_pos, true, super::flags::UPDATE_LIMIT);
                    }
                }
                Class::Lectern => {
                    if b.table.bool(state, b.props.powered) {
                        self.lectern_update_below(pos, state);
                    }
                }
                Class::Diode => {
                    if !moved {
                        self.diode_update_neighbors_in_front(pos, state);
                    }
                }
                Class::Observer => {
                    if b.table.bool(state, b.props.powered) && self.ticks.has_block_tick(pos, block)
                    {
                        let off = b.table.set_bool(state, b.props.powered, false);
                        self.observer_update_in_front(pos, off);
                    }
                }
                Class::RedstoneTorch => {
                    if !moved {
                        self.torch_notify_neighbors(pos, state);
                    }
                }
                Class::RedstoneWire => {
                    // RedStoneWireBlock.affectNeighborsAfterRemoval takes a ServerLevel
                    // (#17535): a client's wire keeps the power the server sent.
                    if !moved && !self.level.is_client_side() {
                        for direction in Direction::ALL {
                            self.update_neighbors_at(rel(pos, direction), block);
                        }
                        if let Some(order) = self.level.alternate_current()
                            && !self.level.is_client_side()
                        {
                            self.ac_on_wire_removed(order, pos, state);
                        }
                        self.wire_update_power(pos, state, None, false);
                        self.wire_update_neighbors_of_neighboring_wires(pos);
                    }
                }
                Class::SculkSensor => {
                    if b.table.text(state, b.table_phase_key()) == "active" {
                        self.update_neighbors_at(pos, block);
                        self.update_neighbors_at(below(pos), block);
                    }
                }
                Class::TripWire => {
                    if !moved {
                        let powered = b.table.set_bool(state, b.props.powered, true);
                        self.tripwire_update_source(pos, powered);
                    }
                }
                Class::TripWireHook => {
                    if !moved {
                        self.tripwire_hook_removed(pos, state);
                    }
                }
                _ => continue,
            }
            return;
        }
    }

    /// `BlockState.updateIndirectNeighbourShapes` (only redstone wire overrides it).
    pub fn update_indirect_neighbour_shapes(
        &mut self,
        state: BlockStateId,
        pos: BlockPos,
        flags: i32,
        limit: i32,
    ) {
        if self.b.is_block(state, self.b.named.redstone_wire) {
            self.wire_update_indirect(state, pos, flags, limit);
        }
    }

    /// `ServerPlayerGameMode.destroyBlock`: `playerWillDestroy` then
    /// `removeBlock`. Drops are the caller's (tool-dependent loot). `will_destroy`
    /// is the state a block's own `playerWillDestroy` handed on, when the caller
    /// ran it; the block in the world otherwise.
    pub(crate) fn player_destroy(
        &mut self,
        pos: BlockPos,
        will_destroy: Option<BlockStateId>,
        creative: bool,
        correct_tool: bool,
    ) -> bool {
        let b = self.b;
        let p = b.props;
        let current = self.state(pos);
        if b.is_air(current) {
            return false;
        }
        let state = will_destroy.unwrap_or(current);
        let data = b.data(state);
        // DoorBlock also clears the bottom half when the tool would not drop it.
        if ((creative && data.is(Class::DoublePlant))
            || (data.is(Class::Door) && (creative || !correct_tool)))
            && b.table.text(state, p.half) == "upper"
        {
            let bottom = below(pos);
            let bottom_state = self.state(bottom);
            if b.is_block(bottom_state, b.block(state))
                && b.table.text(bottom_state, p.half) == "lower"
            {
                let replacement = if b.is_water_fluid(b.fluid(bottom_state).kind()) {
                    b.default_of(b.named.water)
                } else {
                    b.air()
                };
                self.set_block(bottom, replacement, 35);
                self.level_event(2001, bottom, bottom_state.0 as i32);
            }
        }
        if creative && data.is(Class::AbstractBed) && b.table.text(state, p.part) == "foot" {
            let head_pos = rel(pos, b.facing(state));
            let head = self.state(head_pos);
            if b.is_block(head, b.block(state)) && b.table.text(head, p.part) == "head" {
                self.set_block(head_pos, b.air(), 35);
                self.level_event(2001, head_pos, head.0 as i32);
            }
        }
        // PistonHeadBlock.playerWillDestroy: in creative, destroy the base piston
        // without drops so removing the head does not drop a piston item.
        if creative && data.is(Class::PistonHead) {
            let base_pos = rel(pos, b.facing(state).opposite());
            let base = self.state(base_pos);
            if self.piston_head_fitting_base(state, base) {
                self.destroy_block(base_pos, false, super::flags::UPDATE_LIMIT);
            }
        }
        // TntBlock.playerWillDestroy: unstable TNT primes unless instabuild.
        if !creative && data.is(Class::Tnt) && b.table.bool(state, p.unstable) {
            self.prime_tnt(pos);
        }
        // BaseFireBlock emits extinguish and suppresses generic destroy particles/sound.
        if data.is(Class::BaseFire) {
            self.level_event(1009, pos, 0);
        } else {
            self.level_event(2001, pos, state.0 as i32);
        }
        // `Block.playerWillDestroy`: `Context.of(player, state)`, so a sculk sensor
        // ignores a broken block in `dampens_vibrations` (wool). The state is the one
        // handed on: a tripwire cut with shears posts the armed string vanilla had.
        self.game_event_state(pos, "minecraft:block_destroy", state);
        let removed = self.remove_block(pos, false);
        // MovingPistonBlock.destroy: a moving piston the player broke takes
        // the extended base behind it with it. setBlock callers keep it.
        if removed && b.is_block(state, b.named.moving_piston) {
            self.destroy_moving_piston_base(pos, state);
        }
        removed
    }
    /// `TurtleEggBlock.playerDestroy` (after the drops): `decreaseEggs` plays the
    /// break and puts back all but one egg of the mined stack. `destroyed` is the
    /// state that was broken.
    pub(crate) fn turtle_egg_destroyed_by_player(
        &mut self,
        pos: BlockPos,
        destroyed: BlockStateId,
    ) {
        let b = self.b;
        if !b.data(destroyed).is(Class::TurtleEgg) {
            return;
        }
        let pitch = 0.9 + self.random().next_float() * 0.2;
        self.sound(
            pos,
            &std::sync::Arc::from("minecraft:entity.turtle.egg_break"),
            0.7,
            pitch,
        );
        let eggs = b.table.int(destroyed, b.props.eggs);
        if eggs > 1 {
            self.set_block(pos, b.table.set_int(destroyed, b.props.eggs, eggs - 1), 2);
            self.game_event(pos, "minecraft:block_destroy");
            self.level_event(2001, pos, destroyed.0 as i32);
        }
    }
    /// `IceBlock.playerDestroy` (after the drops): mined ice turns into water
    /// when it sits over a solid block or a liquid, unless the tool prevents
    /// ice melting (silk touch). In the nether, where water evaporates, the
    /// block stays air.
    pub(crate) fn ice_destroyed_by_player(
        &mut self,
        pos: BlockPos,
        destroyed: BlockStateId,
        prevents_melting: bool,
    ) {
        let b = self.b;
        if !b.data(destroyed).is(Class::Ice)
            || prevents_melting
            || self.level.dimension() == super::Dimension::Nether
        {
            return;
        }
        let below = self.below_state(pos);
        if b.in_set(below, &b.tags.blocks_motion) || b.liquid(below) {
            let water = b.default_of(b.named.water);
            self.set_block_and_update(pos, water);
        }
    }
    /// `entityInside` for entity-sensing blocks.
    pub(crate) fn entity_inside(&mut self, pos: BlockPos) {
        let b = self.b;
        let state = self.state(pos);
        let data = b.data(state);
        if data.is(Class::BasePressurePlate) {
            let signal = self.plate_signal_for_state(state);
            if signal == 0 {
                self.plate_check_pressed(pos, state, signal);
            }
        } else if data.is(Class::DetectorRail) {
            if !b.table.bool(state, b.props.powered) {
                self.detector_rail_check_pressed(pos, state);
            }
        } else if data.is(Class::Button) {
            // ButtonBlock.entityInside: a wooden button an arrow is inside.
            if data.set_type.as_ref().is_some_and(|s| s.arrows)
                && !b.table.bool(state, b.props.powered)
            {
                self.button_check_pressed(pos, state);
            }
        } else if data.is(Class::TripWire)
            && !b.table.bool(state, b.props.powered)
            && !self.ticks.has_block_tick(pos, b.block(state))
        {
            self.tripwire_check_pressed(pos);
        }
    }

    /// `LilyPadBlock.entityInside` for a boat: the lily pad at `pos` is
    /// destroyed with its drops (`Level.destroyBlock(pos, true, entity)`).
    pub(crate) fn boat_inside(&mut self, pos: BlockPos) {
        let b = self.b;
        let state = self.state(pos);
        if b.data(state).is(Class::LilyPad) {
            self.destroy_block(pos, true, super::flags::UPDATE_LIMIT);
        }
    }

    // ---- misc helpers ----

    /// `BaseFireBlock.onPlace`: a fire inside an empty obsidian frame (in the
    /// overworld or the nether) lights it, otherwise one that cannot survive
    /// goes out.
    fn base_fire_on_place(&mut self, pos: BlockPos, state: BlockStateId, same: bool) {
        if same {
            return;
        }
        if matches!(
            self.level.dimension(),
            super::Dimension::Overworld | super::Dimension::Nether
        ) && let Some(shape) = self.find_empty_portal_shape(pos, true)
        {
            self.create_portal_blocks(&shape);
            return;
        }
        if !self.can_survive(state, pos) {
            self.remove_block(pos, false);
        }
    }
    /// `SpongeBlock.tryAbsorbWater`.
    pub(crate) fn sponge_try_absorb(&mut self, start: BlockPos) {
        if self.sponge_remove_water(start) {
            let b = self.b;
            self.set_block(start, b.default_of(b.named.wet_sponge), 2);
            self.level.observe_sponge_absorb(start);
            self.emit(super::LevelEvent::Sound {
                pos: start,
                sound: "minecraft:block.sponge.absorb".into(),
                volume: 1.0,
                pitch: 1.0,
            });
        }
    }
    fn sponge_remove_water(&mut self, start: BlockPos) -> bool {
        use std::collections::{HashSet, VecDeque};
        let b = self.b;
        let mut queue = VecDeque::from([(start, 0)]);
        let mut visited = HashSet::new();
        let mut count = 0;
        while let Some((pos, depth)) = queue.pop_front() {
            if !visited.insert(pos) {
                continue;
            }
            let accept = if pos == start {
                true
            } else {
                let state = self.state(pos);
                if !b.is_water_fluid(self.fluid_at(pos).kind()) {
                    false
                } else if self.pickup_block(pos, state, false) {
                    true
                } else {
                    if b.instance_of(state, Class::Liquid) {
                        self.set_block_and_update(pos, b.air());
                    } else {
                        let n = b.named;
                        let block = b.block(state);
                        if block != n.kelp
                            && block != n.kelp_plant
                            && block != n.seagrass
                            && block != n.tall_seagrass
                        {
                            continue;
                        }
                        self.drop_resources(state, pos);
                        self.set_block_and_update(pos, b.air());
                    }
                    true
                }
            };
            if !accept {
                continue;
            }
            count += 1;
            if count >= 65 {
                return count > 1;
            }
            if depth < 6 {
                for direction in Direction::ALL {
                    queue.push_back((rel(pos, direction), depth + 1));
                }
            }
        }
        count > 1
    }
    fn frosted_ice_fewer_neighbours_than(&self, pos: BlockPos, limit: i32) -> bool {
        let mut count = 0;
        for direction in Direction::ALL {
            if self
                .b
                .data(self.rel_state(pos, direction))
                .is(Class::FrostedIce)
            {
                count += 1;
                if count >= limit {
                    return false;
                }
            }
        }
        true
    }
    /// `FrostedIceBlock.melt` → `IceBlock.melt`.
    pub(crate) fn frosted_ice_melt(&mut self, pos: BlockPos, state: BlockStateId) {
        self.ice_melt(pos, state);
    }
    /// `IceBlock.melt`.
    pub(crate) fn ice_melt(&mut self, pos: BlockPos, state: BlockStateId) {
        let b = self.b;
        let target = if self.level.dimension() == super::Dimension::Nether {
            b.air()
        } else {
            b.default_of(b.named.water)
        };
        if !self.level.allow_block_fade(pos, state, target) {
            return;
        }
        if self.level.dimension() == super::Dimension::Nether {
            self.remove_block(pos, false);
        } else {
            self.set_block_and_update(pos, target);
            self.neighbor_changed_at(pos, b.named.water);
            self.game_event_state(pos, "minecraft:block_destroy", state);
        }
    }
    /// `BigDripleafBlock.entityInside` on a server level: an entity standing on
    /// a flat leaf (`canEntityTilt`: on the ground, its feet above the leaf's
    /// lowest top, 11/16, less 4/16: 0.6875) tilts it UNSTABLE unless the leaf
    /// is powered; `setTiltAndScheduleTick` with no sound (UNSTABLE causes no
    /// vibration) and the next state in 10 ticks.
    pub(crate) fn big_dripleaf_entity_inside(
        &mut self,
        pos: BlockPos,
        on_ground: bool,
        feet_y: f64,
    ) {
        let b = self.b;
        let state = self.state(pos);
        if !b.data(state).is(Class::BigDripleaf)
            || b.table.text(state, b.props.tilt) != "none"
            || !(on_ground && feet_y > f64::from(pos.y) + f64::from(0.6875_f32))
            || self.has_neighbor_signal(pos)
        {
            return;
        }
        self.set_block(pos, b.table.set_text(state, b.props.tilt, "unstable"), 2);
        self.schedule_tick(pos, b.block(state), 10);
    }
    /// `BigDripleafBlock.onProjectileHit`: FULL immediately, even while
    /// powered; setTiltAndScheduleTick plays the down sound and resets in 100.
    pub(crate) fn big_dripleaf_projectile_hit(&mut self, pos: BlockPos) -> bool {
        let b = self.b;
        let state = self.state(pos);
        if !b.data(state).is(Class::BigDripleaf) {
            return false;
        }
        let next = b.table.set_text(state, b.props.tilt, "full");
        self.set_block(pos, next, 2);
        if state != next {
            self.game_event(pos, "minecraft:block_change");
        }
        let pitch = self.random().next_float() * 0.4 + 0.8;
        self.emit(LevelEvent::Sound {
            pos,
            sound: "minecraft:block.big_dripleaf.tilt_down".into(),
            volume: 1.0,
            pitch,
        });
        self.schedule_tick(pos, b.block(state), 100);
        true
    }
    /// `BigDripleafBlock.resetTilt`.
    pub(crate) fn big_dripleaf_reset_tilt(&mut self, pos: BlockPos, state: BlockStateId) {
        let b = self.b;
        let next = b.table.set_text(state, b.props.tilt, "none");
        self.set_block(pos, next, 2);
        if b.table.text(state, b.props.tilt) != "none" {
            // setTilt: NONE causes a vibration when the tilt changes.
            self.game_event(pos, "minecraft:block_change");
            let pitch = self.random().next_float() * 0.4 + 0.8;
            self.emit(super::LevelEvent::Sound {
                pos,
                sound: "minecraft:block.big_dripleaf.tilt_up".into(),
                volume: 1.0,
                pitch,
            });
        }
    }
}

impl super::Behaviours {
    pub(crate) fn table_phase_key(&self) -> super::states::PropKey {
        self.props.sculk_sensor_phase
    }
}

#[cfg(test)]
mod regression_tests {
    use crate::chunk::BlockState;
    use crate::level::{
        Behaviours, EntityQuery, LevelAccess, LevelEvent, Ticks, data, states::BlockId,
    };
    use crate::registry::{BlockRegistry, BlockStateId};
    use horizon_core::geometry::{Aabb, Vec3};
    use horizon_core::position::BlockPos;
    use horizon_core::random::LegacyRandom;
    use std::{cell::RefCell, collections::HashMap, path::PathBuf, sync::OnceLock};

    struct Fixture {
        registry: BlockRegistry,
        behaviours: Behaviours,
    }

    fn fixture() -> Option<&'static Fixture> {
        static FIXTURE: OnceLock<Option<Fixture>> = OnceLock::new();
        FIXTURE
            .get_or_init(|| {
                let root = std::env::var_os("HORIZON_RESOURCES")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| {
                        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                            .join("../../.local/horizon-client")
                            .join(horizon_core::VANILLA_VERSION)
                    });
                if !root.join("block-behaviours.json").exists() {
                    eprintln!("skipping level tests: no resources at {}", root.display());
                    return None;
                }
                let registry = data::load_registry(&root).expect("registry");
                let behaviours = Behaviours::load(&registry, &root).expect("behaviours");
                Some(Fixture {
                    registry,
                    behaviours,
                })
            })
            .as_ref()
    }

    struct TestLevel {
        blocks: HashMap<BlockPos, BlockStateId>,
        air: BlockStateId,
        random: LegacyRandom,
        client_side: bool,
        events: Vec<LevelEvent>,
        neighbors: RefCell<Vec<BlockPos>>,
        entity_boxes: Vec<Aabb>,
    }

    impl TestLevel {
        fn new(b: &Behaviours) -> Self {
            Self {
                blocks: HashMap::new(),
                air: b.air(),
                random: LegacyRandom::new(42),
                client_side: false,
                events: Vec::new(),
                neighbors: RefCell::new(Vec::new()),
                entity_boxes: Vec::new(),
            }
        }
        fn id(&self, f: &Fixture, name: &str, props: &[(&str, &str)]) -> BlockStateId {
            let state = BlockState {
                name: format!("minecraft:{name}"),
                properties: props
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            };
            f.registry
                .resolve(&state)
                .unwrap_or_else(|_| panic!("unknown state {name} {props:?}"))
        }
        fn put(&mut self, pos: BlockPos, state: BlockStateId) {
            self.blocks.insert(pos, state);
        }
        fn prop(&self, f: &Fixture, pos: BlockPos, key: &str) -> String {
            f.registry
                .state(self.block_state(pos))
                .unwrap()
                .properties
                .get(key)
                .cloned()
                .unwrap_or_default()
        }
    }

    impl LevelAccess for TestLevel {
        fn block_state(&self, pos: BlockPos) -> BlockStateId {
            self.blocks.get(&pos).copied().unwrap_or(self.air)
        }
        fn set_raw(&mut self, pos: BlockPos, state: BlockStateId) -> Option<BlockStateId> {
            Some(self.blocks.insert(pos, state).unwrap_or(self.air))
        }
        fn is_loaded(&self, _pos: BlockPos) -> bool {
            true
        }
        fn random(&mut self) -> &mut LegacyRandom {
            &mut self.random
        }
        fn game_time(&self) -> i64 {
            0
        }
        fn is_client_side(&self) -> bool {
            self.client_side
        }
        fn observe_neighbor_changed(
            &self,
            pos: BlockPos,
            _state: BlockStateId,
            _changed: BlockId,
            _moved: bool,
        ) {
            self.neighbors.borrow_mut().push(pos);
        }
        fn count_entities(&self, area: Aabb, _query: EntityQuery) -> usize {
            self.entity_boxes
                .iter()
                .filter(|b| area.intersects(**b))
                .count()
        }
        fn emit(&mut self, event: LevelEvent) {
            self.events.push(event);
        }
    }

    /// RedStoneWireBlock.neighborChanged works out the wire's power only when
    /// `!level.isClientSide()`: a client's wire keeps the power the server sent.
    #[test]
    fn a_client_wire_keeps_the_servers_power_when_a_neighbour_changes() {
        let Some(f) = fixture() else { return };
        for client in [true, false] {
            let mut level = TestLevel::new(&f.behaviours);
            level.client_side = client;
            let pos = BlockPos::new(0, 1, 0);
            let stone = level.id(f, "stone", &[]);
            let wire = level.id(f, "redstone_wire", &[("power", "15")]);
            let air = level.id(f, "air", &[]);
            level.put(pos.offset(0, -1, 0), stone);
            level.put(pos, wire);
            let mut ticks = Ticks::new(0);
            f.behaviours.handle_neighbor_changed(
                &mut level,
                &mut ticks,
                pos,
                f.behaviours.block(air),
            );
            let expected = if client { "15" } else { "0" };
            assert_eq!(level.prop(f, pos, "power"), expected, "client={client}");
        }
    }

    /// RedStoneWireBlock.affectNeighborsAfterRemoval takes a `ServerLevel`: only
    /// a server's removed wire works out its neighbours' power and notifies them.
    #[test]
    fn a_client_wire_removed_leaves_its_neighbours_alone() {
        let Some(f) = fixture() else { return };
        let b = &f.behaviours;
        let setup = TestLevel::new(b);
        let stone = setup.id(f, "stone", &[]);
        let removed = setup.id(f, "redstone_wire", &[("power", "15")]);
        let beside = setup.id(f, "redstone_wire", &[("power", "14")]);
        let (gone, kept) = (BlockPos::new(0, 1, 0), BlockPos::new(1, 1, 0));
        for client in [true, false] {
            let mut level = TestLevel::new(b);
            level.client_side = client;
            for pos in [gone, kept] {
                level.put(pos.offset(0, -1, 0), stone);
            }
            level.put(kept, beside);
            let mut ticks = Ticks::new(0);
            b.sim(&mut level, &mut ticks)
                .affect_neighbors_after_removal(removed, gone, false);
            let power = b.table.int(level.block_state(kept), b.props.power);
            let heard = level.neighbors.borrow().len();
            if client {
                assert_eq!(power, 14, "a client's wire keeps the server's power");
                assert_eq!(heard, 0, "a client's removed wire notifies nothing");
            } else {
                assert_eq!(power, 0, "the server works the power out again");
                assert!(heard > 0);
            }
        }
    }

    /// Block.playerWillDestroy posts BLOCK_DESTROY with the broken state, so a
    /// sculk sensor ignores wool. A block's own `playerWillDestroy` may hand on
    /// a state other than the block now in the world (sheared tripwire).
    #[test]
    fn player_destroy_reports_the_handed_on_state() {
        let Some(f) = fixture() else { return };
        let mut level = TestLevel::new(&f.behaviours);
        let mut ticks = Ticks::new(0);
        let wool = level.id(f, "white_wool", &[]);
        let pos = BlockPos::new(0, 1, 0);
        level.put(pos, wool);
        assert!(
            f.behaviours
                .player_destroy_block(&mut level, &mut ticks, pos, false, true,)
        );
        assert!(level.events.iter().any(|e| matches!(
            e,
            LevelEvent::GameEvent { event: "minecraft:block_destroy", state: Some(s), .. }
                if *s == wool
        )));

        let armed = level.id(f, "tripwire", &[]);
        let disarmed = level.id(f, "tripwire", &[("disarmed", "true")]);
        assert_ne!(armed, disarmed);
        let wire_pos = BlockPos::new(1, 1, 0);
        level.put(wire_pos, disarmed);
        level.events.clear();
        assert!(
            f.behaviours
                .player_destroy_block_as(&mut level, &mut ticks, wire_pos, armed, false, true,)
        );
        let destroyed: Vec<_> = level
            .events
            .iter()
            .filter_map(|e| match e {
                LevelEvent::GameEvent {
                    event: "minecraft:block_destroy",
                    state,
                    ..
                } => Some(*state),
                _ => None,
            })
            .collect();
        assert_eq!(destroyed, [Some(armed)]);
        assert!(level.events.iter().any(|e| matches!(
            e,
            LevelEvent::LevelEvent { id: 2001, pos: at, data, .. }
                if *at == wire_pos && *data == armed.0 as i32
        )));
    }

    /// TripWireBlock.checkPressed queries the wire shape's bounds: attached
    /// `column(16, 1, 2.5)`, not-attached `column(16, 0, 8)`.
    #[test]
    fn a_tripwire_is_pressed_by_an_entity_reaching_into_its_shape_bounds() {
        let Some(f) = fixture() else { return };
        let cases: [(bool, f64, f64, bool, &str); 6] = [
            (
                false,
                -8.0 / 16.0,
                0.5 / 16.0,
                true,
                "not-attached bottom strip",
            ),
            (false, -16.0 / 16.0, -4.0 / 16.0, false, "entirely below y"),
            (false, 9.0 / 16.0, 16.0 / 16.0, false, "above the 8/16 top"),
            (true, -8.0 / 16.0, 0.5 / 16.0, false, "attached below 1/16"),
            (true, -8.0 / 16.0, 1.5 / 16.0, true, "attached past 1/16"),
            (true, 3.0 / 16.0, 8.0 / 16.0, false, "attached above 2.5/16"),
        ];
        for (attached, min_y, max_y, pressed, what) in cases {
            let mut level = TestLevel::new(&f.behaviours);
            let pos = BlockPos::new(0, 5, 0);
            let wire = if attached {
                level.id(f, "tripwire", &[("attached", "true")])
            } else {
                level.id(f, "tripwire", &[])
            };
            level.put(pos, wire);
            level.entity_boxes.push(Aabb::new(
                Vec3::new(0.25, 5.0 + min_y, 0.25),
                Vec3::new(0.75, 5.0 + max_y, 0.75),
            ));
            let mut ticks = Ticks::new(0);
            f.behaviours
                .sim(&mut level, &mut ticks)
                .tripwire_check_pressed(pos);
            assert_eq!(
                level.prop(f, pos, "powered"),
                if pressed { "true" } else { "false" },
                "{what}"
            );
        }
    }
}
