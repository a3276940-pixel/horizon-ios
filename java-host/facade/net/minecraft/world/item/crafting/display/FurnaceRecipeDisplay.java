package net.minecraft.world.item.crafting.display;

import com.mojang.serialization.MapCodec;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.world.item.ItemStack;

/** FACADE FurnaceRecipeDisplay: vanilla record (ingredient, fuel, result, craftingStation, duration, experience). */
public record FurnaceRecipeDisplay(SlotDisplay ingredient, SlotDisplay fuel, SlotDisplay result,
                                   SlotDisplay craftingStation, int duration, float experience) implements RecipeDisplay {
    public FurnaceRecipeDisplay(SlotDisplay ingredient, ItemStack result, int duration, float experience) {
        this(ingredient, SlotDisplay.Empty.INSTANCE, new SlotDisplay.ItemStackSlotDisplay(result),
            SlotDisplay.Empty.INSTANCE, duration, experience);
    }

    @Override
    public RecipeDisplay.Type type() {
        return new RecipeDisplay.Type(null, null);
    }
}
