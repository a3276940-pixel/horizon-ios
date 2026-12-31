//! Carpet's `fastRedstoneDust`: theosib's redstone wire turbo (`RedstoneWireTurbo`).
//!
//! A port of `carpet.helpers.RedstoneWireTurbo` from Carpet 1.4.169
//! (<https://github.com/gnembon/fabric-carpet>), MIT licence, by theosib with
//! gnembon and Space Walker. Wire power is recomputed in a breadth-first walk
//! over the connected wires, radiating outwards in layers from the wire that
//! received an update; the non-wire neighbours get their neighbour updates from
//! the walk itself instead of from vanilla's `notifyNeighborsOfStateChange`.
//!
//! The Java object graph is an arena of [`Node`]s addressed by index. The walk
//! can be re-entered: a neighbour update sent to a non-wire block can reach
//! another wire, which calls back into `updatePowerStrength`. The in-progress
//! state therefore lives in [`State`] on the level's `Ticks` (the node cache and
//! the current walk layer stay visible to the re-entrant call), and every step
//! re-reads it: no borrow of it is held across a call into the level.
//!
//! As in Carpet 1.4.169's `RedstoneWireBlock_fastMixin`, the `source` position
//! passed to `updateSurroundingRedstone` is always `None`; the original class's
//! `source` bookkeeping is omitted.
use super::*;
use crate::level::flags;
use crate::level::update::UPDATE_SHAPE_ORDER;
use std::collections::HashMap;

const NONE: u32 = u32::MAX;

/// Heading indices (`North`, `East`, `South`, `West`).
const NORTH: usize = 0;
const EAST: usize = 1;
const SOUTH: usize = 2;
const WEST: usize = 3;

/// `computeAllNeighbors` offsets: the six immediate neighbours in
/// west, east, down, up, north, south order, then the distinct
/// neighbours-of-neighbours.
const NEIGHBOR_OFFSETS: [(i32, i32, i32); 24] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
    (-2, 0, 0),
    (-1, -1, 0),
    (-1, 1, 0),
    (-1, 0, -1),
    (-1, 0, 1),
    (2, 0, 0),
    (1, -1, 0),
    (1, 1, 0),
    (1, 0, -1),
    (1, 0, 1),
    (0, -2, 0),
    (0, -1, -1),
    (0, -1, 1),
    (0, 2, 0),
    (0, 1, -1),
    (0, 1, 1),
    (0, 0, -2),
    (0, 0, 2),
];

/// `update_redstone`: which of the 24 neighbours get an update when they hold
/// redstone wire. Wire only updates wire at the six positions it directly
/// connects to; any other block always gets an update.
const UPDATE_REDSTONE: [bool; 24] = [
    true, true, false, false, true, true, // 0 to 5
    false, true, true, false, false, false, // 6 to 11
    true, true, false, false, false, true, // 12 to 17
    true, false, true, true, false, false, // 18 to 23
];

/// `reordering` (`forward_is_north`, `forward_is_east`, `forward_is_south`,
/// `forward_is_west`), indexed by heading, copied verbatim.
const REORDERING: [[usize; 24]; 4] = [
    [
        2, 3, 16, 19, 0, 4, 1, 5, 7, 8, 17, 20, 12, 13, 18, 21, 6, 9, 22, 14, 11, 10, 23, 15,
    ],
    [
        2, 3, 16, 19, 4, 1, 5, 0, 17, 20, 12, 13, 18, 21, 7, 8, 22, 14, 11, 15, 23, 9, 6, 10,
    ],
    [
        2, 3, 16, 19, 1, 5, 0, 4, 12, 13, 18, 21, 7, 8, 17, 20, 11, 15, 23, 10, 6, 14, 22, 9,
    ],
    [
        2, 3, 16, 19, 5, 0, 4, 1, 18, 21, 7, 8, 17, 20, 12, 13, 23, 10, 6, 9, 22, 15, 11, 14,
    ],
];

/// Oriented indices of the four horizontal neighbours, and of the positions
/// above (and below) them: after orientation `4..=7` are always the cardinal
/// neighbours and `8..=15` the four cells below and four above those.
const RS_NEIGHBORS: [usize; 4] = [4, 5, 6, 7];
const RS_NEIGHBORS_UP: [usize; 4] = [9, 11, 13, 15];
const RS_NEIGHBORS_DN: [usize; 4] = [8, 10, 12, 14];

#[derive(Clone, Copy, PartialEq, Eq)]
enum NodeType {
    Unknown,
    Redstone,
    Other,
}

/// `UpdateNode`: a block position reached by the walk, its cached state and
/// the oriented links to its 24 neighbours.
struct Node {
    /// `currentState`; `None` only while `identify_node` re-types it.
    state: Option<BlockStateId>,
    /// `neighbor_nodes`, oriented; `None` until `find_neighbors` expands it.
    neighbors: Option<[u32; 24]>,
    pos: BlockPos,
    kind: NodeType,
    /// Highest layer this node is scheduled in.
    layer: i32,
    visited: bool,
    xbias: i32,
    zbias: i32,
}

impl Node {
    fn new(pos: BlockPos) -> Self {
        Self {
            state: None,
            neighbors: None,
            pos,
            kind: NodeType::Unknown,
            layer: 0,
            visited: false,
            xbias: 0,
            zbias: 0,
        }
    }
}

/// `RedstoneWireTurbo`'s per-level buffers: the node arena and cache, the three
/// layer queues (`updateQueue0`..`2`) and the walk layer being processed.
pub(crate) struct State {
    nodes: Vec<Node>,
    node_cache: HashMap<BlockPos, u32>,
    update_queue: [Vec<u32>; 3],
    current_walk_layer: i32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            node_cache: HashMap::new(),
            update_queue: [Vec::new(), Vec::new(), Vec::new()],
            current_walk_layer: 0,
        }
    }
}

impl State {
    fn alloc(&mut self, pos: BlockPos) -> u32 {
        let id = self.nodes.len() as u32;
        self.nodes.push(Node::new(pos));
        id
    }
    /// `shiftQueue`: clear the processed layer and rotate the three queues
    /// (`updateQueue0 <- updateQueue1`, `updateQueue1 <- updateQueue2`).
    fn shift_queue(&mut self) {
        self.update_queue[0].clear();
        self.update_queue.swap(0, 1);
        self.update_queue.swap(1, 2);
    }
}

impl<L: LevelAccess + ?Sized> Sim<'_, L> {
    fn turbo_is_wire(&self, state: BlockStateId) -> bool {
        self.b.is_block(state, self.b.named.redstone_wire)
    }
    fn turbo_node_state(&self, id: u32) -> BlockStateId {
        if id == NONE {
            return self.b.air();
        }
        match self.ticks.wire_turbo.nodes[id as usize].state {
            Some(state) => state,
            None => self.b.air(),
        }
    }
    fn turbo_node_visited(&self, id: u32) -> bool {
        id != NONE && self.ticks.wire_turbo.nodes[id as usize].visited
    }

    /// `identifyNode`: cache the node's current state, and pop redstone wire
    /// that can no longer stand.
    fn turbo_identify_node(&mut self, id: u32) {
        let pos = self.ticks.wire_turbo.nodes[id as usize].pos;
        let state = self.state(pos);
        self.ticks.wire_turbo.nodes[id as usize].state = Some(state);
        if !self.turbo_is_wire(state) {
            self.ticks.wire_turbo.nodes[id as usize].kind = NodeType::Other;
            return;
        }
        // RedstoneWireBlock.neighborChanged pops a wire whose support is gone;
        // with the turbo that update reaches the wire through the walk.
        if !self.can_survive(state, pos) {
            self.drop_resources(state, pos);
            self.remove_block(pos, false);
            self.ticks.wire_turbo.nodes[id as usize].kind = NodeType::Other;
            return;
        }
        self.ticks.wire_turbo.nodes[id as usize].kind = NodeType::Redstone;
    }

    /// `computeHeading`: the cardinal direction of information flow from how
    /// the visited neighbours moved the center (`rx`/`rz` in -1..=1).
    fn turbo_compute_heading(&mut self, rx: i32, rz: i32) -> usize {
        let code = (rx + 1) + 3 * (rz + 1);
        match code {
            // Both -1 (northwest): randomly choose between north and west.
            0 => {
                let j = self.random().next_int_between(0, 1).unwrap_or(0);
                if j == 0 { NORTH } else { WEST }
            }
            1 => NORTH,
            2 => {
                let j = self.random().next_int_between(0, 1).unwrap_or(0);
                if j == 0 { NORTH } else { EAST }
            }
            3 => WEST,
            // Completely ambiguous: choose randomly among the four.
            4 => self.random().next_int_bound(4).unwrap_or(0) as usize,
            5 => EAST,
            6 => {
                let j = self.random().next_int_between(0, 1).unwrap_or(0);
                if j == 0 { SOUTH } else { WEST }
            }
            7 => SOUTH,
            8 => {
                let j = self.random().next_int_between(0, 1).unwrap_or(0);
                if j == 0 { SOUTH } else { EAST }
            }
            _ => self.random().next_int_bound(4).unwrap_or(0) as usize,
        }
    }

    /// `findNeighbors`: create or look up all 24 neighbours, choose the heading
    /// from the visited ones and orient the node's neighbour array.
    fn turbo_find_neighbors(&mut self, id: u32) {
        let pos = self.ticks.wire_turbo.nodes[id as usize].pos;
        // Java allocates `upd1.neighbor_nodes` before identifying a neighbour, so
        // a re-entrant update sees the node already expanded (all entries empty).
        self.ticks.wire_turbo.nodes[id as usize].neighbors = Some([NONE; 24]);
        let mut neighbor_nodes = [NONE; 24];
        for i in 0..24 {
            let (dx, dy, dz) = NEIGHBOR_OFFSETS[i];
            let pos2 = pos.offset(dx, dy, dz);
            let cached = self.ticks.wire_turbo.node_cache.get(&pos2).copied();
            let upd2 = match cached {
                Some(node) => node,
                None => {
                    let node = self.ticks.wire_turbo.alloc(pos2);
                    self.ticks.wire_turbo.node_cache.insert(pos2, node);
                    self.turbo_identify_node(node);
                    node
                }
            };
            // Wire only includes the six positions it directly connects to;
            // every other block is always included.
            let is_wire = self.ticks.wire_turbo.nodes[upd2 as usize].kind == NodeType::Redstone;
            if UPDATE_REDSTONE[i] || !is_wire {
                neighbor_nodes[i] = upd2;
            }
        }
        let from_west = self.turbo_node_visited(neighbor_nodes[0])
            || self.turbo_node_visited(neighbor_nodes[7])
            || self.turbo_node_visited(neighbor_nodes[8]);
        let from_east = self.turbo_node_visited(neighbor_nodes[1])
            || self.turbo_node_visited(neighbor_nodes[12])
            || self.turbo_node_visited(neighbor_nodes[13]);
        let from_north = self.turbo_node_visited(neighbor_nodes[4])
            || self.turbo_node_visited(neighbor_nodes[17])
            || self.turbo_node_visited(neighbor_nodes[20]);
        let from_south = self.turbo_node_visited(neighbor_nodes[5])
            || self.turbo_node_visited(neighbor_nodes[18])
            || self.turbo_node_visited(neighbor_nodes[21]);
        let mut cx = 0;
        let mut cz = 0;
        if from_west {
            cx += 1;
        }
        if from_east {
            cx -= 1;
        }
        if from_north {
            cz += 1;
        }
        if from_south {
            cz -= 1;
        }
        let xbias = self.ticks.wire_turbo.nodes[id as usize].xbias;
        let zbias = self.ticks.wire_turbo.nodes[id as usize].zbias;
        let heading = if cx == 0 && cz == 0 {
            // No clear direction: inherit the heading from ancestor nodes and
            // propagate that bias down to the descendants.
            let heading = self.turbo_compute_heading(xbias, zbias);
            for &nn in &neighbor_nodes {
                if nn != NONE {
                    let n = &mut self.ticks.wire_turbo.nodes[nn as usize];
                    n.xbias = xbias;
                    n.zbias = zbias;
                }
            }
            heading
        } else {
            if cx != 0 && cz != 0 {
                // Somewhat ambiguous: disambiguate using ancestor nodes.
                if xbias != 0 {
                    cz = 0;
                }
                if zbias != 0 {
                    cx = 0;
                }
            }
            let heading = self.turbo_compute_heading(cx, cz);
            for &nn in &neighbor_nodes {
                if nn != NONE {
                    let n = &mut self.ticks.wire_turbo.nodes[nn as usize];
                    n.xbias = cx;
                    n.zbias = cz;
                }
            }
            heading
        };
        let re = &REORDERING[heading];
        let mut oriented = [NONE; 24];
        for i in 0..24 {
            oriented[i] = neighbor_nodes[re[i]];
        }
        self.ticks.wire_turbo.nodes[id as usize].neighbors = Some(oriented);
    }

    /// `propagateChanges`: schedule the node's neighbours one layer later, and
    /// the four above/below positions also two layers later.
    fn turbo_propagate_changes(&mut self, id: u32, layer: i32) {
        if self.ticks.wire_turbo.nodes[id as usize].neighbors.is_none() {
            self.turbo_find_neighbors(id);
        }
        let Some(neighbors) = self.ticks.wire_turbo.nodes[id as usize].neighbors else {
            return;
        };
        let layer1 = layer + 1;
        for &upd2 in &neighbors {
            if upd2 != NONE && layer1 > self.ticks.wire_turbo.nodes[upd2 as usize].layer {
                {
                    let n = &mut self.ticks.wire_turbo.nodes[upd2 as usize];
                    n.layer = layer1;
                }
                self.ticks.wire_turbo.update_queue[1].push(upd2);
            }
        }
        let layer2 = layer + 2;
        for &upd2 in &neighbors[..4] {
            if upd2 != NONE && layer2 > self.ticks.wire_turbo.nodes[upd2 as usize].layer {
                {
                    let n = &mut self.ticks.wire_turbo.nodes[upd2 as usize];
                    n.layer = layer2;
                }
                self.ticks.wire_turbo.update_queue[2].push(upd2);
            }
        }
    }

    /// `updateNode`: mark the wire visited and recompute it.
    fn turbo_update_node(&mut self, id: u32, layer: i32) {
        self.ticks.wire_turbo.nodes[id as usize].visited = true;
        let old_state = self.turbo_node_state(id);
        let new_state = self.turbo_calculate_current_changes(id);
        if new_state != old_state {
            self.ticks.wire_turbo.nodes[id as usize].state = Some(new_state);
            self.turbo_propagate_changes(id, layer);
        }
    }

    /// `getMaxCurrentStrength`: a redstone wire neighbour's cached power.
    fn turbo_max_current_strength(&self, id: u32, strength: i32) -> i32 {
        if id == NONE {
            return strength;
        }
        let n = &self.ticks.wire_turbo.nodes[id as usize];
        if n.kind != NodeType::Redstone {
            return strength;
        }
        let Some(state) = n.state else {
            return strength;
        };
        let power = self.b.table.int(state, self.b.props.power);
        power.max(strength)
    }

    /// `calculateCurrentChanges`: the wire's new power from its cached
    /// neighbours (and the non-wire block signal), written to the world with
    /// the same direct write and explicit shape updates as Carpet.
    fn turbo_calculate_current_changes(&mut self, id: u32) -> BlockStateId {
        let state = self.turbo_node_state(id);
        let i = self.b.table.int(state, self.b.props.power);
        let pos = self.ticks.wire_turbo.nodes[id as usize].pos;
        // Java's `j = getMaxCurrentStrength(upd, 0)` is overwritten by `j = l - 1`.
        let mut l = 0;
        let k = self.wire_block_signal(pos);
        // `k` is the strongest adjacent non-wire block signal; at 15 the wire
        // is full and no neighbour can change that.
        if k < 15 {
            if self.ticks.wire_turbo.nodes[id as usize].neighbors.is_none() {
                self.turbo_find_neighbors(id);
            }
            let neighbors = self.ticks.wire_turbo.nodes[id as usize]
                .neighbors
                .expect("find_neighbors expands the node");
            // Regardless of orientation, the position directly above is index 1.
            let center_up = neighbors[1];
            let (center_up_state, center_up_pos) = if center_up == NONE {
                (self.b.air(), above(pos))
            } else {
                (
                    self.turbo_node_state(center_up),
                    self.ticks.wire_turbo.nodes[center_up as usize].pos,
                )
            };
            let center_up_is_cube = self.is_redstone_conductor(center_up_state, center_up_pos);
            for m in 0..4 {
                let neighbor = neighbors[RS_NEIGHBORS[m]];
                l = self.turbo_max_current_strength(neighbor, l);
                let neighbor_state = self.turbo_node_state(neighbor);
                let neighbor_pos = self.ticks.wire_turbo.nodes[neighbor as usize].pos;
                let neighbor_is_cube = self.is_redstone_conductor(neighbor_state, neighbor_pos);
                if !neighbor_is_cube {
                    let neighbor_down = neighbors[RS_NEIGHBORS_DN[m]];
                    l = self.turbo_max_current_strength(neighbor_down, l);
                } else if !center_up_is_cube {
                    let neighbor_up = neighbors[RS_NEIGHBORS_UP[m]];
                    l = self.turbo_max_current_strength(neighbor_up, l);
                }
            }
        }
        let j = k.max(l - 1);
        let mut state = state;
        if i != j {
            state = self.b.table.set_int(state, self.b.props.power, j);
            // setBlock(UPDATE_KNOWN_SHAPE | UPDATE_CLIENTS), then the shape
            // updates Carpet emits itself instead of letting the level stack them.
            if self.turbo_is_wire(self.state(pos)) && self.turbo_set_wire_state(pos, state) {
                self.turbo_update_neighbor_shapes(pos, state);
            }
        }
        state
    }

    /// `Level.setBlock(pos, state, UPDATE_KNOWN_SHAPE | UPDATE_CLIENTS)` for a
    /// wire power change: the section is written directly (no placement hooks)
    /// and the caller sends `updateNeighborShapes`.
    fn turbo_set_wire_state(&mut self, pos: BlockPos, state: BlockStateId) -> bool {
        if pos.y < self.level.min_y() || pos.y >= self.level.max_y() {
            return false;
        }
        let Some(previous) = self.level.set_raw(pos, state) else {
            return false;
        };
        if previous == state {
            return false;
        }
        self.level.observe_block_changed(pos, previous, state);
        true
    }

    /// `updateNeighborShapes`: shape updates around the wire, emitted directly.
    fn turbo_update_neighbor_shapes(&mut self, pos: BlockPos, state: BlockStateId) {
        self.update_indirect_neighbour_shapes(
            state,
            pos,
            flags::UPDATE_KNOWN_SHAPE | flags::UPDATE_CLIENTS,
            flags::UPDATE_LIMIT,
        );
        for direction in UPDATE_SHAPE_ORDER {
            let neighbor_pos = rel(pos, direction);
            let neighbor_state = self.state(neighbor_pos);
            let new_state = self.update_shape(
                neighbor_state,
                neighbor_pos,
                direction.opposite(),
                pos,
                state,
            );
            self.update_or_destroy(
                neighbor_state,
                new_state,
                neighbor_pos,
                flags::UPDATE_CLIENTS,
                flags::UPDATE_LIMIT,
            );
        }
    }

    /// `updateLogicPublic`: the vanilla target strength at `pos`, written with
    /// the direct wire write and explicit shape updates of the turbo.
    fn turbo_update_logic_public(&mut self, pos: BlockPos, state: BlockStateId) -> BlockStateId {
        let block_signal = self.wire_block_signal(pos);
        let target = if block_signal == 15 {
            15
        } else {
            block_signal.max(self.wire_incoming_signal(pos))
        };
        if self.b.table.int(state, self.b.props.power) != target {
            let next = self.b.table.set_int(state, self.b.props.power, target);
            if self.state(pos) == state && self.turbo_set_wire_state(pos, next) {
                self.turbo_update_neighbor_shapes(pos, next);
            }
            return next;
        }
        state
    }

    /// `scheduleReentrantNeighborChanged`: a wire update arrived while a walk
    /// is in progress. Its node is refreshed and its neighbours are re-typed
    /// (the world may have changed) and scheduled from the current layer.
    fn turbo_schedule_reentrant_neighbor_changed(
        &mut self,
        pos: BlockPos,
        new_state: BlockStateId,
    ) -> BlockStateId {
        let cached = self.ticks.wire_turbo.node_cache.get(&pos).copied();
        let id = match cached {
            Some(id) => id,
            None => {
                let id = self.ticks.wire_turbo.alloc(pos);
                self.ticks.wire_turbo.nodes[id as usize].visited = true;
                self.turbo_identify_node(id);
                self.ticks.wire_turbo.node_cache.insert(pos, id);
                id
            }
        };
        self.ticks.wire_turbo.nodes[id as usize].state = Some(new_state);
        if let Some(neighbors) = self.ticks.wire_turbo.nodes[id as usize].neighbors {
            for &upd2 in &neighbors {
                if upd2 == NONE {
                    continue;
                }
                {
                    let n = &mut self.ticks.wire_turbo.nodes[upd2 as usize];
                    n.kind = NodeType::Unknown;
                    n.state = None;
                }
                self.turbo_identify_node(upd2);
            }
        }
        let layer = self.ticks.wire_turbo.current_walk_layer;
        self.turbo_propagate_changes(id, layer);
        new_state
    }

    /// `breadthFirstWalk`: process the layers in order. Redstone wire nodes are
    /// recomputed; every other block gets a direct `handleNeighborChanged`.
    fn turbo_breadth_first_walk(&mut self) {
        self.ticks.wire_turbo.shift_queue();
        self.ticks.wire_turbo.current_walk_layer = 1;
        while !self.ticks.wire_turbo.update_queue[0].is_empty()
            || !self.ticks.wire_turbo.update_queue[1].is_empty()
        {
            let mut index = 0;
            loop {
                let Some(&id) = self.ticks.wire_turbo.update_queue[0].get(index) else {
                    break;
                };
                index += 1;
                if self.ticks.wire_turbo.nodes[id as usize].kind == NodeType::Redstone {
                    let layer = self.ticks.wire_turbo.current_walk_layer;
                    self.turbo_update_node(id, layer);
                } else {
                    // Space Walker's change: bypass the neighbour-update stack and
                    // call the block's `handleNeighborChanged` directly, as 1.19+
                    // changes would delay these updates until after the walk.
                    let pos = self.ticks.wire_turbo.nodes[id as usize].pos;
                    let wire = self.b.named.redstone_wire;
                    let state = self.state(pos);
                    self.neighbor_changed_oriented(state, pos, wire, None, false);
                }
            }
            self.ticks.wire_turbo.shift_queue();
            self.ticks.wire_turbo.current_walk_layer += 1;
        }
        self.ticks.wire_turbo.current_walk_layer = 0;
    }

    /// `updateSurroundingRedstone`: compute the wire at `pos`, then either fold
    /// this update into the walk in progress or start a new walk from `pos`.
    pub(crate) fn update_surrounding_redstone(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
    ) -> BlockStateId {
        let new_state = self.turbo_update_logic_public(pos, state);
        if new_state == state {
            return state;
        }
        // A walk is in progress when a neighbour update from inside the walk
        // reaches another wire (or a re-entrant call arrives while expanding).
        if self.ticks.wire_turbo.current_walk_layer > 0
            || !self.ticks.wire_turbo.node_cache.is_empty()
        {
            return self.turbo_schedule_reentrant_neighbor_changed(pos, new_state);
        }
        let id = self.ticks.wire_turbo.alloc(pos);
        {
            let n = &mut self.ticks.wire_turbo.nodes[id as usize];
            n.state = Some(new_state);
            n.kind = NodeType::Redstone;
            n.visited = true;
        }
        self.ticks.wire_turbo.node_cache.insert(pos, id);
        self.turbo_propagate_changes(id, 0);
        self.turbo_breadth_first_walk();
        let turbo = &mut self.ticks.wire_turbo;
        turbo.node_cache.clear();
        turbo.nodes.clear();
        for queue in &mut turbo.update_queue {
            queue.clear();
        }
        turbo.current_walk_layer = 0;
        new_state
    }
}
