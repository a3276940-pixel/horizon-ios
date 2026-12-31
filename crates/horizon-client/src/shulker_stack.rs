//! Carpet's `stackableShulkerBoxes`, ShulkerFix (`horizon_server_mods::shulker_fix`) and
//! Servux's `stackable_shulkers` tweaks as the game's item code sees them: the rule values in
//! force, and `ItemStack` converted to the mods' model. Every helper is vanilla's answer while
//! both mods' shulker stacking is off.

use crate::items::ItemStack;
use horizon_protocol::item::{Component, Stack as WireStack, component};
use horizon_server_mods::{active, shulker_fix};
use horizon_world::nbt::{Compound, JavaString, Tag};

/// The ShulkerFix / Carpet values in force (vanilla's by default).
pub fn settings() -> shulker_fix::Settings {
    active::get().shulker
}

/// `ItemStack.getItem() instanceof BlockItem && block instanceof ShulkerBoxBlock`.
pub fn is_shulker_item(item: &str) -> bool {
    item.strip_prefix("minecraft:")
        .is_some_and(|n| n == "shulker_box" || n.ends_with("_shulker_box"))
}

/// `stack.getOrDefault(CONTAINER, EMPTY).nonEmptyItems().findAny().isPresent()`.
pub fn has_contents(stack: &ItemStack) -> bool {
    stack.data().is_some_and(|d| !d.container.is_empty())
}

/// A shulker box item stack without contents: the only stacks Servux's `stackable_shulkers`
/// raises the max stack size of.
pub fn is_empty_shulker(stack: &ItemStack) -> bool {
    is_shulker_item(&stack.item) && !has_contents(stack)
}

/// The stack in `shulker_fix`'s model, for the functions that only read its scalars
/// (`max_stack_size`, `signal_strength_contribution`, `is_hopper_stacking_prevented`, ...).
/// `default_max` is the item's own max stack size, `base` the stack's (component or item).
pub fn light(stack: &ItemStack, default_max: u32, base: u32) -> shulker_fix::Stack {
    shulker_fix::Stack {
        item: stack.item.to_string(),
        count: stack.count as i32,
        shulker_box: is_shulker_item(&stack.item),
        default_max_stack_size: default_max as i32,
        max_stack_size: base as i32,
        has_contents: has_contents(stack),
        custom_data: Vec::new(),
        other_components: String::new(),
    }
}

/// `ItemStack.getMaxStackSize()` with Carpet's and Servux's mixins: `base` is what vanilla
/// answers. Servux raises an empty shulker box stack to `stackable_shulkers_count` even when
/// Carpet's `stackableShulkerBoxes` is off; when both apply, the larger limit wins.
pub fn effective_max(stack: &ItemStack, base: u32) -> u32 {
    let rules = active::get();
    let s = rules.shulker;
    let max = if s.shulker_box_stack_size > 1 && is_shulker_item(&stack.item) {
        shulker_fix::max_stack_size(&light(stack, base, base), &s).max(1) as u32
    } else {
        base
    };
    if rules.servux_stackable_shulkers && is_empty_shulker(stack) {
        let count = u32::try_from(rules.servux_stackable_shulkers_count)
            .unwrap_or(1)
            .clamp(1, 99);
        max.max(count)
    } else {
        max
    }
}

/// `Util.isHopperStackingPrevented` for a stack slot: with the rule off this is false so
/// vanilla's paths stay as they were.
pub fn stacking_blocked(stack: &ItemStack) -> bool {
    let s = settings();
    s.shulker_box_stack_size > 1
        && shulker_fix::is_hopper_stacking_prevented(&light(stack, 1, 1), &s)
}

/// Servux `stackable_shulkers_fix` in force (`stackable_shulkers && stackable_shulkers_fix`).
pub fn servux_fix_active() -> bool {
    let rules = active::get();
    rules.servux_stackable_shulkers && rules.servux_stackable_shulkers_fix
}

/// Servux's `MixinHopperBlockEntity` fullness wrappers (`isFull` wraps a shulker box's max
/// count to its own count, `isInventoryFull` to 1): a slot holding a shulker box counts as
/// full, so a hopper does not move items into or out of it. Empty slots stay not full.
pub fn servux_full(stack: &ItemStack) -> bool {
    stack.count > 0 && is_shulker_item(&stack.item) && servux_fix_active()
}

/// Whether a hopper slot holding `stack` counts as full: ShulkerFix's
/// `isHopperStackingPrevented` (hopper stacking off) or Servux's `stackable_shulkers_fix`.
pub fn hopper_slot_full(stack: &ItemStack) -> bool {
    stacking_blocked(stack) || servux_full(stack)
}

/// `HopperBlockEntity.canMergeItems(existing, incoming)`'s ShulkerFix and Servux clauses:
/// false when `existing` is a shulker box (hopper stacking off), `incoming` is one, or
/// Servux's fix is active and either stack is a shulker box.
pub fn hopper_merge_blocked(existing: &ItemStack, incoming: &ItemStack) -> bool {
    let rules = active::get();
    let s = rules.shulker;
    let shulker_fix_blocked = s.shulker_box_stack_size > 1
        && (shulker_fix::is_hopper_stacking_prevented(&light(existing, 1, 1), &s)
            || is_shulker_item(&incoming.item));
    if shulker_fix_blocked {
        return true;
    }
    rules.servux_stackable_shulkers
        && rules.servux_stackable_shulkers_fix
        && (is_shulker_item(&existing.item) || is_shulker_item(&incoming.item))
}

/// The comparator output of a container (`getRedstoneSignalFromContainer` with ShulkerFix)
/// over `slots` (empty ones as `None`); `base` gives a stack's vanilla max. None while the
/// rule is off: the caller keeps its vanilla arithmetic. `wrapped` is a minecart's
/// `overstackedMinecartSlowdown = false` wrapper.
pub fn comparator_signal<'a>(
    slots: impl Iterator<Item = Option<&'a ItemStack>>,
    base: impl Fn(&ItemStack) -> u32,
    container_max: i32,
    wrapped: bool,
) -> Option<i32> {
    let s = settings();
    if s.shulker_box_stack_size <= 1 {
        return None;
    }
    let models: Vec<shulker_fix::Stack> = slots
        .map(|slot| match slot {
            Some(stack) => {
                let b = base(stack);
                light(stack, b, b)
            }
            None => shulker_fix::Stack::empty(),
        })
        .collect();
    Some(shulker_fix::comparator_output_vanilla(
        &models,
        container_max,
        wrapped,
        &s,
    ))
}

/// ShulkerFix `clientShulkerSync`: an empty shulker box stack over the item's limit of 1 carries
/// the rule's max stack size and the fake marker in `custom_data` on the wire, so a client
/// renders and splits it; [`decode_client_shulker_sync`] strips both again. With the rule off
/// (or anything but an empty shulker box stack) nothing changes.
pub fn encode_client_shulker_sync(stack: &ItemStack, wire: &mut WireStack) {
    let s = settings();
    if !s.client_shulker_sync || s.shulker_box_stack_size <= 1 {
        return;
    }
    if !is_shulker_item(&stack.item) || has_contents(stack) || stack.count <= 1 {
        return;
    }
    let data = stack.data();
    if data.is_some_and(|d| {
        d.other("minecraft:max_stack_size").is_some()
            || d.other("!minecraft:max_stack_size").is_some()
            || d.other("!minecraft:custom_data").is_some()
    }) {
        return;
    }
    let marker = JavaString::from(shulker_fix::FAKE_MAX_MARKER);
    let mut map = match data.and_then(|d| d.other("minecraft:custom_data")) {
        Some(Tag::Compound(map)) if !map.contains_key(&marker) => map.clone(),
        Some(Tag::Compound(_)) => return,
        Some(_) => return,
        None => Compound::new(),
    };
    map.insert(marker, Tag::Byte(1));
    let max = shulker_fix::max_stack_size(&light(stack, 1, 1), &s);
    wire.added
        .retain(|(kind, _)| *kind != component::MAX_STACK_SIZE && *kind != component::CUSTOM_DATA);
    wire.removed
        .retain(|kind| *kind != component::MAX_STACK_SIZE && *kind != component::CUSTOM_DATA);
    wire.added
        .push((component::MAX_STACK_SIZE, Component::Int(max)));
    wire.added
        .push((component::CUSTOM_DATA, Component::Nbt(Tag::Compound(map))));
    wire.wire = Default::default();
}

/// The receive side of `clientShulkerSync`: a shulker box stack carrying the fake marker loses
/// it and its fake max stack size, and its count is clamped to what the rules allow.
pub fn decode_client_shulker_sync(stack: &mut ItemStack) {
    let s = settings();
    if !s.client_shulker_sync || !is_shulker_item(&stack.item) {
        return;
    }
    let marker = JavaString::from(shulker_fix::FAKE_MAX_MARKER);
    let map = match stack.data().and_then(|d| d.other("minecraft:custom_data")) {
        Some(Tag::Compound(map)) if map.contains_key(&marker) => {
            let mut map = map.clone();
            map.remove(&marker);
            map
        }
        _ => return,
    };
    let max = shulker_fix::max_stack_size(&light(stack, 1, 1), &s).max(1) as u32;
    let data = stack.data_mut();
    data.set_other(
        "minecraft:custom_data",
        (!map.is_empty()).then_some(Tag::Compound(map)),
    );
    data.set_other("minecraft:max_stack_size", None);
    data.wire = Default::default();
    stack.count = stack.count.min(max);
    stack.tidy();
}

/// `active` is process-wide: tests that set it take this lock.
#[cfg(test)]
pub(crate) static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_server_mods::active::{self, ActiveRules};

    #[test]
    fn rule_values_drive_the_helpers() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let before = active::get();
        let empty = ItemStack::new("minecraft:shulker_box", 1);
        let mut full = empty.clone();
        full.data_mut()
            .container
            .push((0, ItemStack::new("minecraft:dirt", 1)));
        let dirt = ItemStack::new("minecraft:dirt", 1);
        active::set(ActiveRules::default());
        assert_eq!(effective_max(&empty, 1), 1);
        assert!(!hopper_merge_blocked(&empty, &empty));
        assert_eq!(
            comparator_signal([Some(&empty)].into_iter(), |_| 1, 99, false),
            None
        );
        let mut rules = ActiveRules::default();
        rules.shulker.shulker_box_stack_size = 64;
        active::set(rules);
        assert_eq!(effective_max(&empty, 1), 64);
        assert_eq!(effective_max(&full, 1), 1);
        assert_eq!(effective_max(&dirt, 64), 64);
        assert!(hopper_merge_blocked(&empty, &empty));
        assert!(hopper_merge_blocked(&dirt, &empty));
        assert!(!hopper_merge_blocked(&dirt, &dirt));
        assert!(stacking_blocked(&full));
        // `true` signal mode: a stack of 64 boxes counts as one in 27 slots.
        let mut stack = empty.clone();
        stack.count = 64;
        let slots: Vec<Option<&ItemStack>> = std::iter::once(Some(&stack))
            .chain((0..26).map(|_| None))
            .collect();
        let vanilla = shulker_fix::comparator_output_vanilla(
            &[light(&stack, 1, 1)]
                .into_iter()
                .chain((0..26).map(|_| shulker_fix::Stack::empty()))
                .collect::<Vec<_>>(),
            99,
            false,
            &rules.shulker,
        );
        assert_eq!(
            comparator_signal(slots.into_iter(), |_| 1, 99, false),
            Some(vanilla)
        );
        active::set(before);
    }

    /// Values read from the Fabric oracle (Carpet stackableShulkerBoxes 64, ShulkerFix defaults,
    /// Lithium): comparator `OutputSignal` for empty shulker boxes in one slot.
    #[test]
    fn comparator_outputs_match_the_oracle() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let before = active::get();
        let mut rules = ActiveRules::default();
        rules.shulker.shulker_box_stack_size = 64;
        active::set(rules);
        let signal = |count: u32, slots: usize| {
            let mut stack = ItemStack::new("minecraft:shulker_box", count);
            stack.tidy();
            let cells: Vec<Option<&ItemStack>> =
                (0..slots).map(|i| (i == 0).then_some(&stack)).collect();
            comparator_signal(cells.into_iter(), |_| 1, 99, false)
        };
        // A chest (27 slots) with one slot of 1, 16 and 64 boxes.
        assert_eq!(signal(1, 27), Some(1));
        assert_eq!(signal(16, 27), Some(9));
        assert_eq!(signal(64, 27), Some(34));
        // A hopper minecart (5 slots) with 64.
        assert_eq!(signal(64, 5), Some(180));
        // 27 slots of 64: not capped to 15 in the default `true` mode.
        let stack = ItemStack::new("minecraft:shulker_box", 64);
        let full: Vec<Option<&ItemStack>> = (0..27).map(|_| Some(&stack)).collect();
        assert_eq!(
            comparator_signal(full.into_iter(), |_| 1, 99, false),
            Some(897)
        );
        // `/give shulker_box 64` is one stack; a box with contents is a stack of one.
        assert_eq!(effective_max(&stack, 1), 64);
        // Hopper slots: a hopper never stacks boxes onto each other.
        assert!(hopper_merge_blocked(&stack, &stack));
        active::set(before);
    }

    #[test]
    fn servux_stackable_shulkers_sets_empty_shulker_max() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let before = active::get();
        let empty = ItemStack::new("minecraft:shulker_box", 1);
        let mut full = empty.clone();
        full.data_mut()
            .container
            .push((0, ItemStack::new("minecraft:dirt", 1)));
        let dirt = ItemStack::new("minecraft:dirt", 64);
        let mut rules = ActiveRules::default();
        rules.servux_stackable_shulkers = true;
        rules.servux_stackable_shulkers_count = 64;
        active::set(rules);
        assert_eq!(effective_max(&empty, 1), 64);
        assert_eq!(effective_max(&full, 1), 1);
        assert_eq!(effective_max(&dirt, 64), 64);
        // The configured count raises the normal max and never lowers it.
        rules.servux_stackable_shulkers_count = 16;
        active::set(rules);
        assert_eq!(effective_max(&empty, 1), 16);
        assert_eq!(effective_max(&empty, 32), 32);
        // Carpet's rule and Servux's combine: the larger limit wins.
        rules.servux_stackable_shulkers_count = 32;
        rules.shulker.shulker_box_stack_size = 8;
        active::set(rules);
        assert_eq!(effective_max(&empty, 1), 32);
        rules.shulker.shulker_box_stack_size = 64;
        active::set(rules);
        assert_eq!(effective_max(&empty, 1), 64);
        assert_eq!(effective_max(&full, 1), 1);
        // Servux off: only Carpet's rule counts.
        rules.servux_stackable_shulkers = false;
        rules.servux_stackable_shulkers_count = 64;
        rules.shulker.shulker_box_stack_size = 8;
        active::set(rules);
        assert_eq!(effective_max(&empty, 1), 8);
        active::set(before);
    }

    #[test]
    fn servux_fix_blocks_hopper_slots_and_merging() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let before = active::get();
        let empty = ItemStack::new("minecraft:shulker_box", 1);
        let mut full = empty.clone();
        full.data_mut()
            .container
            .push((0, ItemStack::new("minecraft:dirt", 1)));
        let dirt = ItemStack::new("minecraft:dirt", 1);

        // Enabled with fix (Servux's default fix setting): shulker slots count full and
        // shulker boxes never merge in hoppers.
        let mut rules = ActiveRules::default();
        rules.servux_stackable_shulkers = true;
        rules.servux_stackable_shulkers_count = 64;
        rules.servux_stackable_shulkers_fix = true;
        active::set(rules);
        assert!(servux_fix_active());
        assert!(servux_full(&empty));
        assert!(servux_full(&full));
        assert!(!servux_full(&dirt));
        assert!(hopper_slot_full(&empty));
        assert!(hopper_slot_full(&full));
        assert!(!hopper_slot_full(&dirt));
        // ShulkerFix's own rule stays off with Carpet off; only the Servux predicate acts.
        assert!(!stacking_blocked(&empty));
        assert!(hopper_merge_blocked(&empty, &empty));
        assert!(hopper_merge_blocked(&empty, &dirt));
        assert!(hopper_merge_blocked(&dirt, &empty));
        assert!(!hopper_merge_blocked(&dirt, &dirt));

        // Fix off: vanilla merging with the overridden max count; slots count full only by
        // their count, not merely for holding a shulker box.
        rules.servux_stackable_shulkers_fix = false;
        active::set(rules);
        assert!(!servux_fix_active());
        assert!(!servux_full(&empty));
        assert!(!hopper_slot_full(&empty));
        assert!(!hopper_merge_blocked(&empty, &empty));
        assert!(!hopper_merge_blocked(&dirt, &empty));
        assert_eq!(effective_max(&empty, 1), 64);
        let stack = ItemStack::new("minecraft:shulker_box", 64);
        assert!(!hopper_slot_full(&stack));
        assert!(stack.count >= effective_max(&stack, 1));

        // `stackable_shulkers` off: the fix is inert even with `stackable_shulkers_fix` true.
        rules.servux_stackable_shulkers = false;
        rules.servux_stackable_shulkers_fix = true;
        active::set(rules);
        assert!(!servux_fix_active());
        assert!(!servux_full(&empty));
        assert!(!hopper_slot_full(&full));
        assert!(!hopper_merge_blocked(&empty, &empty));
        active::set(before);
    }

    #[test]
    fn shulker_items() {
        assert!(is_shulker_item("minecraft:shulker_box"));
        assert!(is_shulker_item("minecraft:red_shulker_box"));
        assert!(!is_shulker_item("minecraft:shulker_shell"));
        assert!(!is_shulker_item("minecraft:stone"));
    }

    #[test]
    fn client_shulker_sync_encodes_and_decodes_a_stacked_box() {
        use horizon_protocol::item::{Component, Stack as WireStack, component};
        use horizon_world::nbt::{Compound, JavaString, Tag};
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let before = active::get();
        let mut rules = ActiveRules::default();
        rules.shulker.shulker_box_stack_size = 64;
        rules.shulker.client_shulker_sync = true;
        active::set(rules);

        let mut stack = ItemStack::new("minecraft:shulker_box", 10);
        stack.data_mut().set_other(
            "minecraft:custom_data",
            Some(Tag::compound([("mine", Tag::Int(1))])),
        );
        let mut wire = WireStack::new(2, 10);
        encode_client_shulker_sync(&stack, &mut wire);
        assert_eq!(
            wire.component(component::MAX_STACK_SIZE),
            Some(&Component::Int(64))
        );
        let Some(Component::Nbt(Tag::Compound(map))) = wire.component(component::CUSTOM_DATA)
        else {
            panic!("the fake marker is missing");
        };
        let marker = JavaString::from(shulker_fix::FAKE_MAX_MARKER);
        assert_eq!(map.get(&marker), Some(&Tag::Byte(1)));
        assert_eq!(map.get(&JavaString::from("mine")), Some(&Tag::Int(1)));

        let mut received = ItemStack::new("minecraft:shulker_box", 10);
        received
            .data_mut()
            .set_other("minecraft:custom_data", Some(Tag::Compound(map.clone())));
        received
            .data_mut()
            .set_other("minecraft:max_stack_size", Some(Tag::Int(64)));
        decode_client_shulker_sync(&mut received);
        assert_eq!(received.count, 10);
        assert_eq!(
            received
                .data()
                .and_then(|d| d.other("minecraft:max_stack_size")),
            None
        );
        assert_eq!(
            received
                .data()
                .and_then(|d| d.other("minecraft:custom_data")),
            Some(&Tag::compound([("mine", Tag::Int(1))]))
        );

        // The marker alone leaves no component behind.
        let mut plain = ItemStack::new("minecraft:shulker_box", 3);
        let mut only = Compound::new();
        only.insert(marker.clone(), Tag::Byte(1));
        plain
            .data_mut()
            .set_other("minecraft:custom_data", Some(Tag::Compound(only)));
        decode_client_shulker_sync(&mut plain);
        assert_eq!(plain.count, 3);
        assert!(plain.data().is_none());

        // With the rule off nothing is encoded or decoded.
        active::set(before);
        let mut wire = WireStack::new(2, 10);
        encode_client_shulker_sync(&stack, &mut wire);
        assert!(wire.added.is_empty() && wire.removed.is_empty());
        let mut marked = ItemStack::new("minecraft:shulker_box", 10);
        let mut only = Compound::new();
        only.insert(marker, Tag::Byte(1));
        marked
            .data_mut()
            .set_other("minecraft:custom_data", Some(Tag::Compound(only)));
        decode_client_shulker_sync(&mut marked);
        assert_eq!(marked.count, 10);
        assert!(
            marked
                .data()
                .and_then(|d| d.other("minecraft:custom_data"))
                .is_some()
        );
    }
}
