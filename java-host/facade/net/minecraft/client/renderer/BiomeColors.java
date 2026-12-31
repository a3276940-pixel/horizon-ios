package net.minecraft.client.renderer;

import dev.horizon.facade.HorizonWorld;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.world.level.BlockAndTintGetter;
import net.minecraft.world.level.ColorResolver;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.biome.Biome;

/**
 * FACADE BiomeColors: the vanilla colour resolvers and average-colour helpers, backed by
 * {@code level.getBlockTint(pos, resolver)} so biome blend radius applies. When no level is
 * available (or a custom level cannot answer tint queries), the biome at the position is resolved
 * directly and finally the vanilla default colour is returned.
 */
public class BiomeColors {
    public static final ColorResolver GRASS_COLOR_RESOLVER = Biome::getGrassColor;
    public static final ColorResolver FOLIAGE_COLOR_RESOLVER = (biome, x, z) -> biome.getFoliageColor();
    public static final ColorResolver DRY_FOLIAGE_COLOR_RESOLVER = (biome, x, z) -> biome.getDryFoliageColor();
    public static final ColorResolver WATER_COLOR_RESOLVER = (biome, x, z) -> biome.getWaterColor();

    /** Short aliases for the four resolvers. */
    public static final ColorResolver GRASS = GRASS_COLOR_RESOLVER;
    public static final ColorResolver FOLIAGE = FOLIAGE_COLOR_RESOLVER;
    public static final ColorResolver DRY_FOLIAGE = DRY_FOLIAGE_COLOR_RESOLVER;
    public static final ColorResolver WATER = WATER_COLOR_RESOLVER;

    private static final int DEFAULT_GRASS_COLOR = 0x79C05A;
    private static final int DEFAULT_FOLIAGE_COLOR = 0x59AE30;
    private static final int DEFAULT_DRY_FOLIAGE_COLOR = 0x5C3C32;
    private static final int DEFAULT_WATER_COLOR = 0x3F76E4;

    public BiomeColors() {}

    private static int getAverageColor(BlockAndTintGetter level, BlockPos pos, ColorResolver resolver, int fallback) {
        if (resolver == null) return fallback;
        if (level != null && pos != null) {
            try {
                return level.getBlockTint(pos, resolver) & 0xFFFFFF;
            } catch (Throwable ignored) {
                // fall through to a direct biome lookup
            }
        }
        Biome biome = horizon$biomeAt(level, pos);
        if (biome != null && pos != null) {
            try {
                return resolver.getColor(biome, pos.getX(), pos.getZ()) & 0xFFFFFF;
            } catch (Throwable ignored) {
                // fall through to the default colour
            }
        }
        return fallback;
    }

    private static Biome horizon$biomeAt(BlockAndTintGetter level, BlockPos pos) {
        if (pos == null) return null;
        try {
            if (level instanceof Level l) {
                Holder<Biome> holder = l.getBiome(pos);
                if (holder != null && holder.value() != null) return holder.value();
            }
        } catch (Throwable ignored) {
            // try the snapshot below
        }
        try {
            Holder<Biome> holder = HorizonWorld.getBiome(pos);
            if (holder != null) return holder.value();
        } catch (Throwable ignored) {
            // no biome available
        }
        return null;
    }

    public static int getAverageGrassColor(BlockAndTintGetter level, BlockPos pos) {
        return getAverageColor(level, pos, GRASS_COLOR_RESOLVER, DEFAULT_GRASS_COLOR);
    }

    public static int getAverageFoliageColor(BlockAndTintGetter level, BlockPos pos) {
        return getAverageColor(level, pos, FOLIAGE_COLOR_RESOLVER, DEFAULT_FOLIAGE_COLOR);
    }

    public static int getAverageDryFoliageColor(BlockAndTintGetter level, BlockPos pos) {
        return getAverageColor(level, pos, DRY_FOLIAGE_COLOR_RESOLVER, DEFAULT_DRY_FOLIAGE_COLOR);
    }

    public static int getAverageWaterColor(BlockAndTintGetter level, BlockPos pos) {
        return getAverageColor(level, pos, WATER_COLOR_RESOLVER, DEFAULT_WATER_COLOR);
    }
}
