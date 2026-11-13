use horizon_server_mods::shulker_fix::*;

fn carpet(size: i32) -> Settings {
    Settings {
        shulker_box_stack_size: size,
        ..Settings::default()
    }
}

fn mode(m: SignalMode) -> Settings {
    Settings {
        overstacked_shulker_signal_strength: m,
        ..carpet(64)
    }
}

fn empties(n: usize) -> Vec<Stack> {
    vec![Stack::empty(); n]
}

#[test]
fn defaults() {
    let s = Settings::default();
    assert_eq!(s.shulker_box_stack_size, 1);
    assert!(s.overstacked_minecart_slowdown);
    assert_eq!(s.overstacked_shulker_signal_strength, SignalMode::True);
}

#[test]
fn validator() {
    assert_eq!(parse_stackable_shulker_boxes("false"), Some(1));
    assert_eq!(parse_stackable_shulker_boxes("FaLsE"), Some(1));
    assert_eq!(parse_stackable_shulker_boxes("true"), Some(64));
    assert_eq!(parse_stackable_shulker_boxes("TRUE"), Some(64));
    assert_eq!(parse_stackable_shulker_boxes("64"), Some(64));
    assert_eq!(parse_stackable_shulker_boxes("0016"), Some(16));
    assert_eq!(parse_stackable_shulker_boxes("2"), Some(2));
    assert_eq!(parse_stackable_shulker_boxes("1"), None);
    assert_eq!(parse_stackable_shulker_boxes("0"), None);
    assert_eq!(parse_stackable_shulker_boxes("65"), None);
    assert_eq!(parse_stackable_shulker_boxes("+5"), None);
    assert_eq!(parse_stackable_shulker_boxes(" 5"), None);
    assert_eq!(parse_stackable_shulker_boxes(""), None);
    assert_eq!(parse_stackable_shulker_boxes("yes"), None);
    assert_eq!(parse_stackable_shulker_boxes("99999999999999999999"), None);
}

#[test]
fn max_stack_sizes() {
    assert_eq!(max_stack_size(&Stack::shulker(1), &carpet(1)), 1);
    assert_eq!(max_stack_size(&Stack::shulker(1), &carpet(64)), 64);
    assert_eq!(max_stack_size(&Stack::shulker(1), &carpet(16)), 16);
    let mut full = Stack::shulker(1);
    full.has_contents = true;
    assert_eq!(max_stack_size(&full, &carpet(64)), 1);
    let mut custom = Stack::shulker(1);
    custom.max_stack_size = 8;
    assert_eq!(max_stack_size(&custom, &carpet(1)), 8);
    assert_eq!(max_stack_size(&custom, &carpet(64)), 64);
    assert_eq!(max_stack_size(&Stack::of("minecraft:dirt", 3, 64), &carpet(64)), 64);
    assert_eq!(max_stack_size(&Stack::of("minecraft:ender_pearl", 3, 16), &carpet(64)), 16);
}

#[test]
fn components_compare_everything_but_count() {
    let a = Stack::shulker(3);
    let mut b = Stack::shulker(40);
    assert!(a.same_item_same_components(&b));
    b.other_components = "custom_name=x".into();
    assert!(!a.same_item_same_components(&b));
    let mut c = Stack::shulker(3);
    c.custom_data.push("k".into());
    assert!(!a.same_item_same_components(&c));
    assert!(!a.same_item_same_components(&Stack::of("minecraft:dirt", 3, 64)));
}

#[test]
fn prevention_and_contribution() {
    let s = carpet(64);
    assert!(is_hopper_stacking_prevented(&Stack::shulker(1), &s));
    assert!(!is_hopper_stacking_prevented(&Stack::of("minecraft:dirt", 1, 64), &s));
    let on = Settings {
        hopper_shulker_stacking: true,
        ..s
    };
    assert!(!is_hopper_stacking_prevented(&Stack::shulker(1), &on));

    let sh = Stack::shulker(20);
    assert_eq!(signal_strength_contribution(&sh, &mode(SignalMode::True)), 1);
    assert_eq!(signal_strength_contribution(&sh, &mode(SignalMode::Capped)), 1);
    assert_eq!(signal_strength_contribution(&sh, &mode(SignalMode::Normalized)), 20);
    assert_eq!(signal_strength_contribution(&sh, &mode(SignalMode::False)), 64);
    let pearl = Stack::of("minecraft:ender_pearl", 5, 16);
    assert_eq!(signal_strength_contribution(&pearl, &mode(SignalMode::Normalized)), 16);
}

#[test]
fn vanilla_comparator_oss() {
    // A hopper (5 slots) with 64 stacked shulker boxes in one slot.
    let mut h = empties(5);
    h[0] = Stack::shulker(64);
    assert_eq!(comparator_output_vanilla(&h, 64, false, &mode(SignalMode::True)), 180);
    assert_eq!(comparator_output_vanilla(&h, 64, false, &mode(SignalMode::Capped)), 15);
    assert_eq!(comparator_output_vanilla(&h, 64, false, &mode(SignalMode::Normalized)), 3);
    assert_eq!(comparator_output_vanilla(&h, 64, false, &mode(SignalMode::False)), 3);
    h[0] = Stack::shulker(32);
    assert_eq!(comparator_output_vanilla(&h, 64, false, &mode(SignalMode::Normalized)), 3);
    assert_eq!(comparator_output_vanilla(&h, 64, false, &mode(SignalMode::False)), 2);
    // Wrapped: vanilla's divisor min(container max, stack max).
    assert_eq!(comparator_output_vanilla(&h, 64, true, &mode(SignalMode::True)), 2);
    // Capping applies to the wrapped path too.
    h[0] = Stack::shulker(64);
    h[1] = Stack::shulker(64);
    let mut s = mode(SignalMode::Capped);
    s.shulker_box_stack_size = 1; // overstacked but not stackable: vanilla divisor 1
    assert_eq!(comparator_output_vanilla(&h, 64, true, &s), 15);
    assert_eq!(comparator_output_vanilla(&h, 64, true, &mode(SignalMode::True)), 6);
}

#[test]
fn vanilla_comparator_full_chest_is_897() {
    let c = vec![Stack::shulker(64); 27];
    assert_eq!(comparator_output_vanilla(&c, 99, false, &mode(SignalMode::True)), 897);
    assert_eq!(comparator_output_lithium(&c, 99, &mode(SignalMode::True)), 897);
    assert_eq!(comparator_output_lithium(&c, 99, &mode(SignalMode::Capped)), 15);
    assert_eq!(comparator_output_lithium(&c, 99, &mode(SignalMode::Normalized)), 15);
    assert_eq!(comparator_output_lithium(&c, 99, &mode(SignalMode::False)), 15);
}

#[test]
fn ordinary_items_and_empty() {
    let s = mode(SignalMode::True);
    let mut h = empties(5);
    assert_eq!(comparator_output_vanilla(&h, 64, false, &s), 0);
    assert_eq!(comparator_output_lithium(&h, 64, &s), 0);
    h[0] = Stack::of("minecraft:dirt", 64, 64);
    assert_eq!(comparator_output_vanilla(&h, 64, false, &s), 3);
    assert_eq!(comparator_output_lithium(&h, 64, &s), 3);
    h[0] = Stack::of("minecraft:dirt", 1, 64);
    assert_eq!(comparator_output_vanilla(&h, 64, false, &s), 1);
    // One item in a 27 slot chest.
    let mut c = empties(27);
    c[3] = Stack::of("minecraft:dirt", 1, 64);
    assert_eq!(comparator_output_vanilla(&c, 99, false, &s), 1);
    assert_eq!(comparator_output_lithium(&c, 99, &s), 1);
    // A container with max stack size 1 (vanilla path ignores it, Lithium does not).
    let one = vec![Stack::of("minecraft:dirt", 1, 64)];
    assert_eq!(comparator_output_vanilla(&one, 1, false, &s), 1);
    assert_eq!(comparator_output_vanilla(&one, 1, true, &s), 15);
    assert_eq!(comparator_output_lithium(&one, 1, &s), 15);
}

#[test]
fn float_rounding_matches_java() {
    // 9 full stacks of dirt in 27 slots: f = 9/27 in f32, times 14.
    let mut c = empties(27);
    for slot in c.iter_mut().take(9) {
        *slot = Stack::of("minecraft:dirt", 64, 64);
    }
    let s = mode(SignalMode::True);
    assert_eq!(comparator_output_vanilla(&c, 99, false, &s), 5);
    assert_eq!(comparator_output_lithium(&c, 99, &s), 5);
    // 3 of 5 hopper slots full: 0.6f * 14 = 8.4 -> 9.
    let mut h = empties(5);
    for slot in h.iter_mut().take(3) {
        *slot = Stack::of("minecraft:dirt", 64, 64);
    }
    assert_eq!(comparator_output_vanilla(&h, 64, false, &s), 9);
    // Pearls 15/16 in one hopper slot.
    let mut h = empties(5);
    h[0] = Stack::of("minecraft:ender_pearl", 15, 16);
    let f = (15.0f32 / 16.0) / 5.0;
    let expect = (f * 14.0).floor() as i32 + 1;
    assert_eq!(comparator_output_vanilla(&h, 64, false, &s), expect);
}

#[test]
fn minecart_slowdown_factor() {
    let mut c = empties(27);
    c[0] = Stack::shulker(64);
    // Rule on (default), mode True: signal 34.
    let s = mode(SignalMode::True);
    assert_eq!(minecart_slowdown(&c, 99, false, false, &s), 0.98f32 + (-19) as f32 * 0.001);
    // Capped: 15.
    let capped = mode(SignalMode::Capped);
    assert_eq!(minecart_slowdown(&c, 99, false, false, &capped), 0.98f32);
    // Rule off: wrapped, vanilla divisor 64 -> signal 1.
    let off = Settings {
        overstacked_minecart_slowdown: false,
        ..s
    };
    assert_eq!(minecart_slowdown(&c, 99, false, false, &off), 0.98f32 + 14.0 * 0.001);
    // Loot table: no content term. Water: times 0.95 at the end.
    assert_eq!(minecart_slowdown(&c, 99, true, false, &s), 0.98f32);
    assert_eq!(minecart_slowdown(&c, 99, true, true, &s), 0.98f32 * 0.95);
    let w = (0.98f32 + (-19) as f32 * 0.001) * 0.95;
    assert_eq!(minecart_slowdown(&c, 99, false, true, &s), w);
    // Empty cart: signal 0.
    assert_eq!(minecart_slowdown(&empties(27), 99, false, false, &s), 0.98f32 + 15.0 * 0.001);
}

#[test]
fn hopper_fullness() {
    let s = carpet(64);
    let ones = vec![Stack::shulker(1); 5];
    assert!(hopper_inventory_full(&ones, &s));
    assert!(container_full(&ones, &s));
    let on = Settings {
        hopper_shulker_stacking: true,
        ..s
    };
    assert!(!hopper_inventory_full(&ones, &on));
    assert!(!container_full(&ones, &on));
    // Not stackable at all: full either way.
    assert!(hopper_inventory_full(&ones, &carpet(1)));
    let mut with_empty = ones.clone();
    with_empty[4] = Stack::empty();
    assert!(!hopper_inventory_full(&with_empty, &s));
    assert!(!container_full(&with_empty, &s));
    let dirt = vec![Stack::of("minecraft:dirt", 64, 64); 5];
    assert!(hopper_inventory_full(&dirt, &s));
    assert!(container_full(&dirt, &s));
    let mut over = dirt.clone();
    over[0].count = 70;
    // inventoryFull wants count == max exactly; isFullContainer only count >= max.
    assert!(!hopper_inventory_full(&over, &s));
    assert!(container_full(&over, &s));
    over[0].count = 63;
    assert!(!container_full(&over, &s));
}

#[test]
fn merging_in_hoppers() {
    let s = carpet(64);
    let on = Settings {
        hopper_shulker_stacking: true,
        ..s
    };
    let dirt = Stack::of("minecraft:dirt", 10, 64);
    assert!(can_merge_items(&dirt, &Stack::of("minecraft:dirt", 5, 64), &s));
    assert!(!can_merge_items(&dirt, &Stack::of("minecraft:stone", 5, 64), &s));
    let mut over = dirt.clone();
    over.count = 65;
    assert!(!can_merge_items(&over, &Stack::of("minecraft:dirt", 5, 64), &s));
    assert!(!can_merge_items(&Stack::shulker(1), &Stack::shulker(1), &s));
    // The incoming shulker check ignores hopperShulkerStacking.
    assert!(!can_merge_items(&Stack::shulker(1), &Stack::shulker(1), &on));
    assert!(!can_merge_items(&dirt, &Stack::shulker(1), &on));
}

#[test]
fn add_item_fills_slots_in_order() {
    let s = carpet(64);
    let mut c = empties(5);
    c[0] = Stack::of("minecraft:dirt", 60, 64);
    let rest = add_item(&mut c, Stack::of("minecraft:dirt", 10, 64), &s);
    assert!(rest.is_empty());
    assert_eq!(c[0].count, 64);
    assert_eq!(c[1].count, 6);
    assert_eq!(c[1].item, "minecraft:dirt");

    // Shulkers never merge, each lands whole in an empty slot.
    let mut c = empties(2);
    c[0] = Stack::shulker(1);
    let rest = add_item(&mut c, Stack::shulker(3), &s);
    assert!(rest.is_empty());
    assert_eq!(c[0].count, 1);
    assert_eq!(c[1].count, 3);
    let rest = add_item(&mut c, Stack::shulker(2), &s);
    assert_eq!(rest.count, 2);
    assert_eq!(c[1].count, 3);
}

#[test]
fn hopper_picks_up_single_shulkers() {
    let single = Settings {
        hopper_collect_single_shulkers: true,
        ..carpet(64)
    };
    let mut c = empties(5);
    let mut e = Stack::shulker(5);
    let r = pick_up_item_entity(Collector::HopperBlock, &mut c, &mut e, &single);
    assert_eq!(r, PickUp { returned: true, entity_removed: false });
    assert_eq!(e.count, 4);
    assert_eq!(c[0].count, 1);
    assert!(c[0].shulker_box);

    // The hopper rule does not apply to minecarts: vanilla takes all 5.
    let mut c = empties(5);
    let mut e = Stack::shulker(5);
    let r = pick_up_item_entity(Collector::HopperMinecart, &mut c, &mut e, &single);
    assert_eq!(r, PickUp { returned: true, entity_removed: true });
    assert!(e.is_empty());
    assert_eq!(c[0].count, 5);

    // The last one removes the entity.
    let mut c = empties(5);
    let mut e = Stack::shulker(1);
    let r = pick_up_item_entity(Collector::HopperBlock, &mut c, &mut e, &single);
    assert_eq!(r, PickUp { returned: true, entity_removed: true });
    assert!(e.is_empty());

    // Full hopper: false, nothing changes.
    let mut c = vec![Stack::shulker(1); 5];
    let before = c.clone();
    let mut e = Stack::shulker(3);
    let r = pick_up_item_entity(Collector::HopperBlock, &mut c, &mut e, &single);
    assert_eq!(r, PickUp { returned: false, entity_removed: false });
    assert_eq!(e.count, 3);
    assert_eq!(c, before);
}

#[test]
fn minecart_picks_up_single_shulkers() {
    let single = Settings {
        minecart_collect_single_shulkers: true,
        ..carpet(64)
    };
    let mut c = empties(5);
    let mut e = Stack::shulker(5);
    let r = pick_up_item_entity(Collector::HopperMinecart, &mut c, &mut e, &single);
    assert_eq!(r, PickUp { returned: true, entity_removed: false });
    assert_eq!(e.count, 4);
    let mut c = empties(5);
    let mut e = Stack::shulker(5);
    let r = pick_up_item_entity(Collector::HopperBlock, &mut c, &mut e, &single);
    assert_eq!(r, PickUp { returned: true, entity_removed: true });
    // Not prevented (hopperShulkerStacking on): vanilla.
    let both = Settings {
        hopper_shulker_stacking: true,
        ..single
    };
    let mut c = empties(5);
    let mut e = Stack::shulker(5);
    let r = pick_up_item_entity(Collector::HopperMinecart, &mut c, &mut e, &both);
    assert_eq!(r, PickUp { returned: true, entity_removed: true });
    assert_eq!(c[0].count, 5);
}

#[test]
fn vanilla_pick_up_partial() {
    let s = carpet(64);
    let mut c = vec![Stack::of("minecraft:dirt", 60, 64)];
    let mut e = Stack::of("minecraft:dirt", 10, 64);
    let r = pick_up_item_entity(Collector::HopperBlock, &mut c, &mut e, &s);
    assert_eq!(r, PickUp { returned: false, entity_removed: false });
    assert_eq!(c[0].count, 64);
    assert_eq!(e.count, 6);
    // Dirt is never affected by the single rules.
    let single = Settings {
        hopper_collect_single_shulkers: true,
        ..s
    };
    let mut c = empties(1);
    let mut e = Stack::of("minecraft:dirt", 10, 64);
    let r = pick_up_item_entity(Collector::HopperBlock, &mut c, &mut e, &single);
    assert_eq!(r, PickUp { returned: true, entity_removed: true });
    assert_eq!(c[0].count, 10);
}

#[test]
fn lithium_single_moves() {
    let mut c = vec![Stack::shulker(1)];
    let mut t = Stack::shulker(2);
    for m in [SignalMode::True, SignalMode::Capped, SignalMode::Normalized] {
        assert!(!lithium_try_move_single_item(&mut c, &mut t, 64, &mode(m)));
    }
    assert_eq!((c[0].count, t.count), (1, 2));
    assert!(lithium_try_move_single_item(&mut c, &mut t, 64, &mode(SignalMode::False)));
    assert_eq!((c[0].count, t.count), (2, 1));
    // An empty slot always takes one.
    let mut c = vec![Stack::shulker(1), Stack::empty()];
    let mut t = Stack::shulker(2);
    assert!(lithium_try_move_single_item(&mut c, &mut t, 64, &mode(SignalMode::True)));
    assert_eq!((c[0].count, c[1].count, t.count), (1, 1, 1));
    assert!(c[1].shulker_box);
    // Ordinary items: container max counts.
    let mut c = vec![Stack::of("minecraft:dirt", 1, 64)];
    let mut t = Stack::of("minecraft:dirt", 5, 64);
    assert!(!lithium_try_move_single_item(&mut c, &mut t, 1, &mode(SignalMode::True)));
    assert!(lithium_try_move_single_item(&mut c, &mut t, 64, &mode(SignalMode::True)));
    assert_eq!((c[0].count, t.count), (2, 4));
    let mut c = vec![Stack::of("minecraft:dirt", 64, 64)];
    assert!(!lithium_try_move_single_item(&mut c, &mut t, 99, &mode(SignalMode::True)));
}

fn ent(stack: Stack) -> ItemEnt {
    ItemEnt {
        stack,
        pickup_delay: 10,
        age: 100,
        tick_count: 100,
        target: None,
        alive: true,
    }
}

#[test]
fn mergable() {
    let s = carpet(64);
    assert!(is_mergable(&ent(Stack::shulker(1)), &s));
    assert!(!is_mergable(&ent(Stack::shulker(1)), &carpet(1)));
    assert!(!is_mergable(&ent(Stack::shulker(64)), &s));
    let mut e = ent(Stack::of("minecraft:dirt", 1, 64));
    assert!(is_mergable(&e, &s));
    e.age = 6000;
    assert!(!is_mergable(&e, &s));
    e.age = -32768;
    assert!(!is_mergable(&e, &s));
    e.age = 5999;
    e.pickup_delay = 32767;
    assert!(!is_mergable(&e, &s));
    e.pickup_delay = 0;
    e.alive = false;
    assert!(!is_mergable(&e, &s));
}

#[test]
fn vanilla_entity_merge() {
    let s = carpet(64);
    let mut a = ent(Stack::of("minecraft:dirt", 10, 64));
    let mut b = ent(Stack::of("minecraft:dirt", 20, 64));
    a.pickup_delay = 40;
    b.age = 50;
    try_to_merge(&mut a, &mut b, &s);
    // other (20) is not smaller than this (10): this merges into other.
    assert_eq!(b.stack.count, 30);
    assert_eq!(a.stack.count, 0);
    assert!(!a.alive && b.alive);
    assert_eq!(b.pickup_delay, 40);
    assert_eq!(b.age, 50);

    let mut a = ent(Stack::of("minecraft:dirt", 20, 64));
    let mut b = ent(Stack::of("minecraft:dirt", 10, 64));
    try_to_merge(&mut a, &mut b, &s);
    assert_eq!((a.stack.count, b.stack.count), (30, 0));
    assert!(a.alive && !b.alive);

    // Too many together: no merge.
    let mut a = ent(Stack::shulker(48));
    let mut b = ent(Stack::shulker(32));
    try_to_merge(&mut a, &mut b, &s);
    assert_eq!((a.stack.count, b.stack.count), (48, 32));

    // Different owners: no merge.
    let mut a = ent(Stack::of("minecraft:dirt", 1, 64));
    let mut b = ent(Stack::of("minecraft:dirt", 1, 64));
    b.target = Some(7);
    try_to_merge(&mut a, &mut b, &s);
    assert_eq!((a.stack.count, b.stack.count), (1, 1));
}

#[test]
fn legacy_entity_merge() {
    let s = Settings {
        legacy_shulker_item_merging: true,
        ..carpet(64)
    };
    let mut a = ent(Stack::shulker(48));
    let mut b = ent(Stack::shulker(32));
    a.tick_count = 500;
    b.tick_count = 30;
    b.pickup_delay = 99;
    b.age = 7;
    try_to_merge(&mut a, &mut b, &s);
    assert_eq!((a.stack.count, b.stack.count), (64, 16));
    assert!(a.alive && b.alive);
    assert_eq!(a.tick_count, 30);
    assert_eq!(a.pickup_delay, 99);
    assert_eq!(a.age, 7);
    assert_eq!(b.tick_count, 30);

    // Always into `this`, even when it is the smaller one.
    let mut a = ent(Stack::shulker(10));
    let mut b = ent(Stack::shulker(20));
    try_to_merge(&mut a, &mut b, &s);
    assert_eq!((a.stack.count, b.stack.count), (30, 0));
    assert!(a.alive && !b.alive);

    // `this` already full: falls through to vanilla (64 + 5 > 64: nothing).
    let mut a = ent(Stack::shulker(64));
    let mut b = ent(Stack::shulker(5));
    try_to_merge(&mut a, &mut b, &s);
    assert_eq!((a.stack.count, b.stack.count), (64, 5));

    // Stack size 16: the cap is min(max, 64).
    let s16 = Settings {
        shulker_box_stack_size: 16,
        ..s
    };
    let mut a = ent(Stack::shulker(10));
    let mut b = ent(Stack::shulker(10));
    try_to_merge(&mut a, &mut b, &s16);
    assert_eq!((a.stack.count, b.stack.count), (16, 4));

    // Not stackable (max 1): vanilla.
    let mut a = ent(Stack::shulker(1));
    let mut b = ent(Stack::shulker(1));
    try_to_merge(&mut a, &mut b, &Settings { shulker_box_stack_size: 1, ..s });
    assert_eq!((a.stack.count, b.stack.count), (1, 1));

    // Ordinary items: vanilla even with the rule.
    let mut a = ent(Stack::of("minecraft:dirt", 48, 64));
    let mut b = ent(Stack::of("minecraft:dirt", 32, 64));
    try_to_merge(&mut a, &mut b, &s);
    assert_eq!((a.stack.count, b.stack.count), (48, 32));
}

#[test]
fn network_sync() {
    let s = Settings {
        client_shulker_sync: true,
        ..carpet(64)
    };
    let st = Stack::shulker(10);
    let enc = encode_for_network(&st, &s);
    assert_eq!(enc.count, 10);
    assert_eq!(enc.max_stack_size, 64);
    assert_eq!(enc.default_max_stack_size, 1);
    assert_eq!(enc.custom_data, vec![FAKE_MAX_MARKER.to_owned()]);
    // Encoding twice changes nothing more.
    assert_eq!(encode_for_network(&enc, &s), enc);

    // Decoding on a Carpet side restores the stack.
    assert_eq!(decode_from_network(&enc, &s), st);
    // Decoding where shulkers do not stack caps the count to 1.
    let plain = decode_from_network(&enc, &carpet(1));
    assert_eq!(plain.count, 1);
    assert_eq!(plain.max_stack_size, 1);
    assert!(plain.custom_data.is_empty());

    // Other custom data is kept, in order.
    let mut tagged = Stack::shulker(10);
    tagged.custom_data.push("mine".into());
    let enc = encode_for_network(&tagged, &s);
    assert_eq!(enc.custom_data, vec!["mine".to_owned(), FAKE_MAX_MARKER.to_owned()]);
    assert_eq!(decode_from_network(&enc, &s), tagged);

    // Not overstacked, rule off, or a custom max: unchanged.
    assert_eq!(encode_for_network(&Stack::shulker(1), &s), Stack::shulker(1));
    assert_eq!(encode_for_network(&st, &carpet(64)), st);
    let mut custom = Stack::shulker(10);
    custom.max_stack_size = 4;
    assert_eq!(encode_for_network(&custom, &s), custom);
    // Any overstacked item, not only shulkers.
    let dirt = Stack::of("minecraft:dirt", 100, 64);
    let enc = encode_for_network(&dirt, &s);
    assert_eq!(enc.max_stack_size, 64);
    assert_eq!(enc.custom_data, vec![FAKE_MAX_MARKER.to_owned()]);
    assert_eq!(decode_from_network(&enc, &s).count, 64);
    // Decoding without the marker: unchanged.
    assert_eq!(decode_from_network(&st, &s), st);
}
