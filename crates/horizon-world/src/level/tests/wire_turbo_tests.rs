//! Carpet's `fastRedstoneDust` (`redstone/wire_turbo.rs`): the wire rules with the
//! turbo on (alone and alongside Alternate Current), the support-pop handling and
//! equality of the final powers with the vanilla evaluator on random circuits.
use super::*;
use horizon_server_mods::active::AcUpdateOrder;

const CONFIGS: [Option<AcUpdateOrder>; 2] = [None, Some(AcUpdateOrder::HorizontalFirstOutward)];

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
fn turbo_line_decays_and_switches_off() {
    for ac in CONFIGS {
        let mut w = world!();
        w.level.ac = ac;
        w.level.fast_redstone_dust = true;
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
            assert_eq!(power(&w, p(x, 1, 0)), (16 - x).max(0), "{ac:?} x={x}");
        }
        w.set(p(0, 1, 0), air);
        for x in 1..=20 {
            assert_eq!(power(&w, p(x, 1, 0)), 0, "{ac:?} off x={x}");
        }
        // Source placed after the dust.
        w.set(p(0, 1, 0), block);
        for x in 1..=20 {
            assert_eq!(power(&w, p(x, 1, 0)), (16 - x).max(0), "{ac:?} on x={x}");
        }
    }
}

#[test]
fn turbo_loops_do_not_hold_power() {
    for ac in CONFIGS {
        let mut w = world!();
        w.level.ac = ac;
        w.level.fast_redstone_dust = true;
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
        assert!(ring.iter().all(|&pos| power(&w, pos) == 0), "{ac:?} idle");
        w.set(p(0, 1, 1), block);
        assert_eq!(power(&w, p(1, 1, 1)), 15);
        assert!(ring.iter().any(|&pos| power(&w, pos) > 0));
        w.set(p(0, 1, 1), air);
        assert!(
            ring.iter().all(|&pos| power(&w, pos) == 0),
            "{ac:?} loop kept power"
        );
    }
}

#[test]
fn turbo_dust_climbs_and_descends() {
    for ac in CONFIGS {
        let mut w = world!();
        w.level.ac = ac;
        w.level.fast_redstone_dust = true;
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
        assert_eq!(power(&w, p(1, 1, 0)), 15, "{ac:?}");
        assert_eq!(power(&w, p(2, 2, 0)), 14, "{ac:?}");
        assert_eq!(power(&w, p(3, 2, 0)), 13, "{ac:?}");
        assert_eq!(power(&w, p(4, 1, 0)), 12, "{ac:?}");
        w.set(p(0, 1, 0), air);
        assert_eq!(power(&w, p(1, 1, 0)), 0, "{ac:?}");
        assert_eq!(power(&w, p(2, 2, 0)), 0, "{ac:?}");
        assert_eq!(power(&w, p(4, 1, 0)), 0, "{ac:?}");
        // A conductor on top of the lower dust cuts the climb.
        w.set(p(0, 1, 0), block);
        assert_eq!(power(&w, p(2, 2, 0)), 14, "{ac:?}");
        w.set(p(1, 2, 0), stone);
        assert_eq!(power(&w, p(2, 2, 0)), 0, "{ac:?} cut");
        assert_eq!(power(&w, p(4, 1, 0)), 0, "{ac:?} cut");
    }
}

#[test]
fn turbo_wire_pops_when_support_is_removed() {
    for ac in CONFIGS {
        let mut w = world!();
        w.level.ac = ac;
        w.level.fast_redstone_dust = true;
        w.floor(0, 10, "stone");
        let (dust, air) = (w.id("redstone_wire", &[]), w.b().air());
        let pos = p(2, 1, 2);
        w.set(pos, dust);
        assert!(w.name(pos).starts_with("redstone_wire"));
        w.set(p(2, 0, 2), air);
        assert_eq!(w.get(pos), air, "{ac:?}: pops when support goes");
        let dropped = w.level.events.iter().any(
            |e| matches!(e, LevelEvent::DropResources { pos: dropped, .. } if *dropped == pos),
        );
        assert!(dropped, "{ac:?}: the popped wire drops");
    }
    // A wire reached as a neighbour during a turbo walk is popped by identifyNode when it
    // has lost its support behind the walk's back.
    let mut w = world!();
    w.level.fast_redstone_dust = true;
    w.floor(0, 10, "stone");
    let (dust, block, air) = (
        w.id("redstone_wire", &[]),
        w.id("redstone_block", &[]),
        w.b().air(),
    );
    w.set(p(0, 1, 0), dust);
    // Written without updates: (1,1,0) has no support below (air at (1,0,0)).
    w.put(p(1, 0, 0), air);
    w.put(p(1, 1, 0), dust);
    w.set(p(-1, 1, 0), block);
    assert_eq!(power(&w, p(0, 1, 0)), 15);
    assert_eq!(
        w.get(p(1, 1, 0)),
        air,
        "the unsupported neighbour wire is popped by the walk"
    );
    let dropped = w.level.events.iter().any(
        |e| matches!(e, LevelEvent::DropResources { pos: dropped, .. } if *dropped == p(1, 1, 0)),
    );
    assert!(dropped, "the popped neighbour wire drops");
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

/// Random edits on a 7x7 two-level grid of dust, stone, glass and redstone blocks: after
/// every edit the turbo's wires equal those of the plain evaluator (with and without AC).
#[test]
fn turbo_matches_vanilla_on_random_wire_circuits() {
    let Some(f) = fixture() else { return };
    let mut checked = 0;
    for (config, ac) in CONFIGS.into_iter().enumerate() {
        for seed in 0..10u64 {
            let mut plain = World::new(f);
            let mut turbo = World::new(f);
            plain.level.ac = ac;
            turbo.level.ac = ac;
            turbo.level.fast_redstone_dust = true;
            for w in [&mut plain, &mut turbo] {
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
            let mut rng = Lcg(seed * 13 + config as u64 * 1000 + 1);
            for step in 0..40 {
                let pos = p(
                    rng.next(7) as i32,
                    1 + rng.next(2) as i32,
                    rng.next(7) as i32,
                );
                let mut kind = kinds[rng.next(kinds.len() as u64) as usize];
                // Dust only goes on air above a sturdy full block, as in `ac_tests`.
                let below = plain.name(p(pos.x, pos.y - 1, pos.z));
                if kind == "redstone_wire"
                    && !(plain.name(pos).starts_with("air")
                        && (below.starts_with("stone") || below.starts_with("redstone_block")))
                {
                    kind = "air";
                }
                for w in [&mut plain, &mut turbo] {
                    let state = w.id(kind, &[]);
                    w.set(pos, state);
                }
                checked += 1;
                for x in 0..7 {
                    for y in 1..3 {
                        for z in 0..7 {
                            let at = p(x, y, z);
                            if power(&plain, at) != power(&turbo, at)
                                || plain.name(at).split('[').next()
                                    != turbo.name(at).split('[').next()
                            {
                                panic!(
                                    "{ac:?} seed {seed} step {step} ({kind} at {pos:?}): {at:?} plain {} turbo {}",
                                    plain.name(at),
                                    turbo.name(at)
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 0);
}
