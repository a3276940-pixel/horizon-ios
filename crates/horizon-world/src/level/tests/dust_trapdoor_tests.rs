//! Carpet TIS Addition `dustTrapdoorReintroduced` (`RedstoneWireBlockMixin`): `getConnectingSide`
//! stops counting a trapdoor as a block wire can climb onto, and `updateShape`'s down face
//! never breaks the wire (`canSurviveOn` read as true).
//!
//! The shape updates are called directly (`redstone_wire_update_shape`), with the neighbour
//! the update comes from, so each test is one `updateShape` call.
use super::*;

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn trapdoor(w: &World, open: bool, half: &str) -> BlockStateId {
    w.id(
        "oak_trapdoor",
        &[
            ("half", half),
            ("open", if open { "true" } else { "false" }),
            ("facing", "north"),
        ],
    )
}

/// `updateShape` of `state` at `pos` for the neighbour at `npos` (`direction` from `pos`).
fn update_shape(
    w: &mut World,
    state: BlockStateId,
    pos: BlockPos,
    direction: Direction,
    npos: BlockPos,
) -> BlockStateId {
    let nstate = w.get(npos);
    let sim = w.f.behaviours.sim(&mut w.level, &mut w.ticks);
    sim.redstone_wire_update_shape(state, pos, direction, npos, nstate)
}

fn property(w: &World, state: BlockStateId, key: &str) -> String {
    let b = w.b();
    let key = match key {
        "east" => b.props.east,
        _ => b.props.west,
    };
    b.table.text(state, key).to_owned()
}

/// A wire at (0,1,0), a trapdoor east of it at (1,1,0) and a wire on top of the trapdoor
/// (1,2,0); the wire at (0,1,0) is told its east neighbour changed: its east connection.
fn east_beside_trapdoor(rule: bool, open: bool, half: &str) -> Option<String> {
    let mut w = World::new(fixture()?);
    w.level.dust_trapdoor = rule;
    w.floor(0, 10, "stone");
    let wire = w.id("redstone_wire", &[]);
    w.put(p(0, 1, 0), wire);
    w.put(p(1, 1, 0), trapdoor(&w, open, half));
    w.put(p(1, 2, 0), wire);
    let shaped = update_shape(&mut w, wire, p(0, 1, 0), Direction::East, p(1, 1, 0));
    Some(property(&w, shaped, "east"))
}

#[test]
fn wire_climbs_onto_a_trapdoor_unless_the_rule_is_on() {
    for open in [false, true] {
        let Some(off) = east_beside_trapdoor(false, open, "bottom") else {
            return;
        };
        assert!(
            off == "side" || off == "up",
            "vanilla: the wire connects to the wire above the trapdoor (open={open}), got {off}"
        );
        assert_eq!(
            east_beside_trapdoor(true, open, "bottom").unwrap(),
            "none",
            "with dustTrapdoorReintroduced the trapdoor is no step (open={open})"
        );
    }
}

#[test]
fn the_rule_leaves_other_steps_alone() {
    // A wire on a full block one step up: connected both ways (the clause is only the trapdoor's).
    for rule in [false, true] {
        let Some(mut w) = fixture().map(World::new) else {
            return;
        };
        w.level.dust_trapdoor = rule;
        w.floor(0, 10, "stone");
        let wire = w.id("redstone_wire", &[]);
        let stone = w.id("stone", &[]);
        w.put(p(0, 1, 0), wire);
        w.put(p(1, 1, 0), stone);
        w.put(p(1, 2, 0), wire);
        let shaped = update_shape(&mut w, wire, p(0, 1, 0), Direction::East, p(1, 1, 0));
        let east = property(&w, shaped, "east");
        assert!(east == "side" || east == "up", "rule={rule}: {east}");
        // And a wire beside a wire connects as always.
        w.put(p(-1, 1, 0), wire);
        let shaped = update_shape(&mut w, wire, p(0, 1, 0), Direction::West, p(-1, 1, 0));
        assert_eq!(property(&w, shaped, "west"), "side", "rule={rule}");
    }
}

/// A wire at (0,2,0) on a trapdoor (0,1,0) of `half`/`open`: `updateShape` from below.
fn wire_on_trapdoor_after_update(rule: bool, open: bool, half: &str) -> Option<String> {
    let mut w = World::new(fixture()?);
    w.level.dust_trapdoor = rule;
    w.floor(0, 10, "stone");
    let wire = w.id("redstone_wire", &[]);
    w.put(p(0, 1, 0), trapdoor(&w, open, half));
    w.put(p(0, 2, 0), wire);
    let shaped = update_shape(&mut w, wire, p(0, 2, 0), Direction::Down, p(0, 1, 0));
    Some(w.f.registry.state(shaped).unwrap().name.clone())
}

#[test]
fn wire_on_a_trapdoor_survives_updates_from_below_only_with_the_rule() {
    for open in [false, true] {
        let Some(vanilla) = wire_on_trapdoor_after_update(false, open, "bottom") else {
            return;
        };
        assert!(
            !vanilla.contains("redstone_wire"),
            "vanilla: the wire cannot stand on a bottom trapdoor (open={open}), got {vanilla}"
        );
        let with_rule = wire_on_trapdoor_after_update(true, open, "bottom").unwrap();
        assert!(
            with_rule.contains("redstone_wire"),
            "dustTrapdoorReintroduced: the wire ignores updates from below (open={open}), got {with_rule}"
        );
    }
}

#[test]
fn wire_on_air_ignores_the_update_from_below_with_the_rule() {
    // The mod reads `canRunOnTop` as true whatever is below, so even air under the wire
    // leaves it standing when the update comes from below.
    for rule in [false, true] {
        let Some(mut w) = fixture().map(World::new) else {
            return;
        };
        w.level.dust_trapdoor = rule;
        w.floor(0, 10, "stone");
        let wire = w.id("redstone_wire", &[]);
        w.put(p(0, 2, 0), wire);
        let shaped = update_shape(&mut w, wire, p(0, 2, 0), Direction::Down, p(0, 1, 0));
        let stays =
            w.f.registry
                .state(shaped)
                .unwrap()
                .name
                .contains("redstone_wire");
        assert_eq!(stays, rule, "rule={rule}");
    }
}
