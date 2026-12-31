package net.minecraft.world.level.levelgen.synth;

import net.minecraft.util.Mth;
import net.minecraft.util.RandomSource;

/**
 * FACADE SimplexNoise: the 1.21.5 double-precision simplex noise (ported from
 * {@code horizon-core::noise::v1215::simplex}), used by biome grass colour noise and other
 * world-generation callers. Gradients and floor semantics follow vanilla's {@code SimplexNoise}.
 */
public class SimplexNoise {
    private static final double SQRT_3 = Math.sqrt(3.0);
    private static final double F2 = 0.5 * (SQRT_3 - 1.0);
    private static final double G2 = (3.0 - SQRT_3) / 6.0;

    /** The 16-entry gradient table of 1.21.5 SimplexNoise/ImprovedNoise (indices 0..11 are used). */
    private static final int[][] GRADIENTS = {
        {1, 1, 0},
        {-1, 1, 0},
        {1, -1, 0},
        {-1, -1, 0},
        {1, 0, 1},
        {-1, 0, 1},
        {1, 0, -1},
        {-1, 0, -1},
        {0, 1, 1},
        {0, -1, 1},
        {0, 1, -1},
        {0, -1, -1},
        {1, 1, 0},
        {0, -1, 1},
        {-1, 1, 0},
        {0, -1, -1},
    };

    private final int[] p = new int[512];
    public final double xo;
    public final double yo;
    public final double zo;

    public SimplexNoise(RandomSource random) {
        if (random == null) random = RandomSource.create(0L);
        this.xo = random.nextDouble() * 256.0;
        this.yo = random.nextDouble() * 256.0;
        this.zo = random.nextDouble() * 256.0;
        for (int i = 0; i < 256; i++) this.p[i] = i;
        for (int i = 0; i < 256; i++) {
            int j = random.nextInt(256 - i);
            int k = this.p[i];
            this.p[i] = this.p[i + j];
            this.p[i + j] = k;
        }
    }

    private int perm(int index) {
        return this.p[index & 0xFF];
    }

    private static double gradientDot(int[] gradient, double x, double y, double z) {
        return gradient[0] * x + gradient[1] * y + gradient[2] * z;
    }

    private static double cornerNoise3d(int index, double x, double y, double z, double radius) {
        double att = radius - x * x - y * y - z * z;
        if (att < 0.0) return 0.0;
        att *= att;
        return att * att * gradientDot(GRADIENTS[index], x, y, z);
    }

    /** 2D simplex noise: vanilla 1.21.5 {@code getValue(double, double)}. */
    public double getValue(double x, double y) {
        double s = (x + y) * F2;
        int i = Mth.floor(x + s);
        int j = Mth.floor(y + s);
        // Java adds the two ints before widening: overflow wraps like int.
        double t = (double) (i + j) * G2;
        double x0 = (double) i - t;
        double y0 = (double) j - t;
        double dx0 = x - x0;
        double dy0 = y - y0;
        int i1;
        int j1;
        if (dx0 > dy0) {
            i1 = 1;
            j1 = 0;
        } else {
            i1 = 0;
            j1 = 1;
        }
        double dx1 = dx0 - (double) i1 + G2;
        double dy1 = dy0 - (double) j1 + G2;
        double dx2 = dx0 - 1.0 + 2.0 * G2;
        double dy2 = dy0 - 1.0 + 2.0 * G2;
        int ci = i & 0xFF;
        int cj = j & 0xFF;
        int g0 = perm(ci + perm(cj)) % 12;
        int g1 = perm(ci + i1 + perm(cj + j1)) % 12;
        int g2 = perm(ci + 1 + perm(cj + 1)) % 12;
        double n0 = cornerNoise3d(g0, dx0, dy0, 0.0, 0.5);
        double n1 = cornerNoise3d(g1, dx1, dy1, 0.0, 0.5);
        double n2 = cornerNoise3d(g2, dx2, dy2, 0.0, 0.5);
        return 70.0 * (n0 + n1 + n2);
    }

    /** 3D simplex noise: vanilla 1.21.5 {@code getValue(double, double, double)}. */
    public double getValue(double x, double y, double z) {
        double s = (x + y + z) * 0.3333333333333333;
        int i = Mth.floor(x + s);
        int j = Mth.floor(y + s);
        int k = Mth.floor(z + s);
        double t = (double) (i + j + k) * 0.16666666666666666;
        double x0 = (double) i - t;
        double y0 = (double) j - t;
        double z0 = (double) k - t;
        double dx0 = x - x0;
        double dy0 = y - y0;
        double dz0 = z - z0;
        int i1;
        int j1;
        int k1;
        int i2;
        int j2;
        int k2;
        if (dx0 >= dy0) {
            if (dy0 >= dz0) {
                i1 = 1; j1 = 0; k1 = 0;
                i2 = 1; j2 = 1; k2 = 0;
            } else if (dx0 >= dz0) {
                i1 = 1; j1 = 0; k1 = 0;
                i2 = 1; j2 = 0; k2 = 1;
            } else {
                i1 = 0; j1 = 0; k1 = 1;
                i2 = 1; j2 = 0; k2 = 1;
            }
        } else if (dy0 < dz0) {
            i1 = 0; j1 = 0; k1 = 1;
            i2 = 0; j2 = 1; k2 = 1;
        } else if (dx0 < dz0) {
            i1 = 0; j1 = 1; k1 = 0;
            i2 = 0; j2 = 1; k2 = 1;
        } else {
            i1 = 0; j1 = 1; k1 = 0;
            i2 = 1; j2 = 1; k2 = 0;
        }
        double dx1 = dx0 - (double) i1 + 0.16666666666666666;
        double dy1 = dy0 - (double) j1 + 0.16666666666666666;
        double dz1 = dz0 - (double) k1 + 0.16666666666666666;
        double dx2 = dx0 - (double) i2 + 0.3333333333333333;
        double dy2 = dy0 - (double) j2 + 0.3333333333333333;
        double dz2 = dz0 - (double) k2 + 0.3333333333333333;
        double dx3 = dx0 - 1.0 + 0.5;
        double dy3 = dy0 - 1.0 + 0.5;
        double dz3 = dz0 - 1.0 + 0.5;
        int ci = i & 0xFF;
        int cj = j & 0xFF;
        int ck = k & 0xFF;
        int g0 = perm(ci + perm(cj + perm(ck))) % 12;
        int g1 = perm(ci + i1 + perm(cj + j1 + perm(ck + k1))) % 12;
        int g2 = perm(ci + i2 + perm(cj + j2 + perm(ck + k2))) % 12;
        int g3 = perm(ci + 1 + perm(cj + 1 + perm(ck + 1))) % 12;
        double n0 = cornerNoise3d(g0, dx0, dy0, dz0, 0.6);
        double n1 = cornerNoise3d(g1, dx1, dy1, dz1, 0.6);
        double n2 = cornerNoise3d(g2, dx2, dy2, dz2, 0.6);
        double n3 = cornerNoise3d(g3, dx3, dy3, dz3, 0.6);
        return 32.0 * (n0 + n1 + n2 + n3);
    }

    /** Alias for {@link #getValue(double, double)} (Rust port name {@code get_value_2d}). */
    public double getValue2D(double x, double y) {
        return this.getValue(x, y);
    }

    /** Alias for {@link #getValue(double, double, double)} (Rust port name {@code get_value_3d}). */
    public double getValue3D(double x, double y, double z) {
        return this.getValue(x, y, z);
    }
}
