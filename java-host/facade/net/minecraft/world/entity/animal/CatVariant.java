package net.minecraft.world.entity.animal;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.core.ClientAsset;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.entity.variant.SpawnPrioritySelectors;

/** FACADE CatVariant: data-driven cat variant record. */
public record CatVariant(ClientAsset assetInfo, SpawnPrioritySelectors spawnConditions) {
    public static ResourceKey<CatVariant> createKey(String name) {
        return HorizonVariants.variantKey("cat_variant", name);
    }
}
