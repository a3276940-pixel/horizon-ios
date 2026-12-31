package net.minecraft.world.item.crafting.display;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.core.Holder;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.tags.TagKey;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;

/**
 * FACADE SlotDisplay: the result/ingredient slot description of a recipe display. The facade needs the
 * stack resolution ItemScroller's recipe matching relies on (RecipeDisplayEntry.resultItems -> resolveForStacks),
 * so the vanilla item-stack / item-holder / tag / composite / remainder / any-fuel variants are provided with
 * safe resolution (unknown tags or fuels resolve empty rather than throwing).
 */
public interface SlotDisplay {
    default List<ItemStack> resolveForStacks(ContextMap context) {
        return List.of();
    }

    default ItemStack resolveForFirstStack(ContextMap context) {
        List<ItemStack> stacks = this.resolveForStacks(context);
        return stacks == null || stacks.isEmpty() ? ItemStack.EMPTY : stacks.get(0);
    }

    default boolean isEnabled(FeatureFlagSet enabledFeatures) {
        return true;
    }

    static SlotDisplay itemStack(ItemStack stack) {
        return new ItemStackSlotDisplay(stack);
    }

    static SlotDisplay item(Holder<Item> item) {
        return new ItemSlotDisplay(item);
    }

    static SlotDisplay tag(TagKey<Item> tag) {
        return new TagSlotDisplay(tag);
    }

    static SlotDisplay composite(List<SlotDisplay> contents) {
        return new Composite(contents);
    }

    static SlotDisplay withRemainder(SlotDisplay input, ItemStack remainder) {
        return new WithRemainder(input, remainder);
    }

    static SlotDisplay anyFuel() {
        return AnyFuel.INSTANCE;
    }

    /** Resolves a vanilla item tag against the facade item registry; unknown tags resolve to no stacks. */
    @SuppressWarnings({"unchecked", "rawtypes"})
    static List<ItemStack> resolveTagStacks(TagKey<Item> tag) {
        if (tag == null) return List.of();
        List<ItemStack> stacks = new ArrayList<>();
        try {
            for (Object o : BuiltInRegistries.ITEM.getTagOrEmpty(tag)) {
                if (o instanceof Holder<?> holder && holder.value() instanceof Item item) {
                    stacks.add(new ItemStack(item));
                } else if (o instanceof Item item) {
                    stacks.add(new ItemStack(item));
                }
            }
        } catch (Throwable ignored) {
            return List.of();
        }
        return stacks;
    }

    final class Empty implements SlotDisplay {
        public static final Empty INSTANCE = new Empty();

        private Empty() {
        }

        @Override
        public List<ItemStack> resolveForStacks(ContextMap context) {
            return List.of();
        }
    }

    record ItemStackSlotDisplay(ItemStack stack) implements SlotDisplay {
        public ItemStackSlotDisplay {
            if (stack == null) stack = ItemStack.EMPTY;
        }

        @Override
        public List<ItemStack> resolveForStacks(ContextMap context) {
            return stack == null || stack.isEmpty() ? List.of() : List.of(stack.copy());
        }
    }

    record ItemSlotDisplay(Holder<Item> item) implements SlotDisplay {
        @Override
        public List<ItemStack> resolveForStacks(ContextMap context) {
            return item == null || item.value() == null ? List.of() : List.of(new ItemStack(item));
        }
    }

    record TagSlotDisplay(TagKey<Item> tag) implements SlotDisplay {
        @Override
        public List<ItemStack> resolveForStacks(ContextMap context) {
            return SlotDisplay.resolveTagStacks(this.tag);
        }
    }

    record Composite(List<SlotDisplay> contents) implements SlotDisplay {
        public Composite {
            contents = contents == null ? List.of() : List.copyOf(contents);
        }

        @Override
        public List<ItemStack> resolveForStacks(ContextMap context) {
            List<ItemStack> out = new ArrayList<>();
            for (SlotDisplay display : contents) {
                if (display != null) out.addAll(display.resolveForStacks(context));
            }
            return out;
        }

        @Override
        public boolean isEnabled(FeatureFlagSet enabledFeatures) {
            for (SlotDisplay display : contents) {
                if (display != null && !display.isEnabled(enabledFeatures)) return false;
            }
            return true;
        }
    }

    record WithRemainder(SlotDisplay input, ItemStack remainder) implements SlotDisplay {
        public WithRemainder {
            if (input == null) input = SlotDisplay.Empty.INSTANCE;
            if (remainder == null) remainder = ItemStack.EMPTY;
        }

        @Override
        public List<ItemStack> resolveForStacks(ContextMap context) {
            return this.input.resolveForStacks(context);
        }

        @Override
        public boolean isEnabled(FeatureFlagSet enabledFeatures) {
            return this.input.isEnabled(enabledFeatures);
        }
    }

    final class AnyFuel implements SlotDisplay {
        public static final AnyFuel INSTANCE = new AnyFuel();

        private AnyFuel() {
        }

        @Override
        public List<ItemStack> resolveForStacks(ContextMap context) {
            return List.of();
        }
    }
}
