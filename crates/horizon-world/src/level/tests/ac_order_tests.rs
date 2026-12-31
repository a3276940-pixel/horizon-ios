//! Alternate Current: the order of the updates it emits (against a hand trace of the Java and
//! against a live Fabric server) and its speed.
use super::*;
use horizon_server_mods::active::AcUpdateOrder;

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}
/// The `power` of the wire at `pos`, -1 when it is no wire.
fn power(w: &World, pos: BlockPos) -> i32 {
    if w.name(pos).starts_with("redstone_wire") {
        w.prop(pos, "power").parse().unwrap()
    } else {
        -1
    }
}

/// Rotates a position about the vertical axis `k` quarter turns, east to south.
fn rotate(x: i32, z: i32, k: usize) -> (i32, i32) {
    let (mut x, mut z) = (x, z);
    for _ in 0..k {
        (x, z) = (-z, x);
    }
    (x, z)
}
fn rotate_facing(facing: &str, k: usize) -> &'static str {
    const NAMES: [&str; 4] = ["east", "south", "west", "north"];
    let at = NAMES.iter().position(|&n| n == facing).unwrap();
    NAMES[(at + k) % 4]
}

/// Two pistons face each other over one empty cell; each is fed by a dust arm of four wires,
/// the arms joined at the far end, and a redstone block starts the network. Whichever piston
/// hears of the power first extends and blocks the other, so the winner shows the order in
/// which AC updated the two pistons. The expected winners were recorded on a live Fabric
/// 1.21.5 server with the user's mods (Carpet `fastRedstoneDust` on, Alternate Current 1.9.0
/// `horizontal_first_outward`), for every quarter turn of the build and five trigger spots:
/// `(trigger, [winner for turns 0..4])`, `W` the piston at x=0 and `E` the one at x=2. The
/// race runs with the turbo on (the recorded setup) and off.
#[test]
fn ac_piston_fight_matches_the_fabric_server() {
    const EXPECTED: [((i32, i32), [char; 4]); 5] = [
        ((1, 5), ['W', 'W', 'E', 'E']),
        ((0, 5), ['W', 'W', 'W', 'W']),
        ((2, 5), ['E', 'E', 'E', 'E']),
        ((3, 4), ['E', 'E', 'E', 'E']),
        ((-1, 4), ['W', 'W', 'W', 'W']),
    ];
    for ((tx, tz), winners) in EXPECTED {
        for (k, expected) in winners.into_iter().enumerate() {
            for fast in [false, true] {
                let mut w = world!();
                w.level.ac = Some(AcUpdateOrder::HorizontalFirstOutward);
                w.level.fast_redstone_dust = fast;
                w.floor(0, 20, "stone");
                let at = |x: i32, z: i32| {
                    let (rx, rz) = rotate(x, z, k);
                    p(rx, 1, rz)
                };
                let west = w.id("piston", &[("facing", rotate_facing("east", k))]);
                let east = w.id("piston", &[("facing", rotate_facing("west", k))]);
                let dust = w.id("redstone_wire", &[]);
                let block = w.id("redstone_block", &[]);
                w.set(at(0, 0), west);
                w.set(at(2, 0), east);
                for z in 1..5 {
                    w.set(at(0, z), dust);
                    w.set(at(2, z), dust);
                }
                w.set(at(1, 4), dust);
                w.set(at(tx, tz), block);
                for _ in 0..6 {
                    w.full_tick();
                }
                let extended = |w: &World, x: i32| w.prop(at(x, 0), "extended") == "true";
                let winner = match (extended(&w, 0), extended(&w, 2)) {
                    (true, false) => 'W',
                    (false, true) => 'E',
                    other => panic!("trigger {tx},{tz} turn {k} fast {fast}: {other:?}"),
                };
                assert_eq!(winner, expected, "trigger ({tx},{tz}) turn {k} fast {fast}");
            }
        }
    }
}

type Cell = (i32, i32, i32);

/// The 24 cells `UpdateOrder.forEachNeighbor` visits around a wire whose flow direction is
/// west (forward = west, right = north, back = east, left = south, in this order), written
/// out by hand from the Java for each order. Cells are offsets from the wire.
fn visited(order: AcUpdateOrder) -> [Cell; 24] {
    match order {
        AcUpdateOrder::HorizontalFirstOutward => [
            (-1, 0, 0),
            (1, 0, 0),
            (0, 0, -1),
            (0, 0, 1),
            (0, -1, 0),
            (0, 1, 0),
            (-1, 0, -1),
            (1, 0, 1),
            (-1, 0, 1),
            (1, 0, -1),
            (-1, -1, 0),
            (1, 1, 0),
            (-1, 1, 0),
            (1, -1, 0),
            (0, -1, -1),
            (0, 1, 1),
            (0, 1, -1),
            (0, -1, 1),
            (-2, 0, 0),
            (2, 0, 0),
            (0, 0, -2),
            (0, 0, 2),
            (0, -2, 0),
            (0, 2, 0),
        ],
        AcUpdateOrder::HorizontalFirstInward => [
            (-2, 0, 0),
            (2, 0, 0),
            (0, 0, -2),
            (0, 0, 2),
            (0, -2, 0),
            (0, 2, 0),
            (-1, 0, -1),
            (1, 0, 1),
            (-1, 0, 1),
            (1, 0, -1),
            (-1, -1, 0),
            (1, 1, 0),
            (-1, 1, 0),
            (1, -1, 0),
            (0, -1, -1),
            (0, 1, 1),
            (0, 1, -1),
            (0, -1, 1),
            (-1, 0, 0),
            (1, 0, 0),
            (0, 0, -1),
            (0, 0, 1),
            (0, -1, 0),
            (0, 1, 0),
        ],
        AcUpdateOrder::VerticalFirstOutward => [
            (0, -1, 0),
            (0, 1, 0),
            (-1, 0, 0),
            (1, 0, 0),
            (0, 0, -1),
            (0, 0, 1),
            (-1, -1, 0),
            (1, 1, 0),
            (1, -1, 0),
            (-1, 1, 0),
            (0, -1, -1),
            (0, 1, 1),
            (0, -1, 1),
            (0, 1, -1),
            (-1, 0, -1),
            (1, 0, 1),
            (-1, 0, 1),
            (1, 0, -1),
            (0, -2, 0),
            (0, 2, 0),
            (-2, 0, 0),
            (2, 0, 0),
            (0, 0, -2),
            (0, 0, 2),
        ],
        AcUpdateOrder::VerticalFirstInward => [
            (0, -2, 0),
            (0, 2, 0),
            (-2, 0, 0),
            (2, 0, 0),
            (0, 0, -2),
            (0, 0, 2),
            (-1, -1, 0),
            (1, 1, 0),
            (1, -1, 0),
            (-1, 1, 0),
            (0, -1, -1),
            (0, 1, 1),
            (0, -1, 1),
            (0, 1, -1),
            (-1, 0, -1),
            (1, 0, 1),
            (-1, 0, 1),
            (1, 0, -1),
            (0, -1, 0),
            (0, 1, 0),
            (-1, 0, 0),
            (1, 0, 0),
            (0, 0, -1),
            (0, 0, 1),
        ],
    }
}

/// The neighbour updates and block changes one new power source causes, against a hand trace
/// of AC 1.9.0's `WireHandler`.
///
/// Circuit: one dust `W` at (0,1,0); a redstone block `S` is placed east of it at (1,1,0);
/// every one of the 24 cells `forEachNeighbor` visits around `W` holds stone (`S` is one of
/// them), so every update is visible.
///
/// Trace (Java): `set(S)` -> `Level.setBlock` -> `updateNeighborsAt(S)` runs `neighborChanged`
/// on S's neighbours in UPDATE_ORDER (west, east, down, up, north, south). West is `W`: the
/// mixin calls `onWireUpdated(W)`: `findRoots` -> `findRoot(W)`: discovered, external power
/// 15 from `S` (`getExternalPower`: `S.isSignalSource`, `getSignal` 15), virtual power 15 !=
/// current 0, so `searchRoot` with flow direction 0 (west, `iBackupFlowDir` defaults to 0).
/// `W` has no connections. `searchNetwork` finds nothing more, `depowerNetwork`: `W` is a
/// root so it is queued (priority 15). `powerNetwork`: `findPowerFlow` keeps west, there is
/// nothing to transmit to, `setPower` writes 15 directly (`LevelHelper.setWireState`: no
/// shape updates, `added` is false): the only block change. `queueNeighbors(W)` walks the
/// update order with forward = west, queueing each non-air neighbour; all share priority 15
/// so they leave in the order queued, and `updateNeighborShapes` meanwhile changes nothing
/// (stone ignores wire shapes). Each queued neighbour then gets `neighborChanged` from the
/// instant updater. The remaining neighbours of `S` (east, down, up, north, south) are
/// updated afterwards by the level's updater.
#[test]
fn ac_update_order_matches_a_hand_trace() {
    for order in [
        AcUpdateOrder::HorizontalFirstOutward,
        AcUpdateOrder::HorizontalFirstInward,
        AcUpdateOrder::VerticalFirstOutward,
        AcUpdateOrder::VerticalFirstInward,
    ] {
        let mut w = world!();
        w.level.ac = Some(order);
        let stone = w.id("stone", &[]);
        let block = w.id("redstone_block", &[]);
        let dust = w.id("redstone_wire", &[]);
        let cells = visited(order);
        for (x, y, z) in cells {
            w.put(p(x, 1 + y, z), stone);
        }
        w.put(p(0, 1, 0), dust);
        w.level.trace_on = true;
        w.set(p(1, 1, 0), block);
        let fmt = |(x, y, z): Cell| format!("N({x},{y},{z})");
        let mut expected = vec![
            "B(1,1,0)".to_string(),
            "N(0,1,0)".to_string(),
            "B(0,1,0)".to_string(),
        ];
        expected.extend(cells.into_iter().map(|(x, y, z)| fmt((x, 1 + y, z))));
        // S's other neighbours, after W: east, down, up, north, south.
        expected.extend(
            [(2, 1, 0), (1, 0, 0), (1, 2, 0), (1, 1, -1), (1, 1, 1)]
                .into_iter()
                .map(fmt),
        );
        // `Level.setBlock` ends with `updateNeighbourShapes(S)`: W gets a shape update from S and
        // connects to it, a block change without neighbour updates.
        expected.push("B(0,1,0)".to_string());
        assert_eq!(*w.level.trace.borrow(), expected, "{order:?}");
        assert_eq!(power(&w, p(0, 1, 0)), 15);
    }
}

/// A 2025-wire grid powered on and off: AC against vanilla's evaluator.
#[test]
fn ac_grid_is_much_faster_than_vanilla() {
    let Some(f) = fixture() else { return };
    let run = |ac: Option<AcUpdateOrder>| {
        let mut w = World::new(f);
        w.level.ac = ac;
        w.floor(0, 30, "stone");
        let dust = w.id("redstone_wire", &[]);
        let block = w.id("redstone_block", &[]);
        let air = w.id("air", &[]);
        // 45 x 45 wires, a wire in every cell: the worst case for vanilla's recalculation.
        for x in 1..=45 {
            for z in 1..=45 {
                w.put(p(x - 20, 1, z - 20), dust);
            }
        }
        let start = std::time::Instant::now();
        w.set(p(-20, 1, -19), block);
        w.set(p(-20, 1, -19), air);
        w.set(p(-20, 1, -19), block);
        let elapsed = start.elapsed();
        let powers: Vec<i32> = (1..=45)
            .flat_map(|x| (1..=45).map(move |z| (x, z)))
            .map(|(x, z)| power(&w, p(x - 20, 1, z - 20)))
            .collect();
        (elapsed, powers)
    };
    let (vanilla_time, vanilla) = run(None);
    let (ac_time, ac) = run(Some(AcUpdateOrder::HorizontalFirstOutward));
    eprintln!("2025 wires: vanilla {vanilla_time:?}, alternate current {ac_time:?}");
    assert_eq!(vanilla, ac);
    assert!(
        ac_time * 3 < vanilla_time,
        "AC {ac_time:?} is not well under vanilla {vanilla_time:?}"
    );
}

/// The same fight with the two arms joined over a stone step: the join is a wire one block up
/// that both arms climb to, so the update order reaches the pistons through vertical
/// connections. Recorded on the same Fabric server (turns 0..4; the trigger is the redstone
/// block at (1,1,5), or on top of the join at (1,2,4)), again with the turbo on and off.
#[test]
fn ac_piston_fight_over_a_step_matches_the_fabric_server() {
    const EXPECTED: [((i32, i32, i32), [char; 4]); 2] = [
        ((1, 1, 5), ['W', 'W', 'E', 'E']),
        ((1, 2, 4), ['W', 'W', 'E', 'E']),
    ];
    for ((tx, ty, tz), winners) in EXPECTED {
        for (k, expected) in winners.into_iter().enumerate() {
            for fast in [false, true] {
                let mut w = world!();
                w.level.ac = Some(AcUpdateOrder::HorizontalFirstOutward);
                w.level.fast_redstone_dust = fast;
                w.floor(0, 20, "stone");
                let at = |x: i32, y: i32, z: i32| {
                    let (rx, rz) = rotate(x, z, k);
                    p(rx, 1 + y, rz)
                };
                let west = w.id("piston", &[("facing", rotate_facing("east", k))]);
                let east = w.id("piston", &[("facing", rotate_facing("west", k))]);
                let dust = w.id("redstone_wire", &[]);
                let stone = w.id("stone", &[]);
                let block = w.id("redstone_block", &[]);
                w.set(at(0, 0, 0), west);
                w.set(at(2, 0, 0), east);
                for z in 1..5 {
                    w.set(at(0, 0, z), dust);
                    w.set(at(2, 0, z), dust);
                }
                w.set(at(1, 0, 4), stone);
                w.set(at(1, 1, 4), dust);
                w.set(at(tx, ty, tz), block);
                for _ in 0..6 {
                    w.full_tick();
                }
                let extended = |w: &World, x: i32| w.prop(at(x, 0, 0), "extended") == "true";
                let winner = match (extended(&w, 0), extended(&w, 2)) {
                    (true, false) => 'W',
                    (false, true) => 'E',
                    other => panic!("trigger {tx},{ty},{tz} turn {k} fast {fast}: {other:?}"),
                };
                assert_eq!(
                    winner, expected,
                    "trigger ({tx},{ty},{tz}) turn {k} fast {fast}"
                );
            }
        }
    }
}
