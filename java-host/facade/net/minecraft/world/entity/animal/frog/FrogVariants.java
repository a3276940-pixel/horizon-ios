package net.minecraft.world.entity.animal.frog;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.resources.ResourceKey;

/** FACADE FrogVariants: registry keys for the vanilla frog variants. */
public final class FrogVariants {
    public static final ResourceKey<FrogVariant> TEMPERATE = HorizonVariants.variantKey("frog_variant", "temperate");
    public static final ResourceKey<FrogVariant> WARM = HorizonVariants.variantKey("frog_variant", "warm");
    public static final ResourceKey<FrogVariant> COLD = HorizonVariants.variantKey("frog_variant", "cold");
    public static final ResourceKey<FrogVariant> DEFAULT = TEMPERATE;

    private FrogVariants() {}
}
