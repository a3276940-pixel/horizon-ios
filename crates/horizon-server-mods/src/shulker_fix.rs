//! Stackable shulker boxes for a Rust Minecraft 1.21.5 server: Carpet's
//! `stackableShulkerBoxes` rule plus the "Stackable Shulker Fix" mod (ShulkerFix 1.7.4)
//! and its Lithium 0.16.3 compatibility patches.
//!
//! Everything here mirrors Java code exactly. Java `float` is `f32`.
//!
//! An item stack is modelled by [`Stack`]. Two stacks are the same item with the same
//! components when every field except `count` is equal.

/// ShulkerFix's `overstackedShulkerSignalStrength` rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalMode {
    True,
    False,
    Capped,
    Normalized,
}

/// The rules involved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub shulker_box_stack_size: i32,
    pub hopper_shulker_stacking: bool,
    pub client_shulker_sync: bool,
    pub legacy_shulker_item_merging: bool,
    pub hopper_collect_single_shulkers: bool,
    pub minecart_collect_single_shulkers: bool,
    pub overstacked_minecart_slowdown: bool,
    pub overstacked_shulker_signal_strength: SignalMode,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            shulker_box_stack_size: 1,
            hopper_shulker_stacking: false,
            client_shulker_sync: false,
            legacy_shulker_item_merging: false,
            hopper_collect_single_shulkers: false,
            minecart_collect_single_shulkers: false,
            overstacked_minecart_slowdown: true,
            overstacked_shulker_signal_strength: SignalMode::True,
        }
    }
}

/// The marker key ShulkerFix puts into `custom_data` while a stack crosses the network.
pub const FAKE_MAX_MARKER: &str = "__carpet_data!!the_max_stack_size_tag_is_fake!__";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    pub item: String,
    pub count: i32,
    pub shulker_box: bool,
    pub default_max_stack_size: i32,
    pub max_stack_size: i32,
    pub has_contents: bool,
    pub custom_data: Vec<String>,
    pub other_components: String,
}

impl Stack {
    pub fn empty() -> Stack {
        Stack::of("minecraft:air", 0, 64)
    }

    /// A plain item with the given default and current max stack size.
    pub fn of(item: &str, count: i32, max: i32) -> Stack {
        Stack {
            item: item.to_owned(),
            count,
            shulker_box: false,
            default_max_stack_size: max,
            max_stack_size: max,
            has_contents: false,
            custom_data: Vec::new(),
            other_components: String::new(),
        }
    }

    /// An empty shulker box.
    pub fn shulker(count: i32) -> Stack {
        Stack {
            shulker_box: true,
            ..Stack::of("minecraft:shulker_box", count, 1)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.item == "minecraft:air" || self.count <= 0
    }

    /// Java `ItemStack.isSameItemSameComponents`.
    pub fn same_item_same_components(&self, other: &Stack) -> bool {
        self.item == other.item
            && self.shulker_box == other.shulker_box
            && self.default_max_stack_size == other.default_max_stack_size
            && self.max_stack_size == other.max_stack_size
            && self.has_contents == other.has_contents
            && self.custom_data == other.custom_data
            && self.other_components == other.other_components
    }
}

/// Carpet's `StackableShulkerBoxValidator`.
pub fn parse_stackable_shulker_boxes(value: &str) -> Option<i32> {
    if value.eq_ignore_ascii_case("false") {
        return Some(1);
    }

    if value.eq_ignore_ascii_case("true") {
        return Some(64);
    }

    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    value
        .parse::<i32>()
        .ok()
        .filter(|size| (2..=64).contains(size))
}

/// `ItemStack.getMaxStackSize()` with Carpet's mixin.
pub fn max_stack_size(stack: &Stack, s: &Settings) -> i32 {
    if s.shulker_box_stack_size > 1 && stack.shulker_box && !stack.has_contents {
        s.shulker_box_stack_size
    } else {
        stack.max_stack_size
    }
}

/// ShulkerFix `Util.isHopperStackingPrevented`.
pub fn is_hopper_stacking_prevented(stack: &Stack, s: &Settings) -> bool {
    !s.hopper_shulker_stacking && stack.shulker_box
}

/// ShulkerFix `Util.determineSignalStrengthContribution`.
pub fn signal_strength_contribution(stack: &Stack, s: &Settings) -> i32 {
    if !stack.shulker_box {
        return max_stack_size(stack, s);
    }

    match s.overstacked_shulker_signal_strength {
        SignalMode::True | SignalMode::Capped => 1,
        SignalMode::Normalized => stack.count,
        SignalMode::False => max_stack_size(stack, s),
    }
}

/// The comparator output of a container read through vanilla
/// `AbstractContainerMenu.getRedstoneSignalFromContainer` as ShulkerFix patches it.
pub fn comparator_output_vanilla(
    slots: &[Stack],
    container_max: i32,
    wrapped: bool,
    s: &Settings,
) -> i32 {
    let mut f = 0.0f32;

    for stack in slots.iter().filter(|stack| !stack.is_empty()) {
        let divisor = if wrapped {
            container_max.min(max_stack_size(stack, s))
        } else {
            signal_strength_contribution(stack, s)
        };

        f += stack.count as f32 / divisor as f32;
    }

    f /= slots.len() as f32;

    let result = mth_floor(f * 14.0) + if f > 0.0 { 1 } else { 0 };

    cap_signal(result, s)
}

/// The comparator output of a container whose items Lithium keeps in a
/// `LithiumStackList`, as ShulkerFix patches it.
pub fn comparator_output_lithium(slots: &[Stack], container_max: i32, s: &Settings) -> i32 {
    let mut f = 0.0f32;
    let mut occupied = 0usize;

    for stack in slots.iter().filter(|stack| !stack.is_empty()) {
        let divisor = container_max.min(signal_strength_contribution(stack, s));

        f += stack.count as f32 / divisor as f32;
        occupied += 1;
    }

    f /= slots.len() as f32;

    let result = mth_floor(f * 14.0) + if occupied > 0 { 1 } else { 0 };

    cap_signal(result, s)
}

/// `AbstractMinecartContainer.applyNaturalSlowdown`'s factor.
pub fn minecart_slowdown(
    slots: &[Stack],
    container_max: i32,
    has_loot_table: bool,
    in_water: bool,
    s: &Settings,
) -> f32 {
    let mut factor = 0.98f32;

    if !has_loot_table {
        let signal =
            comparator_output_vanilla(slots, container_max, !s.overstacked_minecart_slowdown, s);

        factor += (15 - signal) as f32 * 0.001;
    }

    if in_water {
        factor *= 0.95;
    }

    factor
}

/// `HopperBlockEntity.inventoryFull()` with ShulkerFix.
pub fn hopper_inventory_full(slots: &[Stack], s: &Settings) -> bool {
    slots.iter().all(|stack| {
        !stack.is_empty()
            && stack.count
                == if is_hopper_stacking_prevented(stack, s) {
                    stack.count
                } else {
                    max_stack_size(stack, s)
                }
    })
}

/// `HopperBlockEntity.isFullContainer(container, side)` with ShulkerFix.
pub fn container_full(slots: &[Stack], s: &Settings) -> bool {
    slots.iter().all(|stack| {
        let minimum = if is_hopper_stacking_prevented(stack, s) {
            1
        } else {
            max_stack_size(stack, s)
        };

        stack.count >= minimum
    })
}

/// `HopperBlockEntity.canMergeItems(existing, incoming)` with ShulkerFix.
pub fn can_merge_items(existing: &Stack, incoming: &Stack, s: &Settings) -> bool {
    !is_hopper_stacking_prevented(existing, s)
        && !incoming.shulker_box
        && existing.count <= max_stack_size(existing, s)
        && existing.same_item_same_components(incoming)
}

/// `HopperBlockEntity.addItem(null, container, stack, null)`.
pub fn add_item(container: &mut [Stack], mut stack: Stack, s: &Settings) -> Stack {
    for slot in container {
        if stack.is_empty() {
            break;
        }

        if slot.is_empty() {
            *slot = stack;
            return Stack::empty();
        }

        if can_merge_items(slot, &stack, s) {
            let available = max_stack_size(&stack, s) - slot.count;
            let moved = stack.count.min(available);

            if moved > 0 {
                slot.count += moved;
                stack.count -= moved;
            }
        }
    }

    stack
}

/// What picks an item entity up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Collector {
    HopperBlock,
    HopperMinecart,
}

/// The result of [`pick_up_item_entity`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickUp {
    pub returned: bool,
    pub entity_removed: bool,
}

/// A hopper picking up an item entity.
pub fn pick_up_item_entity(
    collector: Collector,
    container: &mut [Stack],
    entity_stack: &mut Stack,
    s: &Settings,
) -> PickUp {
    let collect_single = match collector {
        Collector::HopperBlock => s.hopper_collect_single_shulkers,
        Collector::HopperMinecart => s.minecart_collect_single_shulkers,
    };

    if is_hopper_stacking_prevented(entity_stack, s) && collect_single {
        let mut one = entity_stack.clone();
        one.count = 1;

        let rest = add_item(container, one, s);

        if rest.is_empty() {
            entity_stack.count -= 1;

            let removed = entity_stack.is_empty();

            if removed {
                *entity_stack = Stack::empty();
            }

            PickUp {
                returned: true,
                entity_removed: removed,
            }
        } else {
            PickUp {
                returned: false,
                entity_removed: false,
            }
        }
    } else {
        let rest = add_item(container, entity_stack.clone(), s);

        if rest.is_empty() {
            *entity_stack = Stack::empty();

            PickUp {
                returned: true,
                entity_removed: true,
            }
        } else {
            *entity_stack = rest;

            PickUp {
                returned: false,
                entity_removed: false,
            }
        }
    }
}

/// Lithium's `HopperHelper.tryMoveSingleItem(to, stack, side)`.
pub fn lithium_try_move_single_item(
    container: &mut [Stack],
    transfer: &mut Stack,
    container_max: i32,
    s: &Settings,
) -> bool {
    if transfer.is_empty() {
        return false;
    }

    for slot in container {
        if slot.is_empty() {
            let mut one = transfer.clone();
            one.count = 1;

            *slot = one;
            transfer.count -= 1;

            return true;
        }

        if signal_strength_contribution(slot, s) > slot.count
            && container_max > slot.count
            && slot.same_item_same_components(transfer)
        {
            transfer.count -= 1;
            slot.count += 1;

            return true;
        }
    }

    false
}

/// An item entity, as far as merging goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemEnt {
    pub stack: Stack,
    pub pickup_delay: i32,
    pub age: i32,
    pub tick_count: i32,
    pub target: Option<u128>,
    pub alive: bool,
}

/// `ItemEntity.isMergable()`.
pub fn is_mergable(e: &ItemEnt, s: &Settings) -> bool {
    e.alive
        && e.pickup_delay != 32767
        && e.age != -32768
        && e.age < 6000
        && e.stack.count < max_stack_size(&e.stack, s)
}

/// `this.tryToMerge(other)` with ShulkerFix's legacy merging.
pub fn try_to_merge(this: &mut ItemEnt, other: &mut ItemEnt, s: &Settings) {
    if this.target != other.target {
        return;
    }

    let this_max = max_stack_size(&this.stack, s);

    // ShulkerFix's legacy path always merges into `this`.
    if s.legacy_shulker_item_merging
        && this_max != 1
        && this.stack.shulker_box
        && this.stack.count < this_max
        && this.stack.same_item_same_components(&other.stack)
    {
        this.tick_count = this.tick_count.min(other.tick_count);

        merge_entity_into(other, this, s);
        return;
    }

    // Vanilla entity merging.
    if this.stack.count.wrapping_add(other.stack.count) <= max_stack_size(&other.stack, s)
        && this.stack.same_item_same_components(&other.stack)
    {
        if other.stack.count < this.stack.count {
            merge_entity_into(other, this, s);
        } else {
            merge_entity_into(this, other, s);
        }
    }
}

/// `source` merges into `target`.
fn merge_entity_into(source: &mut ItemEnt, target: &mut ItemEnt, s: &Settings) {
    let capacity = max_stack_size(&target.stack, s).min(64) - target.stack.count;

    let moved = capacity.min(source.stack.count);

    target.stack.count += moved;
    source.stack.count -= moved;

    target.pickup_delay = target.pickup_delay.max(source.pickup_delay);

    target.age = target.age.min(source.age);

    if source.stack.is_empty() {
        source.alive = false;
    }
}

/// ShulkerFix `clientShulkerSync`, writing a stack into a packet.
pub fn encode_for_network(stack: &Stack, s: &Settings) -> Stack {
    if s.client_shulker_sync
        && stack.max_stack_size < stack.count
        && !stack.custom_data.iter().any(|key| key == FAKE_MAX_MARKER)
        && stack.max_stack_size == stack.default_max_stack_size
    {
        let mut encoded = stack.clone();

        encoded.max_stack_size = max_stack_size(stack, s);
        encoded.custom_data.push(FAKE_MAX_MARKER.to_owned());

        encoded
    } else {
        stack.clone()
    }
}

/// The `decode` side of ShulkerFix's network synchronization.
pub fn decode_from_network(stack: &Stack, s: &Settings) -> Stack {
    if !stack.custom_data.iter().any(|key| key == FAKE_MAX_MARKER) {
        return stack.clone();
    }

    let mut decoded = stack.clone();

    decoded.max_stack_size = decoded.default_max_stack_size;
    decoded.count = decoded.count.min(max_stack_size(&decoded, s));

    decoded.custom_data.retain(|key| key != FAKE_MAX_MARKER);

    decoded
}

/// Minecraft's `Mth.floor(float)`.
fn mth_floor(value: f32) -> i32 {
    let integer = value as i32;

    if value < integer as f32 {
        integer.wrapping_sub(1)
    } else {
        integer
    }
}

fn cap_signal(value: i32, s: &Settings) -> i32 {
    if s.overstacked_shulker_signal_strength == SignalMode::Capped {
        value.min(15)
    } else {
        value
    }
}
