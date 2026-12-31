package net.minecraft.world.entity.animal;

import com.mojang.serialization.Codec;
import dev.horizon.facade.HorizonVariants;
import net.minecraft.resources.ResourceKey;
import net.minecraft.util.StringRepresentable;
import net.minecraft.world.entity.variant.ModelAndTexture;
import net.minecraft.world.entity.variant.SpawnPrioritySelectors;

/** FACADE PigVariant: data-driven pig variant record. */
public record PigVariant(ModelAndTexture<PigVariant.ModelType> modelAndTexture, SpawnPrioritySelectors spawnConditions) {
    public static final Codec<PigVariant> CODEC = null;

    public static ResourceKey<PigVariant> createKey(String name) {
        return HorizonVariants.variantKey("pig_variant", name);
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
