//! Alternate Current's redstone wire algorithm.
//!
//! A port of `alternate.current.wire.WireHandler` and its helpers (`WireNode`, `Node`,
//! `WireConnectionManager`, `UpdateOrder`, `PriorityQueue`, `SimpleQueue`, `LevelHelper`) from
//! Alternate Current 1.9.0 for Minecraft 1.21.5 by Space Walker
//! (<https://github.com/SpaceWalkerRS/alternate-current>), MIT licence.
//!
//! The algorithm is unchanged: the same node discovery, the same power calculation, the same
//! priority queue, the same neighbour update order for each `update-order`, the same `setBlock`
//! flags and shape updates. What differs is the shape of the code: the Java object graph of
//! `Node`s is an arena of nodes addressed by index, and because `WireHandler` is re-entered
//! while it is updating (a neighbour update reaches a wire, which calls `onWireUpdated`), its
//! state lives in [`State`] on the level's `Ticks` and every step re-reads it, never holding a
//! borrow across a call into the level.
//!
//! Hooks (the four places AC's `RedStoneWireBlockMixin` patches): `onWireUpdated` for the wire's
//! `neighborChanged`, `onWireAdded` in `onPlace`, `onWireRemoved` in `affectNeighborsAfterRemoval`,
//! and `updatePowerStrength` cancelled (`Sim::wire_update_power` returns at once when AC is on).
use super::*;
use crate::level::{flags, orientation::Orientation};
use horizon_server_mods::active::AcUpdateOrder;
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};

const NONE: u32 = u32::MAX;
const POWER_MAX: i32 = 15;

const WEST: usize = 0;
const NORTH: usize = 1;
const EAST: usize = 2;
const SOUTH: usize = 3;
const DOWN: usize = 4;
const UP: usize = 5;
/// `WireHandler.Directions.ALL`.
const ALL: [Direction; 6] = [
    Direction::West,
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::Down,
    Direction::Up,
];
const FLOW_IN_TO_FLOW_OUT: [i32; 16] = [-1, 0, 1, 1, 2, -1, 2, 1, 3, 0, -1, 0, 3, 3, 2, -1];
const SHAPE_UPDATE_ORDER: [usize; 6] = [0, 2, 1, 3, 4, 5];

fn opposite(i_dir: usize) -> usize {
    i_dir ^ (2 >> (i_dir >> 2))
}
fn index_of(direction: Direction) -> usize {
    match direction {
        Direction::West => WEST,
        Direction::North => NORTH,
        Direction::East => EAST,
        Direction::South => SOUTH,
        Direction::Down => DOWN,
        Direction::Up => UP,
    }
}

// ---- update orders (`UpdateOrder`) ----

/// A symbolic direction of `UpdateOrder.forEachNeighbor`, relative to the flow direction.
#[derive(Clone, Copy)]
enum Rel {
    F,
    B,
    R,
    L,
    D,
    U,
}
use Rel::{B, D, F, L, R, U};

type Path = (Rel, Option<Rel>);
const fn p1(a: Rel) -> Path {
    (a, None)
}
const fn p2(a: Rel, b: Rel) -> Path {
    (a, Some(b))
}

const HFO: [Path; 24] = [
    p1(F),
    p1(B),
    p1(R),
    p1(L),
    p1(D),
    p1(U),
    p2(F, R),
    p2(B, L),
    p2(F, L),
    p2(B, R),
    p2(F, D),
    p2(B, U),
    p2(F, U),
    p2(B, D),
    p2(R, D),
    p2(L, U),
    p2(R, U),
    p2(L, D),
    p2(F, F),
    p2(B, B),
    p2(R, R),
    p2(L, L),
    p2(D, D),
    p2(U, U),
];
const HFI: [Path; 24] = [
    p2(F, F),
    p2(B, B),
    p2(R, R),
    p2(L, L),
    p2(D, D),
    p2(U, U),
    p2(F, R),
    p2(B, L),
    p2(F, L),
    p2(B, R),
    p2(F, D),
    p2(B, U),
    p2(F, U),
    p2(B, D),
    p2(R, D),
    p2(L, U),
    p2(R, U),
    p2(L, D),
    p1(F),
    p1(B),
    p1(R),
    p1(L),
    p1(D),
    p1(U),
];
const VFO: [Path; 24] = [
    p1(D),
    p1(U),
    p1(F),
    p1(B),
    p1(R),
    p1(L),
    p2(D, F),
    p2(U, B),
    p2(D, B),
    p2(U, F),
    p2(D, R),
    p2(U, L),
    p2(D, L),
    p2(U, R),
    p2(F, R),
    p2(B, L),
    p2(F, L),
    p2(B, R),
    p2(D, D),
    p2(U, U),
    p2(F, F),
    p2(B, B),
    p2(R, R),
    p2(L, L),
];
const VFI: [Path; 24] = [
    p2(D, D),
    p2(U, U),
    p2(F, F),
    p2(B, B),
    p2(R, R),
    p2(L, L),
    p2(D, F),
    p2(U, B),
    p2(D, B),
    p2(U, F),
    p2(D, R),
    p2(U, L),
    p2(D, L),
    p2(U, R),
    p2(F, R),
    p2(B, L),
    p2(F, L),
    p2(B, R),
    p1(D),
    p1(U),
    p1(F),
    p1(B),
    p1(R),
    p1(L),
];

const DIRECT_H: [[usize; 6]; 4] = [
    [0, 2, 1, 3, 4, 5],
    [1, 3, 2, 0, 4, 5],
    [2, 0, 3, 1, 4, 5],
    [3, 1, 0, 2, 4, 5],
];
const DIRECT_V: [[usize; 6]; 4] = [
    [4, 5, 0, 2, 1, 3],
    [4, 5, 1, 3, 2, 0],
    [4, 5, 2, 0, 3, 1],
    [4, 5, 3, 1, 0, 2],
];
const CARDINAL: [[usize; 4]; 4] = [[0, 2, 1, 3], [1, 3, 2, 0], [2, 0, 3, 1], [3, 1, 0, 2]];

fn direct_neighbors(order: AcUpdateOrder, forward: usize) -> &'static [usize; 6] {
    match order {
        AcUpdateOrder::HorizontalFirstOutward | AcUpdateOrder::HorizontalFirstInward => {
            &DIRECT_H[forward]
        }
        AcUpdateOrder::VerticalFirstOutward | AcUpdateOrder::VerticalFirstInward => {
            &DIRECT_V[forward]
        }
    }
}
fn cardinal_neighbors(forward: usize) -> &'static [usize; 4] {
    &CARDINAL[forward]
}
fn neighbor_paths(order: AcUpdateOrder) -> &'static [Path; 24] {
    match order {
        AcUpdateOrder::HorizontalFirstOutward => &HFO,
        AcUpdateOrder::HorizontalFirstInward => &HFI,
        AcUpdateOrder::VerticalFirstOutward => &VFO,
        AcUpdateOrder::VerticalFirstInward => &VFI,
    }
}

// ---- state ----

#[derive(Default)]
struct PosHasher(u64);
impl Hasher for PosHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}
type PosMap = HashMap<u64, u32, BuildHasherDefault<PosHasher>>;
fn key(pos: BlockPos) -> u64 {
    ((pos.x as u64 & 0x3FF_FFFF) << 38)
        | ((pos.z as u64 & 0x3FF_FFFF) << 12)
        | (pos.y as u64 & 0xFFF)
}

#[derive(Clone, Copy)]
struct Conn {
    wire: u32,
    dir: u8,
    offer: bool,
    accept: bool,
}

/// `Node` and `WireNode` in one: `is_wire` says which.
struct Node {
    neighbors: [u32; 6],
    pos: BlockPos,
    state: BlockStateId,
    invalid: bool,
    is_wire: bool,
    conductor: bool,
    source: bool,
    in_queue: bool,
    priority: i32,
    neighbor_wire: u32,
    // WireNode
    /// `WireConnectionManager`: the connections sorted by direction, the first of each
    /// direction, the directions that have one and the flow direction they give.
    conns: Vec<Conn>,
    heads: [u32; 4],
    flow_total: usize,
    conn_flow_dir: i32,
    current_power: i32,
    virtual_power: i32,
    external_power: i32,
    flow_in: usize,
    flow_dir: i32,
    added: bool,
    removed: bool,
    should_break: bool,
    root: bool,
    discovered: bool,
    searched: bool,
}
impl Node {
    fn blank(pos: BlockPos, state: BlockStateId) -> Self {
        Self {
            neighbors: [NONE; 6],
            pos,
            state,
            invalid: false,
            is_wire: false,
            conductor: false,
            source: false,
            in_queue: false,
            priority: 0,
            neighbor_wire: NONE,
            conns: Vec::new(),
            heads: [NONE; 4],
            flow_total: 0,
            conn_flow_dir: -1,
            current_power: 0,
            virtual_power: 0,
            external_power: 0,
            flow_in: 0,
            flow_dir: 0,
            added: false,
            removed: false,
            should_break: false,
            root: false,
            discovered: false,
            searched: false,
        }
    }
}

/// `WireHandler`'s buffers: the nodes of the update in progress, the search queue
/// (`SimpleQueue`) and the update queue (`PriorityQueue`).
pub(crate) struct State {
    order: AcUpdateOrder,
    nodes: Vec<Node>,
    count: usize,
    map: PosMap,
    search: Vec<u32>,
    search_head: usize,
    buckets: [VecDeque<u32>; 16],
    queued: usize,
    updating: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            order: AcUpdateOrder::HorizontalFirstOutward,
            nodes: Vec::new(),
            count: 0,
            map: PosMap::default(),
            search: Vec::new(),
            search_head: 0,
            buckets: Default::default(),
            queued: 0,
            updating: false,
        }
    }
}
impl State {
    fn priority_of(&self, node: u32) -> i32 {
        let n = &self.nodes[node as usize];
        if n.is_wire {
            n.virtual_power.clamp(0, 15)
        } else {
            self.nodes[n.neighbor_wire as usize].priority
        }
    }
    /// `PriorityQueue.offer`.
    fn offer(&mut self, node: u32) {
        let priority = self.priority_of(node);
        let n = &mut self.nodes[node as usize];
        if n.in_queue {
            if n.priority == priority {
                return;
            }
            let old = n.priority as usize;
            n.priority = priority;
            if let Some(at) = self.buckets[old].iter().position(|&x| x == node) {
                self.buckets[old].remove(at);
            }
            self.buckets[priority as usize].push_back(node);
        } else {
            n.priority = priority;
            n.in_queue = true;
            self.buckets[priority as usize].push_back(node);
            self.queued += 1;
        }
    }
    /// `PriorityQueue.poll`: highest priority first, first in first out within one.
    fn poll(&mut self) -> Option<u32> {
        if self.queued == 0 {
            return None;
        }
        for priority in (0..16).rev() {
            if let Some(node) = self.buckets[priority].pop_front() {
                self.nodes[node as usize].in_queue = false;
                self.queued -= 1;
                return Some(node);
            }
        }
        None
    }
    fn alloc(&mut self, pos: BlockPos, state: BlockStateId) -> u32 {
        let id = self.count;
        self.count += 1;
        if id == self.nodes.len() {
            self.nodes.push(Node::blank(pos, state));
        } else {
            let node = &mut self.nodes[id];
            let mut conns = std::mem::take(&mut node.conns);
            conns.clear();
            *node = Node::blank(pos, state);
            node.conns = conns;
        }
        id as u32
    }
    fn offer_power(&mut self, wire: u32, power: i32, i_dir: usize) -> bool {
        let w = &mut self.nodes[wire as usize];
        if w.removed || w.should_break {
            false
        } else if power == w.virtual_power {
            w.flow_in |= 1 << i_dir;
            false
        } else if power > w.virtual_power {
            w.virtual_power = power;
            w.flow_in = 1 << i_dir;
            true
        } else {
            false
        }
    }
    fn needs_update(&self, wire: u32) -> bool {
        let w = &self.nodes[wire as usize];
        w.removed || w.should_break || w.virtual_power != w.current_power
    }
    fn invalidate(&mut self) {
        if self.updating {
            let ids: Vec<u32> = self.map.values().copied().collect();
            for id in ids {
                self.nodes[id as usize].invalid = true;
            }
        }
    }
}

macro_rules! nd {
    ($s:ident, $i:expr) => {
        $s.ticks.ac.nodes[$i as usize]
    };
}

impl<L: LevelAccess + ?Sized> Sim<'_, L> {
    fn ac_is_wire_state(&self, state: BlockStateId) -> bool {
        self.b.is_block(state, self.b.named.redstone_wire)
    }
    fn ac_state_power(&self, state: BlockStateId) -> i32 {
        self.b.table.int(state, self.b.props.power)
    }

    // ---- nodes ----

    fn ac_get_or_add_node(&mut self, pos: BlockPos, state: Option<BlockStateId>) -> u32 {
        let k = key(pos);
        match self.ticks.ac.map.get(&k).copied() {
            None => {
                let state = state.unwrap_or_else(|| self.state(pos));
                let id = self.ac_next_node(pos, state);
                self.ticks.ac.map.insert(k, id);
                id
            }
            Some(id) => {
                if nd!(self, id).invalid {
                    let id = self.ac_revalidate(id);
                    self.ticks.ac.map.insert(k, id);
                    id
                } else {
                    id
                }
            }
        }
    }
    fn ac_new_wire(&mut self, pos: BlockPos, state: BlockStateId) -> u32 {
        let id = self.ticks.ac.alloc(pos, state);
        let power = self.ac_state_power(state);
        let n = &mut nd!(self, id);
        n.is_wire = true;
        n.virtual_power = power;
        n.current_power = power;
        n.priority = power.clamp(0, 15);
        id
    }
    fn ac_init_regular(&mut self, id: u32, pos: BlockPos, state: BlockStateId, clear: bool) {
        let conductor = self.is_redstone_conductor(state, pos);
        let source = self.is_signal_source(state);
        let n = &mut nd!(self, id);
        if clear {
            n.neighbors = [NONE; 6];
        }
        n.pos = pos;
        n.state = state;
        n.invalid = false;
        n.conductor = conductor;
        n.source = source;
    }
    fn ac_next_node(&mut self, pos: BlockPos, state: BlockStateId) -> u32 {
        if self.ac_is_wire_state(state) {
            self.ac_new_wire(pos, state)
        } else {
            let id = self.ticks.ac.alloc(pos, state);
            self.ac_init_regular(id, pos, state, true);
            id
        }
    }
    fn ac_revalidate(&mut self, id: u32) -> u32 {
        if !nd!(self, id).invalid {
            return id;
        }
        let pos = nd!(self, id).pos;
        let state = self.state(pos);
        let was_wire = nd!(self, id).is_wire;
        let is_wire = self.ac_is_wire_state(state);
        if was_wire != is_wire {
            return self.ac_next_node(pos, state);
        }
        nd!(self, id).invalid = false;
        if is_wire {
            let n = &mut nd!(self, id);
            n.root = false;
            n.discovered = false;
            n.searched = false;
        } else {
            self.ac_init_regular(id, pos, state, false);
        }
        id
    }
    fn ac_neighbor(&mut self, node: u32, i_dir: usize) -> u32 {
        let neighbor = nd!(self, node).neighbors[i_dir];
        if neighbor == NONE || nd!(self, neighbor).invalid {
            let pos = rel(nd!(self, node).pos, ALL[i_dir]);
            let found = self.ac_get_or_add_node(pos, None);
            if found != neighbor {
                nd!(self, node).neighbors[i_dir] = found;
                nd!(self, found).neighbors[opposite(i_dir)] = node;
            }
            found
        } else {
            neighbor
        }
    }

    // ---- hooks ----

    /// `WireHandler.onWireUpdated`: true when AC handled the update (vanilla's is skipped).
    pub(crate) fn ac_on_wire_updated(
        &mut self,
        order: AcUpdateOrder,
        pos: BlockPos,
        state: BlockStateId,
        orientation: Option<Orientation>,
    ) -> bool {
        self.ticks.ac.order = order;
        let node = self.ac_get_or_add_node(pos, Some(state));
        if !nd!(self, node).is_wire {
            return false;
        }
        self.ticks.ac.invalidate();
        self.ac_revalidate(node);
        self.ac_find_roots(node, orientation);
        self.ac_try_update();
        true
    }
    /// `WireHandler.onWireAdded`.
    pub(crate) fn ac_on_wire_added(
        &mut self,
        order: AcUpdateOrder,
        pos: BlockPos,
        state: BlockStateId,
    ) {
        self.ticks.ac.order = order;
        let node = self.ac_get_or_add_node(pos, Some(state));
        if nd!(self, node).is_wire {
            nd!(self, node).added = true;
            self.ticks.ac.invalidate();
            self.ac_revalidate(node);
            self.ac_find_root(node, -1);
            self.ac_try_update();
        }
    }
    /// `WireHandler.onWireRemoved`.
    pub(crate) fn ac_on_wire_removed(
        &mut self,
        order: AcUpdateOrder,
        pos: BlockPos,
        state: BlockStateId,
    ) {
        self.ticks.ac.order = order;
        let existing = self.ticks.ac.map.remove(&key(pos));
        let wire = match existing {
            Some(id) if nd!(self, id).is_wire => id,
            _ => self.ac_new_wire(pos, state),
        };
        nd!(self, wire).invalid = true;
        nd!(self, wire).removed = true;
        if !self.ticks.ac.updating || !nd!(self, wire).should_break {
            self.ticks.ac.invalidate();
            self.ac_revalidate(wire);
            self.ac_find_root(wire, -1);
            self.ac_try_update();
        }
    }

    // ---- finding roots ----

    fn ac_find_roots(&mut self, wire: u32, orientation: Option<Orientation>) {
        let order = self.ticks.ac.order;
        let mut bias = -1;
        if let Some(o) = orientation {
            let dir = if axis_of(o.front()) != Axis::Y {
                o.front()
            } else {
                o.up()
            };
            bias = index_of(dir) as i32;
        }
        self.ac_find_root(wire, bias);
        if nd!(self, wire).searched {
            match orientation {
                None => {
                    for &i_dir in direct_neighbors(order, nd!(self, wire).flow_dir as usize) {
                        self.ac_find_roots_around(wire, i_dir);
                    }
                }
                Some(o) => self.ac_find_roots_around(wire, index_of(o.front().opposite())),
            }
        }
    }
    fn ac_find_roots_around(&mut self, wire: u32, i_dir: usize) {
        let node = self.ac_neighbor(wire, i_dir);
        if nd!(self, node).conductor || nd!(self, node).source {
            for &i_side in cardinal_neighbors(nd!(self, wire).flow_dir as usize) {
                let neighbor = self.ac_neighbor(node, i_side);
                if nd!(self, neighbor).is_wire {
                    self.ac_find_root(neighbor, i_side as i32);
                }
            }
        }
    }
    fn ac_find_root(&mut self, wire: u32, discovery_dir: i32) {
        if !nd!(self, wire).discovered {
            self.ac_discover(wire);
            self.ac_find_external_power(wire);
            self.ac_find_power(wire, false);
            if self.ticks.ac.needs_update(wire) {
                self.ac_search_root(wire, discovery_dir);
            }
        }
    }
    fn ac_discover(&mut self, wire: u32) {
        if nd!(self, wire).discovered {
            return;
        }
        let n = &mut nd!(self, wire);
        n.discovered = true;
        n.searched = false;
        let (removed, should_break, state, pos) = (n.removed, n.should_break, n.state, n.pos);
        if !removed && !should_break && !self.can_survive(state, pos) {
            nd!(self, wire).should_break = true;
        }
        let n = &mut nd!(self, wire);
        n.virtual_power = n.current_power;
        n.external_power = -1;
        self.ac_set_connections(wire);
    }
    /// `WireConnectionManager.set`.
    fn ac_set_connections(&mut self, wire: u32) {
        {
            let n = &mut nd!(self, wire);
            if !n.conns.is_empty() {
                n.conns.clear();
                n.heads = [NONE; 4];
                n.flow_total = 0;
                n.conn_flow_dir = -1;
            }
        }
        let below = self.ac_neighbor(wire, DOWN);
        let below_is_conductor = nd!(self, below).conductor;
        let above = self.ac_neighbor(wire, UP);
        let above_is_conductor = nd!(self, above).conductor;
        for i_dir in 0..4 {
            let neighbor = self.ac_neighbor(wire, i_dir);
            if nd!(self, neighbor).is_wire {
                self.ac_add_conn(wire, neighbor, i_dir, true, true);
            } else {
                let side_is_conductor = nd!(self, neighbor).conductor;
                if !side_is_conductor {
                    let node = self.ac_neighbor(neighbor, DOWN);
                    if nd!(self, node).is_wire {
                        self.ac_add_conn(wire, node, i_dir, below_is_conductor, true);
                    }
                }
                if !above_is_conductor {
                    let node = self.ac_neighbor(neighbor, UP);
                    if nd!(self, node).is_wire {
                        self.ac_add_conn(wire, node, i_dir, true, side_is_conductor);
                    }
                }
            }
        }
        let n = &mut nd!(self, wire);
        if !n.conns.is_empty() {
            n.conn_flow_dir = FLOW_IN_TO_FLOW_OUT[n.flow_total];
        }
    }
    fn ac_add_conn(&mut self, owner: u32, wire: u32, i_dir: usize, offer: bool, accept: bool) {
        let n = &mut nd!(self, owner);
        let at = n.conns.len() as u32;
        n.conns.push(Conn {
            wire,
            dir: i_dir as u8,
            offer,
            accept,
        });
        if n.heads[i_dir] == NONE {
            n.heads[i_dir] = at;
            n.flow_total |= 1 << i_dir;
        }
    }
    fn ac_find_power(&mut self, wire: u32, ignore_searched: bool) {
        let n = &mut nd!(self, wire);
        n.virtual_power = n.external_power;
        n.flow_in = 0;
        if !n.removed && !n.should_break && n.external_power < POWER_MAX - 1 {
            self.ac_find_wire_power(wire, ignore_searched);
        }
    }
    fn ac_find_wire_power(&mut self, wire: u32, ignore_searched: bool) {
        for k in 0..nd!(self, wire).conns.len() {
            let c = nd!(self, wire).conns[k];
            if c.accept {
                let neighbor = &nd!(self, c.wire);
                if !ignore_searched || !neighbor.searched {
                    let power = (neighbor.virtual_power - 1).max(0);
                    let i_opp = opposite(c.dir as usize);
                    self.ticks.ac.offer_power(wire, power, i_opp);
                }
            }
        }
    }
    fn ac_find_external_power(&mut self, wire: u32) {
        let n = &nd!(self, wire);
        if !n.removed && !n.should_break && n.external_power < 0 {
            let power = self.ac_external_power(wire);
            let n = &mut nd!(self, wire);
            n.external_power = power;
            if power > n.virtual_power {
                n.virtual_power = power;
            }
        }
    }
    fn ac_external_power(&mut self, wire: u32) -> i32 {
        let mut power = 0;
        for i_dir in 0..6 {
            let neighbor = self.ac_neighbor(wire, i_dir);
            if !nd!(self, neighbor).is_wire {
                if nd!(self, neighbor).conductor {
                    power = power.max(self.ac_direct_signal_to(neighbor));
                }
                if nd!(self, neighbor).source {
                    let (state, pos) = (nd!(self, neighbor).state, nd!(self, neighbor).pos);
                    power = power.max(self.state_signal(state, pos, ALL[i_dir]));
                }
                if power >= POWER_MAX {
                    return POWER_MAX;
                }
            }
        }
        power
    }
    fn ac_direct_signal_to(&mut self, node: u32) -> i32 {
        let mut power = 0;
        for i_dir in 0..6 {
            let neighbor = self.ac_neighbor(node, i_dir);
            if nd!(self, neighbor).source {
                let (state, pos) = (nd!(self, neighbor).state, nd!(self, neighbor).pos);
                power = power.max(self.state_direct_signal(state, pos, ALL[i_dir]));
                if power >= POWER_MAX {
                    return POWER_MAX;
                }
            }
        }
        power
    }
    fn ac_search_root(&mut self, wire: u32, mut backup_flow_dir: i32) {
        let conn_flow = nd!(self, wire).conn_flow_dir;
        if conn_flow >= 0 {
            backup_flow_dir = conn_flow;
        } else if backup_flow_dir < 0 {
            backup_flow_dir = 0;
        }
        self.ac_search(wire, true, backup_flow_dir);
    }
    fn ac_search(&mut self, wire: u32, root: bool, backup_flow_dir: i32) {
        self.ticks.ac.search.push(wire);
        let n = &mut nd!(self, wire);
        n.root = root;
        n.searched = true;
        n.flow_dir = backup_flow_dir;
    }

    // ---- updating ----

    fn ac_try_update(&mut self) {
        if self.ticks.ac.search_head < self.ticks.ac.search.len() {
            self.ac_update();
        }
        if !self.ticks.ac.updating {
            let ac = &mut self.ticks.ac;
            ac.map.clear();
            ac.count = 0;
        }
    }
    fn ac_update(&mut self) {
        self.ac_search_network();
        self.ac_depower_network();
        self.ac_power_network();
    }
    fn ac_search_network(&mut self) {
        let mut at = self.ticks.ac.search_head;
        while at < self.ticks.ac.search.len() {
            let wire = self.ticks.ac.search[at];
            at += 1;
            let flow_dir = nd!(self, wire).flow_dir as usize;
            for &i_dir in cardinal_neighbors(flow_dir) {
                let mut k = nd!(self, wire).heads[i_dir];
                while k != NONE {
                    let Some(&c) = nd!(self, wire).conns.get(k as usize) else {
                        break;
                    };
                    if c.dir as usize != i_dir {
                        break;
                    }
                    k += 1;
                    if !c.offer {
                        continue;
                    }
                    let neighbor = c.wire;
                    if nd!(self, neighbor).searched {
                        continue;
                    }
                    self.ac_discover(neighbor);
                    self.ac_find_power(neighbor, false);
                    let n = &nd!(self, neighbor);
                    if n.virtual_power < n.current_power {
                        self.ac_find_external_power(neighbor);
                    }
                    if self.ticks.ac.needs_update(neighbor) {
                        self.ac_search(neighbor, false, i32::from(c.dir));
                    }
                }
            }
        }
    }
    fn ac_depower_network(&mut self) {
        while self.ticks.ac.search_head < self.ticks.ac.search.len() {
            let wire = self.ticks.ac.search[self.ticks.ac.search_head];
            self.ticks.ac.search_head += 1;
            self.ac_find_power(wire, true);
            let n = &mut nd!(self, wire);
            if !n.root && !n.removed && !n.should_break && n.virtual_power <= 0 {
                n.virtual_power -= 1;
            } else {
                self.ac_queue_wire(wire);
            }
        }
        self.ticks.ac.search.clear();
        self.ticks.ac.search_head = 0;
    }
    fn ac_power_network(&mut self) {
        if self.ticks.ac.updating {
            return;
        }
        self.ticks.ac.updating = true;
        while let Some(node) = self.ticks.ac.poll() {
            if nd!(self, node).is_wire {
                if self.ticks.ac.needs_update(node) {
                    self.ac_find_power_flow(node);
                    self.ac_transmit_power(node);
                    if self.ac_set_power(node) {
                        self.ac_queue_neighbors(node);
                        self.ac_update_neighbor_shapes(node);
                    }
                }
            } else if nd!(self, node).neighbor_wire != NONE {
                let pos = nd!(self, node).pos;
                let block = self.b.named.redstone_wire;
                // `InstantNeighborUpdater.neighborChanged(pos, block, null)`
                let state = self.state(pos);
                self.neighbor_changed_oriented(state, pos, block, None, false);
            }
        }
        self.ticks.ac.updating = false;
    }
    fn ac_find_power_flow(&mut self, wire: u32) {
        let n = &mut nd!(self, wire);
        let flow = FLOW_IN_TO_FLOW_OUT[n.flow_in];
        if flow >= 0 {
            n.flow_dir = flow;
        } else if n.conn_flow_dir >= 0 {
            n.flow_dir = n.conn_flow_dir;
        }
    }
    fn ac_transmit_power(&mut self, wire: u32) {
        let flow_dir = nd!(self, wire).flow_dir as usize;
        for &i_dir in cardinal_neighbors(flow_dir) {
            let mut k = nd!(self, wire).heads[i_dir];
            while k != NONE {
                let Some(&c) = nd!(self, wire).conns.get(k as usize) else {
                    break;
                };
                if c.dir as usize != i_dir {
                    break;
                }
                k += 1;
                if c.offer {
                    let power = (nd!(self, wire).virtual_power - 1).max(0);
                    if self.ticks.ac.offer_power(c.wire, power, i_dir) {
                        self.ac_queue_wire(c.wire);
                    }
                }
            }
        }
    }
    /// `WireNode.setPower`.
    fn ac_set_power(&mut self, wire: u32) -> bool {
        if nd!(self, wire).removed {
            return true;
        }
        let pos = nd!(self, wire).pos;
        let state = self.state(pos);
        nd!(self, wire).state = state;
        if !self.ac_is_wire_state(state) {
            false
        } else if nd!(self, wire).should_break {
            self.drop_resources(state, pos);
            let air = self.b.air();
            self.set_block(pos, air, 2);
            true
        } else {
            let power = nd!(self, wire).virtual_power.clamp(0, 15);
            let state = self.b.table.set_int(state, self.b.props.power, power);
            let n = &mut nd!(self, wire);
            n.current_power = power;
            n.state = state;
            let added = n.added;
            self.ac_set_wire_state(pos, state, added)
        }
    }
    /// `LevelHelper.setWireState`: the section is written directly; only a new wire sends
    /// its neighbours shape updates.
    fn ac_set_wire_state(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        update_neighbor_shapes: bool,
    ) -> bool {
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
        if update_neighbor_shapes {
            let limit = flags::UPDATE_LIMIT;
            self.update_indirect_neighbour_shapes(previous, pos, 2, limit);
            self.update_neighbour_shapes(state, pos, 2, limit);
            self.update_indirect_neighbour_shapes(state, pos, 2, limit);
        }
        true
    }
    fn ac_update_neighbor_shapes(&mut self, wire: u32) {
        let (wire_pos, wire_state) = (nd!(self, wire).pos, nd!(self, wire).state);
        for i_dir in SHAPE_UPDATE_ORDER {
            let neighbor = self.ac_neighbor(wire, i_dir);
            let state = nd!(self, neighbor).state;
            if !nd!(self, neighbor).is_wire && !self.b.is_air(state) {
                let opp = ALL[opposite(i_dir)];
                let pos = nd!(self, neighbor).pos;
                self.ac_update_shape(pos, opp, wire_pos, wire_state);
            }
        }
    }
    /// `InstantNeighborUpdater.shapeUpdate(dir, state, pos, neighborPos, 2, 512)`.
    fn ac_update_shape(
        &mut self,
        pos: BlockPos,
        direction: Direction,
        neighbor_pos: BlockPos,
        neighbor_state: BlockStateId,
    ) {
        let update_flags = 2;
        let current = self.state(pos);
        if update_flags & flags::UPDATE_SKIP_SHAPE_UPDATE_ON_WIRE == 0
            || !self.ac_is_wire_state(current)
        {
            let new = self.update_shape(current, pos, direction, neighbor_pos, neighbor_state);
            self.update_or_destroy(current, new, pos, update_flags, flags::UPDATE_LIMIT - 1);
        }
    }
    /// `UpdateOrder.forEachNeighbor` with `queueNeighbor` as the action.
    fn ac_queue_neighbors(&mut self, wire: u32) {
        let order = self.ticks.ac.order;
        let forward = nd!(self, wire).flow_dir as usize & 3;
        let resolve = |r: Rel| -> usize {
            match r {
                F => forward,
                B => (forward + 2) & 3,
                R => (forward + 1) & 3,
                L => (forward + 3) & 3,
                D => DOWN,
                U => UP,
            }
        };
        for &(a, b) in neighbor_paths(order) {
            let first = self.ac_neighbor(wire, resolve(a));
            let node = match b {
                None => first,
                Some(b) => self.ac_neighbor(first, resolve(b)),
            };
            self.ac_queue_neighbor(node, wire);
        }
    }
    fn ac_queue_neighbor(&mut self, node: u32, neighbor_wire: u32) {
        let state = nd!(self, node).state;
        if !nd!(self, node).is_wire && !self.b.is_air(state) {
            nd!(self, node).neighbor_wire = neighbor_wire;
            self.ticks.ac.offer(node);
        }
    }
    fn ac_queue_wire(&mut self, wire: u32) {
        if self.ticks.ac.needs_update(wire) {
            self.ticks.ac.offer(wire);
        } else {
            self.ac_find_power_flow(wire);
            self.ac_transmit_power(wire);
        }
    }
}
