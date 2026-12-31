package net.minecraft.world.item.crafting.display;

import com.mojang.serialization.MapCodec;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.world.flag.FeatureFlagSet;

/**
 * FACADE RecipeDisplay: the client-visible recipe description. ItemScroller only distinguishes the concrete
 * display classes (RecipeUtils.Type.fromRecipeDisplay) and reads result/craftingStation, but the vanilla record
 * shapes are kept so the facade matches the real 1.21.5 class hierarchy.
 */
public interface RecipeDisplay {
    SlotDisplay result();

    SlotDisplay craftingStation();

    default boolean isEnabled(FeatureFlagSet enabledFeatures) {
        return true;
    }

    Type type();

    record Type(MapCodec<?> codec, StreamCodec<?, ?> streamCodec) {
    }
}
