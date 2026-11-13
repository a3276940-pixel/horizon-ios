//! Alternate Current (`redstone/alternate_current.rs`): the wire rules, equality of the final
//! powers with vanilla's evaluator, the order of the updates it emits, and its speed.
use super::*;
use horizon_server_mods::active::AcUpdateOrder;

const ORDERS: [AcUpdateOrder; 4] = [
    AcUpdateOrder::HorizontalFirstOutward,
    AcUpdateOrder::HorizontalFirstInward,
    AcUpdateOrder::VerticalFirstOutward,
    AcUpdateOrder::VerticalFirstInward,
];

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

#[test]
fn ac_line_decays_and_switches_off() {
    for order in ORDERS {
        let mut w = world!();
        w.level.ac = Some(order);
        w.floor(0, 30, "stone");
        let (dust, block, air) = (
            w.id("redstone_wire", &[]),
            w.id("redstone_block", &[]),
            w.id("air", &[]),
        );
        w.set(p(0, 1, 0), block);
        for x in 1..=20 {
            w.set(p(x, 1, 0), dust);
        }
        for x in 1..=20 {
            assert_eq!(power(&w, p(x, 1, 0)), (16 - x).max(0), "{order:?} x={x}");
        }
        w.set(p(0, 1, 0), air);
        for x in 1..=20 {
            assert_eq!(power(&w, p(x, 1, 0)), 0, "{order:?} off x={x}");
        }
        // Source placed after the dust.
        w.set(p(0, 1, 0), block);
        for x in 1..=20 {
            assert_eq!(power(&w, p(x, 1, 0)), (16 - x).max(0), "{order:?} on x={x}");
        }
    }
}

#[test]
fn ac_loops_do_not_hold_power() {
    for order in ORDERS {
        let mut w = world!();
        w.level.ac = Some(order);
        w.floor(0, 10, "stone");
        let (dust, block, air) = (
            w.id("redstone_wire", &[]),
            w.id("redstone_block", &[]),
            w.id("air", &[]),
        );
        let ring: Vec<BlockPos> = (1..=4)
            .flat_map(|x| (1..=4).map(move |z| (x, z)))
            .filter(|&(x, z)| x == 1 || x == 4 || z == 1 || z == 4)
            .map(|(x, z)| p(x, 1, z))
            .collect();
        for &pos in &ring {
            w.set(pos, dust);
        }
        assert!(
            ring.iter().all(|&pos| power(&w, pos) == 0),
            "{order:?} idle"
        );
        w.set(p(0, 1, 1), block);
        assert_eq!(power(&w, p(1, 1, 1)), 15);
        assert!(ring.iter().any(|&pos| power(&w, pos) > 0));
        w.set(p(0, 1, 1), air);
        assert!(
            ring.iter().all(|&pos| power(&w, pos) == 0),
            "{order:?} loop kept power"
        );
    }
}

#[test]
fn ac_dust_climbs_and_descends() {
    for order in ORDERS {
        let mut w = world!();
        w.level.ac = Some(order);
        w.floor(0, 10, "stone");
        let (dust, block, stone, air) = (
            w.id("redstone_wire", &[]),
            w.id("redstone_block", &[]),
            w.id("stone", &[]),
            w.id("air", &[]),
        );
        w.set(p(2, 1, 0), stone);
        w.set(p(3, 1, 0), stone);
        w.set(p(0, 1, 0), block);
        w.set(p(1, 1, 0), dust);
        w.set(p(2, 2, 0), dust);
        w.set(p(3, 2, 0), dust);
        w.set(p(4, 1, 0), dust);
        // (3,2,0) descends over (4,2,0) air to (4,1,0).
        assert_eq!(power(&w, p(1, 1, 0)), 15, "{order:?}");
        assert_eq!(power(&w, p(2, 2, 0)), 14, "{order:?}");
        assert_eq!(power(&w, p(3, 2, 0)), 13, "{order:?}");
        assert_eq!(power(&w, p(4, 1, 0)), 12, "{order:?}");
        w.set(p(0, 1, 0), air);
        assert_eq!(power(&w, p(1, 1, 0)), 0);
        assert_eq!(power(&w, p(2, 2, 0)), 0);
        assert_eq!(power(&w, p(4, 1, 0)), 0);
        // A conductor on top of the lower dust cuts the climb.
        w.set(p(0, 1, 0), block);
        assert_eq!(power(&w, p(2, 2, 0)), 14);
        w.set(p(1, 2, 0), stone);
        assert_eq!(power(&w, p(2, 2, 0)), 0, "{order:?} cut");
        assert_eq!(power(&w, p(4, 1, 0)), 0, "{order:?} cut");
    }
}

#[test]
fn ac_dust_powers_a_lamp_and_a_repeater() {
    for order in ORDERS {
        let mut w = world!();
        w.level.ac = Some(order);
        w.floor(0, 10, "stone");
        let (dust, block, air) = (
            w.id("redstone_wire", &[]),
            w.id("redstone_block", &[]),
            w.id("air", &[]),
        );
        let lamp = w.id("redstone_lamp", &[]);
        let repeater = w.id("repeater", &[("facing", "west")]);
        w.set(p(3, 1, 0), lamp);
        w.set(p(3, 1, 3), repeater);
        w.set(p(1, 1, 0), dust);
        w.set(p(2, 1, 0), dust);
        w.set(p(2, 1, 3), dust);
        w.set(p(0, 1, 0), block);
        w.set(p(1, 1, 3), block);
        assert_eq!(w.prop(p(3, 1, 0), "lit"), "true", "{order:?} lamp");
        for _ in 0..4 {
            w.tick();
        }
        assert_eq!(w.prop(p(3, 1, 3), "powered"), "true", "{order:?} repeater");
        w.set(p(0, 1, 0), air);
        w.set(p(1, 1, 3), air);
        for _ in 0..6 {
            w.tick();
        }
        assert_eq!(w.prop(p(3, 1, 0), "lit"), "false", "{order:?} lamp off");
        assert_eq!(
            w.prop(p(3, 1, 3), "powered"),
            "false",
            "{order:?} repeater off"
        );
    }
}

/// A tiny deterministic generator for the property test.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, bound: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % bound
    }
}

/// Random circuits of dust, conductors, glass and redstone blocks with random edits: after
/// every edit the wires of the AC world equal those of the vanilla world.
#[test]
fn ac_final_powers_equal_vanilla() {
    let Some(f) = fixture() else { return };
    let mut mismatches = 0;
    let mut checked = 0;
    for (n, order) in ORDERS.into_iter().enumerate() {
        for seed in 0..60u64 {
            let mut vanilla = World::new(f);
            let mut ac = World::new(f);
            ac.level.ac = Some(order);
            for w in [&mut vanilla, &mut ac] {
                w.floor(0, 8, "stone");
            }
            let kinds = [
                "air",
                "air",
                "redstone_wire",
                "redstone_wire",
                "redstone_wire",
                "redstone_wire",
                "redstone_wire",
                "stone",
                "stone",
                "redstone_block",
                "glass",
            ];
            let mut rng = Lcg(seed * 7 + n as u64 * 1000 + 1);
            for step in 0..40 {
                let pos = p(
                    rng.next(5) as i32,
                    1 + rng.next(3) as i32,
                    rng.next(5) as i32,
                );
                let mut kind = kinds[rng.next(kinds.len() as u64) as usize];
                // Dust goes only on air above a conductor: a wire placed where it cannot stand, or
                // over a wire, is broken or reset by vanilla through updates that AC (and the Java
                // it is ported from) does not send.
                let below = vanilla.name(p(pos.x, pos.y - 1, pos.z));
                if kind == "redstone_wire"
                    && !(vanilla.name(pos).starts_with("air")
                        && (below.starts_with("stone") || below.starts_with("redstone_block")))
                {
                    kind = "air";
                }
                for w in [&mut vanilla, &mut ac] {
                    let state = w.id(kind, &[]);
                    w.set(pos, state);
                }
                checked += 1;
                for x in 0..5 {
                    for y in 1..4 {
                        for z in 0..5 {
                            let at = p(x, y, z);
                            if power(&vanilla, at) != power(&ac, at)
                                || vanilla.name(at).split('[').next()
                                    != ac.name(at).split('[').next()
                            {
                                mismatches += 1;
                                if mismatches <= 3 {
                                    eprintln!(
                                        "{order:?} seed {seed} step {step}: {at:?} vanilla {} ac {}",
                                        vanilla.name(at),
                                        ac.name(at)
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(
        mismatches, 0,
        "{mismatches} cell mismatches in {checked} edits"
    );
}
