//! Carpet's `stackableShulkerBoxes` and ShulkerFix (`horizon_server_mods::shulker_fix`) as the
//! game's item code sees them: the rule values in force, and `ItemStack` converted to the
//! mods' model. Every helper is vanilla's answer while `shulker_box_stack_size` is 1.

use crate::items::ItemStack;
use horizon_server_mods::{active, shulker_fix};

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

/// `ItemStack.getMaxStackSize()` with Carpet's mixin: `base` is what vanilla answers.
pub fn effective_max(stack: &ItemStack, base: u32) -> u32 {
    let s = settings();
    if s.shulker_box_stack_size > 1 && is_shulker_item(&stack.item) {
        shulker_fix::max_stack_size(&light(stack, base, base), &s).max(1) as u32
    } else {
        base
    }
}

/// `Util.isHopperStackingPrevented` for a stack slot: with the rule off this is false so
/// vanilla's paths stay as they were.
pub fn stacking_blocked(stack: &ItemStack) -> bool {
    let s = settings();
    s.shulker_box_stack_size > 1 && shulker_fix::is_hopper_stacking_prevented(&light(stack, 1, 1), &s)
}

/// `HopperBlockEntity.canMergeItems(existing, incoming)`'s ShulkerFix clause: false when
/// `existing` is a shulker box (hopper stacking off) or `incoming` is one.
pub fn hopper_merge_blocked(existing: &ItemStack, incoming: &ItemStack) -> bool {
    let s = settings();
    s.shulker_box_stack_size > 1
        && (shulker_fix::is_hopper_stacking_prevented(&light(existing, 1, 1), &s)
            || is_shulker_item(&incoming.item))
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
    Some(shulker_fix::comparator_output_vanilla(&models, container_max, wrapped, &s))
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
        full.data_mut().container.push((0, ItemStack::new("minecraft:dirt", 1)));
        let dirt = ItemStack::new("minecraft:dirt", 1);
        active::set(ActiveRules::default());
        assert_eq!(effective_max(&empty, 1), 1);
        assert!(!hopper_merge_blocked(&empty, &empty));
        assert_eq!(comparator_signal([Some(&empty)].into_iter(), |_| 1, 99, false), None);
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
        let slots: Vec<Option<&ItemStack>> = std::iter::once(Some(&stack)).chain((0..26).map(|_| None)).collect();
        let vanilla = shulker_fix::comparator_output_vanilla(
            &[light(&stack, 1, 1)].into_iter().chain((0..26).map(|_| shulker_fix::Stack::empty())).collect::<Vec<_>>(),
            99,
            false,
            &rules.shulker,
        );
        assert_eq!(comparator_signal(slots.into_iter(), |_| 1, 99, false), Some(vanilla));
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
            let cells: Vec<Option<&ItemStack>> = (0..slots)
                .map(|i| (i == 0).then_some(&stack))
                .collect();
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
        assert_eq!(comparator_signal(full.into_iter(), |_| 1, 99, false), Some(897));
        // `/give shulker_box 64` is one stack; a box with contents is a stack of one.
        assert_eq!(effective_max(&stack, 1), 64);
        // Hopper slots: a hopper never stacks boxes onto each other.
        assert!(hopper_merge_blocked(&stack, &stack));
        active::set(before);
    }

    #[test]
    fn shulker_items() {
        assert!(is_shulker_item("minecraft:shulker_box"));
        assert!(is_shulker_item("minecraft:red_shulker_box"));
        assert!(!is_shulker_item("minecraft:shulker_shell"));
        assert!(!is_shulker_item("minecraft:stone"));
    }
}
