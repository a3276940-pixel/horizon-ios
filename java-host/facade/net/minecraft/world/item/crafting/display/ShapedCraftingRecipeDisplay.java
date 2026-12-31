package net.minecraft.world.item.crafting.display;

import com.mojang.serialization.MapCodec;
import java.util.List;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.world.item.ItemStack;

/** FACADE ShapedCraftingRecipeDisplay: vanilla record (width, height, ingredients, result, craftingStation). */
public record ShapedCraftingRecipeDisplay(int width, int height, List<SlotDisplay> ingredients, SlotDisplay result,
                                          SlotDisplay craftingStation) implements RecipeDisplay {
    public ShapedCraftingRecipeDisplay(int width, int height, List<SlotDisplay> ingredients, ItemStack result) {
        this(width, height, ingredients, new SlotDisplay.ItemStackSlotDisplay(result), SlotDisplay.Empty.INSTANCE);
    }

    @Override
    public RecipeDisplay.Type type() {
        return new RecipeDisplay.Type(null, null);
    }
}
