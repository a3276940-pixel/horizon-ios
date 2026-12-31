package net.minecraft.world.item.crafting.display;

import java.util.List;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.item.ItemStack;

/**
 * FACADE AnyFuelSlotDisplay: top-level alias for the vanilla {@link SlotDisplay.AnyFuel} singleton used as a
 * furnace fuel display for "any fuel". The facade has no fuel table, so it resolves to no stacks.
 */
public record AnyFuelSlotDisplay() implements SlotDisplay {
    public static final AnyFuelSlotDisplay INSTANCE = new AnyFuelSlotDisplay();

    @Override
    public List<ItemStack> resolveForStacks(ContextMap context) {
        return List.of();
    }
}
