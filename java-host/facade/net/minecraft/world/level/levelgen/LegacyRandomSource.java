package net.minecraft.world.level.levelgen;

import java.util.concurrent.atomic.AtomicLong;
import net.minecraft.core.BlockPos;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.RandomSource;

/**
 * FACADE LegacyRandomSource: a working 48-bit LCG RandomSource (the same generator vanilla's
 * LegacyRandomSource/BitRandomSource use). Litematica calls RandomSource.create().nextBoolean()
 * during world join; the generated stub had no methods, so interface dispatch failed with
 * AbstractMethodError.
 */
public class LegacyRandomSource implements BitRandomSource {
    private static final long MULTIPLIER = 25214903917L;
    private static final long INCREMENT = 11L;
    private static final long MODULUS_MASK = 281474976710655L;
    private static final double DOUBLE_UNIT = 1.1102230246251565E-16;
    private static final float FLOAT_UNIT = 5.9604645E-8F;

    private final AtomicLong seed;
    private double nextNextGaussian;
    private boolean haveNextNextGaussian;

    public LegacyRandomSource(long seed) {
        this.seed = new AtomicLong();
        this.setSeed(seed);
    }

    /** Raw 48-bit generator state (no seed scrambling), used by the positional factory's {@code at}. */
    private LegacyRandomSource(long state, boolean rawState) {
        this.seed = new AtomicLong(state & MODULUS_MASK);
        this.haveNextNextGaussian = false;
    }

    /** Builds a generator from an already-masked 48-bit state, matching Rust's {@code LegacyRandom::from_state}. */
    public static LegacyRandomSource horizon$fromState(long state) {
        return new LegacyRandomSource(state, true);
    }

    public LegacyRandomSource() {
        this(java.util.concurrent.ThreadLocalRandom.current().nextLong());
    }

    @Override public RandomSource fork() {
        return new LegacyRandomSource(this.nextLong());
    }

    @Override public PositionalRandomFactory forkPositional() {
        return new HorizonPositionalRandomFactory(this.nextLong());
    }

    @Override public void setSeed(long seed) {
        this.seed.set((seed ^ MULTIPLIER) & MODULUS_MASK);
        this.haveNextNextGaussian = false;
    }

    /** BitRandomSource.next(int bits). */
    public int next(int bits) {
        long s = (this.seed.get() * MULTIPLIER + INCREMENT) & MODULUS_MASK;
        this.seed.set(s);
        return (int) (s >>> (48 - bits));
    }

    @Override public int nextInt() {
        return this.next(32);
    }

    @Override public int nextInt(int bound) {
        if (bound <= 0) throw new IllegalArgumentException("Bound must be positive");
        int r = this.next(31);
        int m = bound - 1;
        if ((bound & m) == 0) return (int) ((bound * (long) r) >> 31);
        int u = r;
        while (u - (r = u % bound) + m < 0) u = this.next(31);
        return r;
    }

    @Override public long nextLong() {
        return ((long) this.next(32) << 32) + (long) this.next(32);
    }

    @Override public boolean nextBoolean() {
        return this.next(1) != 0;
    }

    @Override public float nextFloat() {
        return this.next(24) * FLOAT_UNIT;
    }

    @Override public double nextDouble() {
        return (((long) this.next(26) << 27) + (long) this.next(27)) * DOUBLE_UNIT;
    }

    @Override public double nextGaussian() {
        if (this.haveNextNextGaussian) {
            this.haveNextNextGaussian = false;
            return this.nextNextGaussian;
        }
        double v1, v2, s;
        do {
            v1 = 2.0 * this.nextDouble() - 1.0;
            v2 = 2.0 * this.nextDouble() - 1.0;
            s = v1 * v1 + v2 * v2;
        } while (s >= 1.0 || s == 0.0);
        double multiplier = StrictMath.sqrt(-2.0 * StrictMath.log(s) / s);
        this.nextNextGaussian = v2 * multiplier;
        this.haveNextNextGaussian = true;
        return v1 * multiplier;
    }

    /** Public nested factory helper (remapped LegacyRandomSource stays in net.minecraft while the facade
     * helper keeps its named package, so it must be public for cross-package access). */
    public static final class HorizonPositionalRandomFactory implements PositionalRandomFactory {
        private final long seed;
        /** Precomputed 48-bit base state: (seed ^ MULTIPLIER) & MASK, matching Rust's LegacyPositionalRandom.base. */
        private final long base;

        public HorizonPositionalRandomFactory(long seed) {
            this.seed = seed;
            this.base = (seed ^ MULTIPLIER) & MODULUS_MASK;
        }

        @Override public RandomSource at(int x, int y, int z) {
            // Mth.getSeed / horizon_core::random::position_seed
            long mixed = (long) (x * 3129871) ^ ((long) z * 116129781L) ^ (long) y;
            mixed = mixed * mixed * 42317861L + mixed * 11L;
            long posSeed = mixed >> 16;
            return LegacyRandomSource.horizon$fromState((posSeed & MODULUS_MASK) ^ this.base);
        }

        @Override public RandomSource fromSeed(long seed) {
            return new LegacyRandomSource(seed);
        }

        @Override public RandomSource fromHashOf(String name) {
            long hash = name != null ? (long) name.hashCode() : 0L;
            return new LegacyRandomSource(hash ^ this.seed);
        }

        @Override public RandomSource fromHashOf(ResourceLocation id) {
            long hash = id != null ? (long) id.toString().hashCode() : 0L;
            return new LegacyRandomSource(hash ^ this.seed);
        }

        @Override public void parityConfigString(StringBuilder builder) {
            if (builder != null) builder.append("LegacyRandomSource{seed=").append(this.seed).append('}');
        }
    }
}
