package net.minecraft.world.level.biome;

import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;

/**
 * FACADE Biomes: the few biome registry keys mods (MaLiLib WorldUtils, Tweakeroo) read directly.
 * Keys resolve to stable placeholder biomes through BuiltInRegistries.BIOME / HorizonBiomes.
 */
public abstract class Biomes {
    public static final ResourceKey<Biome> PLAINS =
        ResourceKey.create(Registries.BIOME, ResourceLocation.withDefaultNamespace("plains"));
    public static final ResourceKey<Biome> NETHER_WASTES =
        ResourceKey.create(Registries.BIOME, ResourceLocation.withDefaultNamespace("nether_wastes"));
    public static final ResourceKey<Biome> THE_END =
        ResourceKey.create(Registries.BIOME, ResourceLocation.withDefaultNamespace("the_end"));

    private Biomes() {}
}
