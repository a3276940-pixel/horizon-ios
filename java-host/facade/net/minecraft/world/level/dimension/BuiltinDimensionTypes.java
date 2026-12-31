package net.minecraft.world.level.dimension;

import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;

/** FACADE BuiltinDimensionTypes: registry keys for the built-in dimensions (used by Litematica/Tweakeroo). */
public class BuiltinDimensionTypes {
    public static final ResourceKey<DimensionType> OVERWORLD =
        ResourceKey.create(Registries.DIMENSION_TYPE, ResourceLocation.withDefaultNamespace("overworld"));
    public static final ResourceKey<DimensionType> NETHER =
        ResourceKey.create(Registries.DIMENSION_TYPE, ResourceLocation.withDefaultNamespace("the_nether"));
    public static final ResourceKey<DimensionType> END =
        ResourceKey.create(Registries.DIMENSION_TYPE, ResourceLocation.withDefaultNamespace("the_end"));

    public BuiltinDimensionTypes() {}
}
