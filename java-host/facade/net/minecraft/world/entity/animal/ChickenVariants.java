package net.minecraft.world.entity.animal;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.resources.ResourceKey;

/** FACADE ChickenVariants: registry keys for the vanilla chicken variants. */
public final class ChickenVariants {
    public static final ResourceKey<ChickenVariant> TEMPERATE = HorizonVariants.variantKey("chicken_variant", "temperate");
    public static final ResourceKey<ChickenVariant> WARM = HorizonVariants.variantKey("chicken_variant", "warm");
    public static final ResourceKey<ChickenVariant> COLD = HorizonVariants.variantKey("chicken_variant", "cold");
    public static final ResourceKey<ChickenVariant> DEFAULT = TEMPERATE;

    private ChickenVariants() {}
}
