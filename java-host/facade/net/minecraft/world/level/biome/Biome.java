package net.minecraft.world.level.biome;

import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.levelgen.LegacyRandomSource;
import net.minecraft.world.level.levelgen.synth.PerlinSimplexNoise;

/**
 * FACADE Biome: a placeholder biome identity from Horizon's snapshot biome palette. The registry
 * key/id is carried by the {@code Holder<Biome>} from {@code Level.getBiome(BlockPos)}; colours and
 * climate arrive through {@code Bridge.setBiomeColors} / {@code Bridge.setBiomeClimate} (vanilla
 * plains-like defaults until then). Grass colours honour the fed grass modifier: 1 = dark forest
 * blend, 2 = swamp noise blend with {@link #BIOME_INFO_NOISE}.
 */
public final class Biome {
    public static final PerlinSimplexNoise BIOME_INFO_NOISE = horizon$createBiomeInfoNoise();

    private final String horizonId;
    private int horizonGrassColor = 9551193;
    private int horizonFoliageColor = 7842607;
    private int horizonDryFoliageColor = 6111280;
    private int horizonWaterColor = 4159204;
    private int horizonSkyColor = 7907327;
    private int horizonFogColor = 12638463;
    private int horizonWaterFogColor = 329011;
    private int horizonGrassModifier = 0;
    private float horizonTemperature = 0.5F;
    private float horizonDownfall = 0.5F;

    public Biome(String id) {
        this.horizonId = id;
    }

    private static PerlinSimplexNoise horizon$createBiomeInfoNoise() {
        try {
            return new PerlinSimplexNoise(new LegacyRandomSource(2345L), List.of(0));
        } catch (Throwable ignored) {
            return null;
        }
    }

    public String horizon$id() {
        return this.horizonId;
    }

    /** Horizon: packed 0xRRGGBB grass, foliage and water colours (legacy three-colour feed). */
    public void horizon$setColors(int grass, int foliage, int water) {
        this.horizonGrassColor = grass & 0xFFFFFF;
        this.horizonFoliageColor = foliage & 0xFFFFFF;
        this.horizonWaterColor = water & 0xFFFFFF;
    }

    /** Horizon: packed 0xRRGGBB grass, foliage, dry foliage and water colours (seven-colour feed). */
    public void horizon$setColors(int grass, int foliage, int dryFoliage, int water) {
        this.horizonGrassColor = grass & 0xFFFFFF;
        this.horizonFoliageColor = foliage & 0xFFFFFF;
        this.horizonDryFoliageColor = dryFoliage & 0xFFFFFF;
        this.horizonWaterColor = water & 0xFFFFFF;
    }

    /** Horizon: packed 0xRRGGBB sky, fog and water fog colours; zero means "not fed". */
    public void horizon$setEnvironment(int sky, int fog, int waterFog) {
        if (sky != 0) this.horizonSkyColor = sky & 0xFFFFFF;
        if (fog != 0) this.horizonFogColor = fog & 0xFFFFFF;
        if (waterFog != 0) this.horizonWaterFogColor = waterFog & 0xFFFFFF;
    }

    /**
     * Horizon: grass colour modifier (0 none, 1 dark forest blend, 2 swamp noise blend) and climate
     * from the biome climate feed. The modifier is clamped to 0..2; non-finite values fall back to
     * the plains-like defaults.
     */
    public void horizon$setClimate(int modifier, float temperature, float downfall) {
        int m = modifier;
        if (m < 0 || m > 2) m = 0;
        this.horizonGrassModifier = m;
        this.horizonTemperature = Float.isFinite(temperature) ? temperature : 0.5F;
        this.horizonDownfall = Float.isFinite(downfall) ? downfall : 0.5F;
    }

    /** Horizon: the fed grass modifier (0 none, 1 dark forest, 2 swamp). */
    public int horizon$grassModifier() {
        return this.horizonGrassModifier;
    }

    public boolean hasPrecipitation() {
        return true;
    }

    public float getBaseTemperature() {
        return this.horizonTemperature;
    }

    public float getHeightAdjustedTemperature(BlockPos pos, int seaLevel) {
        return this.getBaseTemperature();
    }

    public int getSkyColor() {
        return this.horizonSkyColor & 0xFFFFFF;
    }

    public int getFogColor() {
        return this.horizonFogColor & 0xFFFFFF;
    }

    public int getWaterColor() {
        return this.horizonWaterColor & 0xFFFFFF;
    }

    public int getWaterFogColor() {
        return this.horizonWaterFogColor & 0xFFFFFF;
    }

    public int getGrassColor(double x, double z) {
        int base = this.horizonGrassColor & 0xFFFFFF;
        int modifier = this.horizonGrassModifier;
        if (modifier == 1) {
            // Dark forest blend.
            return ((base & 0xFEFEFE) + 0x28340A) >> 1;
        }
        if (modifier == 2) {
            // Swamp blend: shift toward the swamp colours where the biome info noise dips.
            PerlinSimplexNoise noise = BIOME_INFO_NOISE;
            double d = noise != null ? noise.getValue(x * 0.0225, z * 0.0225, false) : 0.0;
            return d < -0.1 ? 0x4C763C : 0x6A7039;
        }
        return base;
    }

    public int getFoliageColor() {
        return this.horizonFoliageColor & 0xFFFFFF;
    }

    public int getDryFoliageColor() {
        return this.horizonDryFoliageColor & 0xFFFFFF;
    }

    public boolean coldEnoughToSnow(BlockPos pos, int seaLevel) {
        return false;
    }

    public boolean warmEnoughToRain(BlockPos pos, int seaLevel) {
        return true;
    }
}
