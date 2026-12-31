package net.minecraft.world.item.crafting.display;

import com.mojang.serialization.MapCodec;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.world.item.ItemStack;

/** FACADE SmithingRecipeDisplay: vanilla record (template, base, addition, result, craftingStation). */
public record SmithingRecipeDisplay(SlotDisplay template, SlotDisplay base, SlotDisplay addition, SlotDisplay result,
                                    SlotDisplay craftingStation) implements RecipeDisplay {
    public SmithingRecipeDisplay(SlotDisplay template, SlotDisplay base, SlotDisplay addition, ItemStack result) {
        this(template, base, addition, new SlotDisplay.ItemStackSlotDisplay(result), SlotDisplay.Empty.INSTANCE);
    }

    @Override
    public RecipeDisplay.Type type() {
        return new RecipeDisplay.Type(null, null);
    }
}
