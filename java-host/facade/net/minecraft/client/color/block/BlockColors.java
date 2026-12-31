package net.minecraft.client.color.block;

import dev.horizon.facade.HorizonWorld;
import net.minecraft.client.renderer.BiomeColors;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.world.level.BlockAndTintGetter;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.state.BlockState;

/**
 * FACADE BlockColors: deterministic block tint colours for schematic and icon rendering, resolving
 * biome-dependent tints (water, grass, foliage, dry foliage) through the biome at the position.
 * Vanilla's default colours are used when no biome is available; everything else is white.
 *
 * <p>Tints are tint-index aware: a negative tint index means "not tinted" ({@code -1}), while a
 * non-negative index resolves the block's tint by block id (water blue, foliage/leaves green,
 * grass/plants green, lily pad green, everything else white).
 */
public class BlockColors {
    public static final int HORIZON_WATER_COLOR = 0x3F76E4;
    public static final int HORIZON_LEAVES_COLOR = 0x59AE30;
    public static final int HORIZON_GRASS_COLOR = 0x79C05A;
    public static final int HORIZON_LILY_PAD_COLOR = 0x208030;
    public static final int HORIZON_SPRUCE_LEAVES_COLOR = 0x619961;
    public static final int HORIZON_BIRCH_LEAVES_COLOR = 0x80A755;
    public static final int HORIZON_DRY_FOLIAGE_COLOR = 0x5C3C32;

    public BlockColors() {}

    public static BlockColors createDefault() {
        return new BlockColors();
    }

    public int getColor(BlockState state, Level level, BlockPos pos) {
        return this.getColor(state, (BlockAndTintGetter) level, pos, 0);
    }

    public int getColor(BlockState state, BlockAndTintGetter level, BlockPos pos, int tintIndex) {
        if (state == null || tintIndex < 0) return -1;
        String path = null;
        try {
            if (state.getBlock() != null) path = state.getBlock().horizon$id();
        } catch (Throwable ignored) {}
        if (path == null || path.isEmpty()) return 0xFFFFFF;
        int colon = path.indexOf(':');
        if (colon >= 0) path = colon + 1 < path.length() ? path.substring(colon + 1) : "";
        if (path.isEmpty()) return 0xFFFFFF;
        switch (path) {
            case "water", "flowing_water", "bubble_column", "water_cauldron" -> {
                return horizon$waterColor(level, pos);
            }
            case "grass_block" -> {
                if (tintIndex != 0) return 0xFFFFFF;
                return horizon$grassColor(level, pos);
            }
            case "spruce_leaves" -> {
                return HORIZON_SPRUCE_LEAVES_COLOR;
            }
            case "birch_leaves" -> {
                return HORIZON_BIRCH_LEAVES_COLOR;
            }
            case "leaf_litter" -> {
                return horizon$dryFoliageColor(level, pos);
            }
            case "lily_pad" -> {
                return HORIZON_LILY_PAD_COLOR;
            }
            case "tall_grass", "large_fern" -> {
                return horizon$tallGrassColor(level, pos, path);
            }
            case "grass", "short_grass", "fern", "sugar_cane",
                 "seagrass", "tall_seagrass", "pink_petals", "wildflowers" -> {
                return horizon$grassColor(level, pos);
            }
            default -> {
                // fall through to leaves/vine and the default tint table
            }
        }
        if (path.contains("leaves") || "vine".equals(path)) {
            return horizon$foliageColor(level, pos);
        }
        return horizon$tint(path);
    }

    private static int horizon$grassColor(BlockAndTintGetter level, BlockPos pos) {
        if (level != null && pos != null) {
            try {
                return BiomeColors.getAverageGrassColor(level, pos) & 0xFFFFFF;
            } catch (Throwable ignored) {
                // fall through to the biome/direct fallback
            }
        }
        Biome biome = horizon$biomeAt(level, pos);
        if (biome != null && pos != null) return biome.getGrassColor(pos.getX(), pos.getZ()) & 0xFFFFFF;
        return HORIZON_GRASS_COLOR;
    }

    private static int horizon$tallGrassColor(BlockAndTintGetter level, BlockPos pos, String path) {
        if (level != null && pos != null) {
            try {
                BlockState below = level.getBlockState(pos.below());
                if (below != null && below.getBlock() != null) {
                    String belowId = below.getBlock().horizon$id();
                    if (belowId != null) {
                        int colon = belowId.indexOf(':');
                        String belowPath = colon >= 0 && colon + 1 < belowId.length()
                            ? belowId.substring(colon + 1) : belowId;
                        if ("tall_grass".equals(belowPath) || "large_fern".equals(belowPath)) {
                            return BiomeColors.getAverageGrassColor(level, pos.below()) & 0xFFFFFF;
                        }
                    }
                }
            } catch (Throwable ignored) {
                // fall through to the position's own grass tint
            }
            return horizon$grassColor(level, pos);
        }
        Biome biome = horizon$biomeAt(level, pos);
        if (biome != null && pos != null) return biome.getGrassColor(pos.getX(), pos.getZ()) & 0xFFFFFF;
        return HORIZON_GRASS_COLOR;
    }

    private static int horizon$foliageColor(BlockAndTintGetter level, BlockPos pos) {
        if (level != null && pos != null) {
            try {
                return BiomeColors.getAverageFoliageColor(level, pos) & 0xFFFFFF;
            } catch (Throwable ignored) {
                // fall through to the biome/direct fallback
            }
        }
        Biome biome = horizon$biomeAt(level, pos);
        return biome != null ? biome.getFoliageColor() & 0xFFFFFF : HORIZON_LEAVES_COLOR;
    }

    private static int horizon$dryFoliageColor(BlockAndTintGetter level, BlockPos pos) {
        if (level != null && pos != null) {
            try {
                return BiomeColors.getAverageDryFoliageColor(level, pos) & 0xFFFFFF;
            } catch (Throwable ignored) {
                // fall through to the biome/direct fallback
            }
        }
        Biome biome = horizon$biomeAt(level, pos);
        return biome != null ? biome.getDryFoliageColor() & 0xFFFFFF : HORIZON_DRY_FOLIAGE_COLOR;
    }

    private static int horizon$waterColor(BlockAndTintGetter level, BlockPos pos) {
        if (level != null && pos != null) {
            try {
                return BiomeColors.getAverageWaterColor(level, pos) & 0xFFFFFF;
            } catch (Throwable ignored) {
                // fall through to the biome/direct fallback
            }
        }
        Biome biome = horizon$biomeAt(level, pos);
        return biome != null ? biome.getWaterColor() & 0xFFFFFF : HORIZON_WATER_COLOR;
    }

    private static Biome horizon$biomeAt(BlockAndTintGetter level, BlockPos pos) {
        if (pos == null) return null;
        try {
            if (level instanceof Level l) {
                Holder<Biome> holder = l.getBiome(pos);
                if (holder != null && holder.value() != null) return holder.value();
            }
        } catch (Throwable ignored) {}
        try {
            Holder<Biome> holder = HorizonWorld.getBiome(pos);
            if (holder != null) return holder.value();
        } catch (Throwable ignored) {}
        return null;
    }

    /** True when the block id path carries a block tint (used by the facade model for tintIndex). */
    public static boolean horizon$isTintedPath(String path) {
        if (path == null) return false;
        int colon = path.indexOf(':');
        if (colon >= 0) path = colon + 1 < path.length() ? path.substring(colon + 1) : "";
        return !"grass_block".equals(path) && horizon$tint(path) != 0xFFFFFF;
    }

    private static int horizon$tint(String path) {
        if (path == null) return 0xFFFFFF;
        switch (path) {
            case "water", "flowing_water", "bubble_column", "water_cauldron" -> {
                return HORIZON_WATER_COLOR;
            }
            case "lily_pad" -> {
                return HORIZON_LILY_PAD_COLOR;
            }
            case "spruce_leaves" -> {
                return HORIZON_SPRUCE_LEAVES_COLOR;
            }
            case "birch_leaves" -> {
                return HORIZON_BIRCH_LEAVES_COLOR;
            }
            case "leaf_litter" -> {
                return HORIZON_DRY_FOLIAGE_COLOR;
            }
            case "grass_block", "grass", "short_grass", "tall_grass", "fern", "large_fern",
                 "sugar_cane", "seagrass", "tall_seagrass", "pink_petals", "wildflowers" -> {
                return HORIZON_GRASS_COLOR;
            }
            default -> {
                // check leaves below
            }
        }
        if (path.contains("leaves") || "vine".equals(path)) return HORIZON_LEAVES_COLOR;
        return 0xFFFFFF;
    }
}
