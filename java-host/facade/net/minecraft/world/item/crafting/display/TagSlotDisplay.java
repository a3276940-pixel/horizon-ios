package net.minecraft.world.item.crafting.display;

import java.util.List;
import net.minecraft.tags.TagKey;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;

/**
 * FACADE TagSlotDisplay: top-level alias for the vanilla {@link SlotDisplay.TagSlotDisplay} variant. Resolves the
 * item tag against the facade item registry (unknown tags resolve empty; never throws).
 */
public record TagSlotDisplay(TagKey<Item> tag) implements SlotDisplay {
    @Override
    public List<ItemStack> resolveForStacks(ContextMap context) {
        return SlotDisplay.resolveTagStacks(this.tag);
    }
}
