package net.minecraft.world.entity.animal;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.resources.ResourceKey;

/** FACADE CatVariants: registry keys for the vanilla cat variants (same order as Horizon's wire index). */
public final class CatVariants {
    public static final ResourceKey<CatVariant> TABBY = HorizonVariants.variantKey("cat_variant", "tabby");
    public static final ResourceKey<CatVariant> BLACK = HorizonVariants.variantKey("cat_variant", "black");
    public static final ResourceKey<CatVariant> RED = HorizonVariants.variantKey("cat_variant", "red");
    public static final ResourceKey<CatVariant> SIAMESE = HorizonVariants.variantKey("cat_variant", "siamese");
    public static final ResourceKey<CatVariant> BRITISH_SHORTHAIR = HorizonVariants.variantKey("cat_variant", "british_shorthair");
    public static final ResourceKey<CatVariant> CALICO = HorizonVariants.variantKey("cat_variant", "calico");
    public static final ResourceKey<CatVariant> PERSIAN = HorizonVariants.variantKey("cat_variant", "persian");
    public static final ResourceKey<CatVariant> RAGDOLL = HorizonVariants.variantKey("cat_variant", "ragdoll");
    public static final ResourceKey<CatVariant> WHITE = HorizonVariants.variantKey("cat_variant", "white");
    public static final ResourceKey<CatVariant> JELLIE = HorizonVariants.variantKey("cat_variant", "jellie");
    public static final ResourceKey<CatVariant> ALL_BLACK = HorizonVariants.variantKey("cat_variant", "all_black");

    private CatVariants() {}
}
