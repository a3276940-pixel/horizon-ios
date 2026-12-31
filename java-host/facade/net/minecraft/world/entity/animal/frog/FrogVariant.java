package net.minecraft.world.entity.animal.frog;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.core.ClientAsset;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.entity.variant.SpawnPrioritySelectors;

/** FACADE FrogVariant: data-driven frog variant record. */
public record FrogVariant(ClientAsset assetInfo, SpawnPrioritySelectors spawnConditions) {
    public static ResourceKey<FrogVariant> createKey(String name) {
        return HorizonVariants.variantKey("frog_variant", name);
    }
}
