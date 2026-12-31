package net.minecraft.world.entity.animal;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.resources.ResourceKey;

/** FACADE CowVariants: registry keys for the vanilla cow variants. */
public final class CowVariants {
    public static final ResourceKey<CowVariant> TEMPERATE = HorizonVariants.variantKey("cow_variant", "temperate");
    public static final ResourceKey<CowVariant> WARM = HorizonVariants.variantKey("cow_variant", "warm");
    public static final ResourceKey<CowVariant> COLD = HorizonVariants.variantKey("cow_variant", "cold");
    public static final ResourceKey<CowVariant> DEFAULT = TEMPERATE;

    private CowVariants() {}
}
