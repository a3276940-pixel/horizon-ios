package net.minecraft.world.item.crafting.display;

import java.util.List;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.item.ItemStack;

/**
 * FACADE WithRemainderSlotDisplay: an input display that consumes an item and leaves a remainder. Both the input
 * and the remainder are SlotDisplays; resolution returns the input's stacks so ghost slots show the ingredient.
 */
public record WithRemainderSlotDisplay(SlotDisplay input, SlotDisplay remainder) implements SlotDisplay {
    public WithRemainderSlotDisplay {
        if (input == null) input = SlotDisplay.Empty.INSTANCE;
        if (remainder == null) remainder = SlotDisplay.Empty.INSTANCE;
    }

    public WithRemainderSlotDisplay(SlotDisplay input, ItemStack remainder) {
        this(input, remainder == null || remainder.isEmpty()
            ? SlotDisplay.Empty.INSTANCE : new SlotDisplay.ItemStackSlotDisplay(remainder));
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
