package net.minecraft.world.entity.animal;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.resources.ResourceKey;

/** FACADE PigVariants: registry keys for the vanilla pig variants. */
public final class PigVariants {
    public static final ResourceKey<PigVariant> TEMPERATE = HorizonVariants.variantKey("pig_variant", "temperate");
    public static final ResourceKey<PigVariant> WARM = HorizonVariants.variantKey("pig_variant", "warm");
    public static final ResourceKey<PigVariant> COLD = HorizonVariants.variantKey("pig_variant", "cold");
    public static final ResourceKey<PigVariant> DEFAULT = TEMPERATE;

    private PigVariants() {}
}
