package net.minecraft.world.item.crafting.display;

import com.mojang.serialization.MapCodec;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.world.item.ItemStack;

/** FACADE StonecutterRecipeDisplay: vanilla record (input, result, craftingStation). */
public record StonecutterRecipeDisplay(SlotDisplay input, SlotDisplay result, SlotDisplay craftingStation)
    implements RecipeDisplay {
    public StonecutterRecipeDisplay(SlotDisplay input, ItemStack result) {
        this(input, new SlotDisplay.ItemStackSlotDisplay(result), SlotDisplay.Empty.INSTANCE);
    }

    @Override
    public RecipeDisplay.Type type() {
        return new RecipeDisplay.Type(null, null);
    }
}
