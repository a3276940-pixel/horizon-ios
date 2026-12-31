package net.minecraft.world.level.biome;

import dev.horizon.facade.HorizonBiomes;
import dev.horizon.facade.HorizonWorld;
import java.security.MessageDigest;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;

/**
 * FACADE BiomeManager: vanilla's biome zoom lookup over Horizon's world snapshot (4×4×4 quart
 * cells), with the exact 8-corner fiddled-distance algorithm and seed obfuscation of vanilla
 * 1.21.5. When constructed without a source it falls back to {@link HorizonWorld#getNoiseBiome}.
 */
public class BiomeManager {
    public static final int CHUNK_CENTER_QUART = 2;
    private static final int ZOOM_BITS = 2;
    private static final int ZOOM = 4;
    private static final int ZOOM_MASK = 3;
    private final NoiseBiomeSource noiseBiomeSource;
    private final long biomeZoomSeed;

    public interface NoiseBiomeSource {
        Holder<Biome> getNoiseBiome(int x, int y, int z);
    }

    public BiomeManager(NoiseBiomeSource source, long seed) {
        this.noiseBiomeSource = source;
        this.biomeZoomSeed = seed;
    }

    /**
     * Vanilla's seed obfuscation: SHA-256 of the seed's 8 little-endian bytes, the first 8 digest
     * bytes read as a little-endian long (Guava {@code Hashing.sha256().hashLong(seed).asLong()}).
     */
    public static long obfuscateSeed(long seed) {
        try {
            MessageDigest digest = MessageDigest.getInstance("SHA-256");
            byte[] input = new byte[8];
            for (int i = 0; i < 8; i++) input[i] = (byte) (seed >>> (i * 8));
            byte[] hash = digest.digest(input);
            long value = 0L;
            for (int i = 7; i >= 0; i--) value = (value << 8) | (hash[i] & 0xFFL);
            return value;
        } catch (Throwable ignored) {
            return seed;
        }
    }

    public BiomeManager withDifferentSource(NoiseBiomeSource source) {
        return new BiomeManager(source, this.biomeZoomSeed);
    }

    private static long next(long seed, long salt) {
        return seed * (seed * 6364136223846793005L + 1442695040888963407L) + salt;
    }

    private static double getFiddle(long value) {
        double uniform = (double) Math.floorMod(value >> 24, 1024L) / 1024.0;
        return (uniform - 0.5) * 0.9;
    }

    private static double square(double v) {
        return v * v;
    }

    private static double getFiddledDistance(long seed, int x, int y, int z,
                                             double distanceX, double distanceY, double distanceZ) {
        long rval = next(seed, x);
        rval = next(rval, y);
        rval = next(rval, z);
        rval = next(rval, x);
        rval = next(rval, y);
        rval = next(rval, z);
        double fiddleX = getFiddle(rval);
        rval = next(rval, seed);
        double fiddleY = getFiddle(rval);
        rval = next(rval, seed);
        double fiddleZ = getFiddle(rval);
        return square(distanceZ + fiddleZ) + square(distanceY + fiddleY) + square(distanceX + fiddleX);
    }

    public Holder<Biome> getBiome(BlockPos pos) {
        if (pos == null) return HorizonBiomes.empty();
        int absX = pos.getX() - 2;
        int absY = pos.getY() - 2;
        int absZ = pos.getZ() - 2;
        int parentX = absX >> ZOOM_BITS;
        int parentY = absY >> ZOOM_BITS;
        int parentZ = absZ >> ZOOM_BITS;
        double fractX = (double) (absX & ZOOM_MASK) / 4.0;
        double fractY = (double) (absY & ZOOM_MASK) / 4.0;
        double fractZ = (double) (absZ & ZOOM_MASK) / 4.0;
        int minI = 0;
        double minFiddledDistance = Double.POSITIVE_INFINITY;
        for (int i = 0; i < 8; i++) {
            boolean xEven = (i & 4) == 0;
            boolean yEven = (i & 2) == 0;
            boolean zEven = (i & 1) == 0;
            int cornerX = xEven ? parentX : parentX + 1;
            int cornerY = yEven ? parentY : parentY + 1;
            int cornerZ = zEven ? parentZ : parentZ + 1;
            double distanceX = xEven ? fractX : fractX - 1.0;
            double distanceY = yEven ? fractY : fractY - 1.0;
            double distanceZ = zEven ? fractZ : fractZ - 1.0;
            double nextDistance = getFiddledDistance(this.biomeZoomSeed, cornerX, cornerY, cornerZ,
                distanceX, distanceY, distanceZ);
            if (minFiddledDistance > nextDistance) {
                minI = i;
                minFiddledDistance = nextDistance;
            }
        }
        int biomeX = (minI & 4) == 0 ? parentX : parentX + 1;
        int biomeY = (minI & 2) == 0 ? parentY : parentY + 1;
        int biomeZ = (minI & 1) == 0 ? parentZ : parentZ + 1;
        return this.getNoiseBiomeAtQuart(biomeX, biomeY, biomeZ);
    }

    public Holder<Biome> getNoiseBiomeAtPosition(double x, double y, double z) {
        int quartX = ((int) Math.floor(x)) >> ZOOM_BITS;
        int quartY = ((int) Math.floor(y)) >> ZOOM_BITS;
        int quartZ = ((int) Math.floor(z)) >> ZOOM_BITS;
        return this.getNoiseBiomeAtQuart(quartX, quartY, quartZ);
    }

    public Holder<Biome> getNoiseBiomeAtPosition(BlockPos pos) {
        if (pos == null) return HorizonBiomes.empty();
        return this.getNoiseBiomeAtQuart(pos.getX() >> ZOOM_BITS, pos.getY() >> ZOOM_BITS, pos.getZ() >> ZOOM_BITS);
    }

    public Holder<Biome> getNoiseBiomeAtQuart(int x, int y, int z) {
        if (this.noiseBiomeSource != null) {
            try {
                Holder<Biome> holder = this.noiseBiomeSource.getNoiseBiome(x, y, z);
                if (holder != null) return holder;
            } catch (Throwable ignored) {
                // fall through to the snapshot
            }
        }
        try {
            Holder<Biome> holder = HorizonWorld.getNoiseBiome(x, y, z);
            return holder != null ? holder : HorizonBiomes.empty();
        } catch (Throwable ignored) {
            return HorizonBiomes.empty();
        }
    }
}
