package net.minecraft.client.renderer;

import net.minecraft.util.ARGB;
import net.minecraft.util.Mth;
import net.minecraft.world.level.dimension.DimensionType;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE DimensionSpecialEffects: sky/fog properties of a dimension. Litematica's WorldSchematic
 * creates an OverworldEffects by default and calls forType(dimensionType); Tweakeroo patches
 * NetherEffects.isFoggyAt and reads SkyType.
 */
public abstract class DimensionSpecialEffects {
    private static final DimensionSpecialEffects OVERWORLD_EFFECTS = new OverworldEffects();
    private static final DimensionSpecialEffects NETHER_EFFECTS = new NetherEffects();
    private static final DimensionSpecialEffects END_EFFECTS = new EndEffects();

    private final float cloudLevel;
    private final boolean hasGround;
    private final SkyType skyType;
    private final boolean forceBrightLightmap;
    private final boolean constantAmbientLight;

    public DimensionSpecialEffects(float cloudLevel, boolean hasGround, SkyType skyType,
                                   boolean forceBrightLightmap, boolean constantAmbientLight) {
        this.cloudLevel = cloudLevel;
        this.hasGround = hasGround;
        this.skyType = skyType;
        this.forceBrightLightmap = forceBrightLightmap;
        this.constantAmbientLight = constantAmbientLight;
    }

    public static DimensionSpecialEffects forType(DimensionType type) {
        if (type == null) return OVERWORLD_EFFECTS;
        if (type.hasCeiling()) return NETHER_EFFECTS;
        if (!type.hasSkyLight()) return END_EFFECTS;
        return OVERWORLD_EFFECTS;
    }

    public boolean isSunriseOrSunset(float sunAngle) {
        return false;
    }

    public int getSunriseOrSunsetColor(float sunAngle) {
        return 0;
    }

    public float getCloudHeight() {
        return this.cloudLevel;
    }

    public boolean hasGround() {
        return this.hasGround;
    }

    public Vec3 getBrightnessDependentFogColor(Vec3 color, float brightness) {
        return null;
    }

    public boolean isFoggyAt(int x, int z) {
        return false;
    }

    public SkyType skyType() {
        return this.skyType;
    }

    public boolean forceBrightLightmap() {
        return this.forceBrightLightmap;
    }

    public boolean constantAmbientLight() {
        return this.constantAmbientLight;
    }

    public enum SkyType {
        NONE,
        OVERWORLD,
        END
    }

    public static class OverworldEffects extends DimensionSpecialEffects {
        public static final int CLOUD_LEVEL = 192;
        private static final float SUNRISE_AND_SUNSET_TIMESPAN = 0.4F;

        public OverworldEffects() {
            super(192.0F, true, SkyType.OVERWORLD, false, false);
        }

        @Override
        public boolean isSunriseOrSunset(float sunAngle) {
            float f = Mth.cos(sunAngle * 6.2831855F);
            return f >= -0.4F && f <= 0.4F;
        }

        @Override
        public int getSunriseOrSunsetColor(float sunAngle) {
            float f = Mth.cos(sunAngle * 6.2831855F);
            float g = f / 0.4F * 0.5F + 0.5F;
            float h = Mth.square(1.0F - (1.0F - Mth.sin(g * 3.1415927F)) * 0.99F);
            float r = g * 0.3F + 0.7F;
            float b = g * g * 0.7F + 0.2F;
            return ARGB.colorFromFloat(h, r, b, 0.2F);
        }

        @Override
        public Vec3 getBrightnessDependentFogColor(Vec3 color, float brightness) {
            return color.multiply(brightness * 0.94F + 0.06F, brightness * 0.94F + 0.06F, brightness * 0.91F + 0.09F);
        }

        @Override
        public boolean isFoggyAt(int x, int z) {
            return false;
        }
    }

    public static class NetherEffects extends DimensionSpecialEffects {
        public NetherEffects() {
            super(Float.NaN, true, SkyType.NONE, false, true);
        }

        @Override
        public Vec3 getBrightnessDependentFogColor(Vec3 color, float brightness) {
            return color;
        }

        @Override
        public boolean isFoggyAt(int x, int z) {
            return true;
        }
    }

    public static class EndEffects extends DimensionSpecialEffects {
        public EndEffects() {
            super(Float.NaN, false, SkyType.END, true, false);
        }

        @Override
        public Vec3 getBrightnessDependentFogColor(Vec3 color, float brightness) {
            return color.scale(0.15000000596046448);
        }

        @Override
        public boolean isFoggyAt(int x, int z) {
            return false;
        }
    }
}
