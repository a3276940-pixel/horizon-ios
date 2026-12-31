package net.minecraft.world.level.levelgen.synth;

import java.util.List;
import java.util.TreeSet;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.levelgen.LegacyRandomSource;

/**
 * FACADE PerlinSimplexNoise: the 1.21.5 multi-octave simplex noise (ported from
 * {@code horizon-core::noise::v1215::perlin_simplex}), constructed with a sorted set of octaves and
 * evaluated through {@link #getValue(double, double, boolean)}.
 */
public class PerlinSimplexNoise {
    /** {@code 9.223372E18F} promoted to double in 1.21.5: exactly 2^63. */
    private static final double NETHER_SEED_MULTIPLIER = (double) 9.223372E18F;

    private final SimplexNoise[] noiseLevels;
    private final double highestFreqValueFactor;
    private final double highestFreqInputFactor;

    public PerlinSimplexNoise(RandomSource random, List<Integer> octaves) {
        if (random == null) random = RandomSource.create(0L);
        TreeSet<Integer> set = new TreeSet<>();
        if (octaves != null) {
            for (Integer octave : octaves) {
                if (octave != null) set.add(octave);
            }
        }
        if (set.isEmpty()) throw new IllegalArgumentException("Need some octaves!");
        int first = set.first();
        int last = set.last();
        int negFirst = -first;
        int total = negFirst + last + 1;
        if (total < 1) throw new IllegalArgumentException("Total number of octaves needs to be >= 1");
        SimplexNoise base = new SimplexNoise(random);
        SimplexNoise[] levels = new SimplexNoise[total];
        int baseIndex = last;
        if (baseIndex >= 0 && baseIndex < total && set.contains(0)) {
            levels[baseIndex] = base;
        }
        for (int index = last + 1; index < total; index++) {
            if (index >= 0 && set.contains(last - index)) {
                levels[index] = new SimplexNoise(random);
            } else {
                consumeCount(random, 262);
            }
        }
        if (last > 0) {
            long seed = (long) (base.getValue(base.xo, base.yo, base.zo) * NETHER_SEED_MULTIPLIER);
            LegacyRandomSource lower = new LegacyRandomSource(seed);
            for (int index = last - 1; index >= 0; index--) {
                if (index < total && set.contains(last - index)) {
                    levels[index] = new SimplexNoise(lower);
                } else {
                    consumeCount(lower, 262);
                }
            }
        }
        this.noiseLevels = levels;
        this.highestFreqInputFactor = powerOfTwo(last);
        this.highestFreqValueFactor = 1.0 / (powerOfTwo(total) - 1.0);
    }

    private static void consumeCount(RandomSource random, int count) {
        for (int i = 0; i < count; i++) random.nextInt();
    }

    private static double powerOfTwo(int exponent) {
        return Math.pow(2.0, (double) exponent);
    }

    public double getValue(double x, double z, boolean useOffset) {
        double sum = 0.0;
        double inputFactor = this.highestFreqInputFactor;
        double valueFactor = this.highestFreqValueFactor;
        for (SimplexNoise noise : this.noiseLevels) {
            if (noise != null) {
                sum += noise.getValue(
                    x * inputFactor + (useOffset ? noise.xo : 0.0),
                    z * inputFactor + (useOffset ? noise.yo : 0.0)) * valueFactor;
            }
            inputFactor /= 2.0;
            valueFactor *= 2.0;
        }
        return sum;
    }
}
