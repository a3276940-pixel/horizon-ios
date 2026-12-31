package net.minecraft.world.entity.animal;

import com.mojang.serialization.Codec;
import dev.horizon.facade.HorizonVariants;
import net.minecraft.resources.ResourceKey;
import net.minecraft.util.StringRepresentable;
import net.minecraft.world.entity.variant.ModelAndTexture;
import net.minecraft.world.entity.variant.SpawnPrioritySelectors;

/** FACADE CowVariant: data-driven cow variant record. */
public record CowVariant(ModelAndTexture<CowVariant.ModelType> modelAndTexture, SpawnPrioritySelectors spawnConditions) {
    public static final Codec<CowVariant> CODEC = null;

    public static ResourceKey<CowVariant> createKey(String name) {
        return HorizonVariants.variantKey("cow_variant", name);
    }

    public enum ModelType implements StringRepresentable {
        NORMAL("normal"),
        COLD("cold"),
        WARM("warm");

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
