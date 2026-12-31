package net.minecraft.tags;

import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.level.material.Fluid;

/** FACADE FluidTags: the vanilla tag key constants, created lazily from the registry key and tag id. */
public final class FluidTags {
    private FluidTags() {}

    private static TagKey<Fluid> tag(String path) {
        return TagKey.create(Registries.FLUID, ResourceLocation.withDefaultNamespace(path));
    }

    public static final TagKey<Fluid> WATER = tag("water");
}
