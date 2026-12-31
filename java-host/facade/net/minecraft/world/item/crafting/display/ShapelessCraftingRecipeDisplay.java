package net.minecraft.world.item.crafting.display;

import com.mojang.serialization.MapCodec;
import java.util.List;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.world.item.ItemStack;

/** FACADE ShapelessCraftingRecipeDisplay: vanilla record (ingredients, result, craftingStation). */
public record ShapelessCraftingRecipeDisplay(List<SlotDisplay> ingredients, SlotDisplay result,
                                             SlotDisplay craftingStation) implements RecipeDisplay {
    public ShapelessCraftingRecipeDisplay(List<SlotDisplay> ingredients, ItemStack result) {
        this(ingredients, new SlotDisplay.ItemStackSlotDisplay(result), SlotDisplay.Empty.INSTANCE);
    }

    @Override
    public RecipeDisplay.Type type() {
        return new RecipeDisplay.Type(null, null);
    }
}
