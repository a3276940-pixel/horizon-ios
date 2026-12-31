package net.minecraft.world.entity.animal.wolf;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.core.ClientAsset;
import net.minecraft.core.Holder;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.variant.SpawnPrioritySelectors;

/** FACADE WolfVariant: data-driven wolf variant record with its wild/tame/angry assets. */
public record WolfVariant(AssetInfo assets, SpawnPrioritySelectors spawnConditions) {
    public static ResourceKey<WolfVariant> createKey(String name) {
        return HorizonVariants.variantKey("wolf_variant", name);
    }

    public record AssetInfo(ClientAsset wild, ClientAsset tame, ClientAsset angry) {
        public static AssetInfo make(ClientAsset wild, ClientAsset tame, ClientAsset angry) {
            return new AssetInfo(wild, tame, angry);
        }
    }
}
