package net.minecraft.world.entity.animal.wolf;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.resources.ResourceKey;

/** FACADE WolfVariants: registry keys for the 1.21.5 wolf variants (Order of Horizon's wire index). */
public final class WolfVariants {
    public static final ResourceKey<WolfVariant> PALE = HorizonVariants.variantKey("wolf_variant", "pale");
    public static final ResourceKey<WolfVariant> SPOTTED = HorizonVariants.variantKey("wolf_variant", "spotted");
    public static final ResourceKey<WolfVariant> SNOWY = HorizonVariants.variantKey("wolf_variant", "snowy");
    public static final ResourceKey<WolfVariant> BLACK = HorizonVariants.variantKey("wolf_variant", "black");
    public static final ResourceKey<WolfVariant> ASHEN = HorizonVariants.variantKey("wolf_variant", "ashen");
    public static final ResourceKey<WolfVariant> RUSTY = HorizonVariants.variantKey("wolf_variant", "rusty");
    public static final ResourceKey<WolfVariant> WOODS = HorizonVariants.variantKey("wolf_variant", "woods");
    public static final ResourceKey<WolfVariant> CHESTNUT = HorizonVariants.variantKey("wolf_variant", "chestnut");
    public static final ResourceKey<WolfVariant> STRIPED = HorizonVariants.variantKey("wolf_variant", "striped");
    public static final ResourceKey<WolfVariant> DEFAULT = PALE;

    private WolfVariants() {}
}
