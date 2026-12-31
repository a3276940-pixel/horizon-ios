package net.minecraft.world.entity.animal;

import com.mojang.serialization.Codec;
import dev.horizon.facade.HorizonVariants;
import net.minecraft.resources.ResourceKey;
import net.minecraft.util.StringRepresentable;
import net.minecraft.world.entity.variant.ModelAndTexture;
import net.minecraft.world.entity.variant.SpawnPrioritySelectors;

/** FACADE ChickenVariant: data-driven chicken variant record. */
public record ChickenVariant(ModelAndTexture<ChickenVariant.ModelType> modelAndTexture, SpawnPrioritySelectors spawnConditions) {
    public static final Codec<ChickenVariant> CODEC = null;

    public static ResourceKey<ChickenVariant> createKey(String name) {
        return HorizonVariants.variantKey("chicken_variant", name);
    }

    public enum ModelType implements StringRepresentable {
        NORMAL("normal"),
        COLD("cold");

        public static final Codec<ModelType> CODEC = null;
        private final String name;

        ModelType(String name) {
            this.name = name;
        }

        @Override
        public String getSerializedName() {
            return this.name;
        }
    }
}
