package dev.horizonlab.parity;

import it.unimi.dsi.fastutil.doubles.DoubleArrayList;
import it.unimi.dsi.fastutil.doubles.DoubleList;
import java.io.IOException;
import java.io.PrintWriter;
import java.lang.reflect.Field;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.StringTokenizer;
import java.util.stream.IntStream;
import net.minecraft.util.Mth;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.levelgen.DensityFunction;
import net.minecraft.world.level.levelgen.LegacyRandomSource;
import net.minecraft.world.level.levelgen.XoroshiroRandomSource;
import net.minecraft.world.level.levelgen.synth.BlendedNoise;
import net.minecraft.world.level.levelgen.synth.ImprovedNoise;
import net.minecraft.world.level.levelgen.synth.NoiseUtils;
import net.minecraft.world.level.levelgen.synth.NormalNoise;
import net.minecraft.world.level.levelgen.synth.PerlinNoise;
import net.minecraft.world.level.levelgen.synth.PerlinSimplexNoise;
import net.minecraft.world.level.levelgen.synth.SimplexNoise;

/**
 * 1.21.5 noise oracle. Samples the real 1.21.5 classes through their public
 * API and reads private configuration fields by reflection. One input line
 * produces one output line; doubles are unsigned decimal doubleToLongBits
 * values, RNG states are signed decimal nextLong values.
 */
public final class VanillaNoiseOracle {
    private record BlockContext(int blockX, int blockY, int blockZ)
            implements DensityFunction.FunctionContext {}

    private static int integer(StringTokenizer args) {
        return Integer.parseInt(args.nextToken());
    }

    private static double number(StringTokenizer args) {
        return Double.longBitsToDouble(Long.parseUnsignedLong(args.nextToken(), 16));
    }

    private static double[] numbers(StringTokenizer args) {
        double[] values = new double[integer(args)];
        for (int i = 0; i < values.length; i++) values[i] = number(args);
        return values;
    }

    private static int[] integers(StringTokenizer args) {
        int[] values = new int[integer(args)];
        for (int i = 0; i < values.length; i++) values[i] = integer(args);
        return values;
    }

    private static List<Integer> octaveList(int[] values) {
        List<Integer> list = new ArrayList<>(values.length);
        for (int value : values) list.add(value);
        return list;
    }

    private static DoubleList doubles(double[] values) {
        DoubleArrayList list = new DoubleArrayList(values.length);
        for (double value : values) list.add(value);
        return list;
    }

    private static String bits(double value) {
        return Long.toUnsignedString(Double.doubleToLongBits(value));
    }

    private static String unsigned(long value) {
        return Long.toUnsignedString(value);
    }

    private static Object field(Object object, String name) throws Exception {
        Field field = object.getClass().getDeclaredField(name);
        field.setAccessible(true);
        return field.get(object);
    }

    private static RandomSource random(String stream, long seed) {
        return switch (stream) {
            case "legacy" -> new LegacyRandomSource(seed);
            case "xoroshiro" -> new XoroshiroRandomSource(seed);
            default -> throw new AssertionError("unknown stream");
        };
    }

    private static String permHashBytes(byte[] p) {
        long hash = 0xcbf29ce484222325L;
        for (byte value : p) {
            hash ^= value & 0xff;
            hash *= 0x100000001b3L;
        }
        return unsigned(hash);
    }

    private static String permHashInts(int[] p) {
        long hash = 0xcbf29ce484222325L;
        for (int i = 0; i < 256; i++) {
            hash ^= p[i] & 0xff;
            hash *= 0x100000001b3L;
        }
        return unsigned(hash);
    }

    private static void writePerlin(
            PrintWriter out, int id, String method, PerlinNoise noise, long nextLong)
            throws Exception {
        DoubleList amplitudes = (DoubleList) field(noise, "amplitudes");
        out.print("perlin " + id + " " + method + " " + (int) field(noise, "firstOctave")
                + " " + amplitudes.size());
        for (int i = 0; i < amplitudes.size(); i++) {
            out.print(" " + bits(amplitudes.getDouble(i)));
        }
        out.print(" " + bits((double) field(noise, "lowestFreqInputFactor"))
                + " " + bits((double) field(noise, "lowestFreqValueFactor"))
                + " " + bits((double) field(noise, "maxValue")) + " " + nextLong);
        ImprovedNoise[] levels = (ImprovedNoise[]) field(noise, "noiseLevels");
        for (ImprovedNoise level : levels) {
            if (level == null) {
                out.print(" 0");
            } else {
                out.print(" 1 " + bits(level.xo) + " " + bits(level.yo) + " " + bits(level.zo)
                        + " " + permHashBytes((byte[]) field(level, "p")));
            }
        }
        out.println();
    }

    private static void writeSimplexLevels(PrintWriter out, SimplexNoise[] levels)
            throws Exception {
        for (SimplexNoise level : levels) {
            if (level == null) {
                out.print(" 0");
            } else {
                out.print(" 1 " + bits(level.xo) + " " + bits(level.yo) + " " + bits(level.zo)
                        + " " + permHashInts((int[]) field(level, "p")));
            }
        }
    }

    private static void writeBlended(
            PrintWriter out, int id, String mode, BlendedNoise noise, Long nextLong)
            throws Exception {
        PerlinNoise minLimit = (PerlinNoise) field(noise, "minLimitNoise");
        PerlinNoise maxLimit = (PerlinNoise) field(noise, "maxLimitNoise");
        PerlinNoise main = (PerlinNoise) field(noise, "mainNoise");
        out.print("blended " + id + " " + mode
                + " " + bits((double) field(noise, "xzScale"))
                + " " + bits((double) field(noise, "yScale"))
                + " " + bits((double) field(noise, "xzFactor"))
                + " " + bits((double) field(noise, "yFactor"))
                + " " + bits((double) field(noise, "smearScaleMultiplier"))
                + " " + bits((double) field(noise, "xzMultiplier"))
                + " " + bits((double) field(noise, "yMultiplier"))
                + " " + bits(noise.maxValue())
                + " " + bits(noise.minValue())
                + " " + bits((double) field(minLimit, "maxValue"))
                + " " + bits((double) field(maxLimit, "maxValue"))
                + " " + bits((double) field(main, "maxValue"))
                + " " + (int) field(minLimit, "firstOctave")
                + " " + (int) field(maxLimit, "firstOctave")
                + " " + (int) field(main, "firstOctave"));
        if (nextLong == null) out.println(" none");
        else out.println(" " + nextLong);
    }

    public static void main(String[] paths) throws Exception {
        // BlendedNoise.compute takes DensityFunction.FunctionContext; initializing
        // that interface chain needs the registries bootstrapped.
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        var samplers = new ArrayList<Object>();
        try (var reader = Files.newBufferedReader(Path.of(paths[0]), StandardCharsets.UTF_8);
                var out = new PrintWriter(
                        Files.newBufferedWriter(Path.of(paths[1]), StandardCharsets.UTF_8))) {
            String line;
            while ((line = reader.readLine()) != null) {
                var args = new StringTokenizer(line);
                String operation = args.nextToken();
                switch (operation) {
                    case "wrap" -> out.println("wrap " + bits(PerlinNoise.wrap(number(args))));
                    case "floor" -> {
                        double value = number(args);
                        out.println("floor " + Mth.floor(value) + " " + Mth.lfloor(value));
                    }
                    case "bias" -> {
                        double value = number(args), factor = number(args);
                        out.println("bias " + bits(NoiseUtils.biasTowardsExtreme(value, factor)));
                    }
                    case "improved" -> {
                        String stream = args.nextToken();
                        long seed = Long.parseLong(args.nextToken());
                        RandomSource rng = random(stream, seed);
                        ImprovedNoise noise = new ImprovedNoise(rng);
                        long next = rng.nextLong();
                        int id = samplers.size();
                        out.println("improved " + id + " " + bits(noise.xo) + " " + bits(noise.yo)
                                + " " + bits(noise.zo) + " "
                                + permHashBytes((byte[]) field(noise, "p")) + " " + next);
                        samplers.add(noise);
                    }
                    case "improved_query" -> {
                        int id = integer(args);
                        double x = number(args), y = number(args), z = number(args);
                        double yScale = number(args), yFreq = number(args);
                        double[] derivative = {number(args), number(args), number(args)};
                        ImprovedNoise noise = (ImprovedNoise) samplers.get(id);
                        double plain = noise.noise(x, y, z);
                        double scaled = noise.noise(x, y, z, yScale, yFreq);
                        double withDerivative =
                                noise.noiseWithDerivative(x, y, z, derivative);
                        out.println("improved_query " + id + " " + bits(plain) + " "
                                + bits(scaled) + " " + bits(withDerivative) + " "
                                + bits(derivative[0]) + " " + bits(derivative[1]) + " "
                                + bits(derivative[2]));
                    }
                    case "simplex" -> {
                        String stream = args.nextToken();
                        long seed = Long.parseLong(args.nextToken());
                        RandomSource rng = random(stream, seed);
                        SimplexNoise noise = new SimplexNoise(rng);
                        long next = rng.nextLong();
                        int id = samplers.size();
                        out.println("simplex " + id + " " + bits(noise.xo) + " " + bits(noise.yo)
                                + " " + bits(noise.zo) + " "
                                + permHashInts((int[]) field(noise, "p")) + " " + next);
                        samplers.add(noise);
                    }
                    case "simplex_query" -> {
                        int id = integer(args);
                        double x = number(args), y = number(args), z = number(args);
                        SimplexNoise noise = (SimplexNoise) samplers.get(id);
                        out.println("simplex_query " + id + " " + bits(noise.getValue(x, z))
                                + " " + bits(noise.getValue(x, y, z)));
                    }
                    case "perlin_oct", "perlin_legacy_blended" -> {
                        String stream = args.nextToken();
                        long seed = Long.parseLong(args.nextToken());
                        int[] octaves = integers(args);
                        RandomSource rng = random(stream, seed);
                        try {
                            PerlinNoise noise;
                            String method;
                            if (operation.equals("perlin_oct")) {
                                noise = PerlinNoise.create(rng, octaveList(octaves));
                                method = "modern";
                            } else {
                                noise = PerlinNoise.createLegacyForBlendedNoise(
                                        rng, IntStream.of(octaves));
                                method = "legacy_blended";
                            }
                            long next = rng.nextLong();
                            int id = samplers.size();
                            writePerlin(out, id, method, noise, next);
                            samplers.add(noise);
                        } catch (IllegalArgumentException | IllegalStateException e) {
                            out.println("perlin error " + rng.nextLong());
                        }
                    }
                    case "perlin_amps" -> {
                        String stream = args.nextToken();
                        long seed = Long.parseLong(args.nextToken());
                        int firstOctave = integer(args);
                        double[] amplitudes = numbers(args);
                        RandomSource rng = random(stream, seed);
                        PerlinNoise noise = PerlinNoise.create(
                                rng, firstOctave, doubles(amplitudes));
                        long next = rng.nextLong();
                        int id = samplers.size();
                        writePerlin(out, id, "modern", noise, next);
                        samplers.add(noise);
                    }
                    case "perlin_legacy_nether" -> {
                        String stream = args.nextToken();
                        long seed = Long.parseLong(args.nextToken());
                        int firstOctave = integer(args);
                        double[] amplitudes = numbers(args);
                        RandomSource rng = random(stream, seed);
                        try {
                            PerlinNoise noise = PerlinNoise.createLegacyForLegacyNetherBiome(
                                    rng, firstOctave, doubles(amplitudes));
                            long next = rng.nextLong();
                            int id = samplers.size();
                            writePerlin(out, id, "legacy_nether", noise, next);
                            samplers.add(noise);
                        } catch (IllegalArgumentException | IllegalStateException e) {
                            out.println("perlin error " + rng.nextLong());
                        }
                    }
                    case "perlin_get" -> {
                        int id = integer(args);
                        double x = number(args), y = number(args), z = number(args);
                        PerlinNoise noise = (PerlinNoise) samplers.get(id);
                        out.println("perlin_get " + id + " "
                                + bits(noise.getValue(x, y, z)));
                    }
                    case "perlin_scaled" -> {
                        int id = integer(args);
                        double x = number(args), y = number(args), z = number(args);
                        double yScale = number(args), yFreq = number(args);
                        boolean fixY = integer(args) != 0;
                        PerlinNoise noise = (PerlinNoise) samplers.get(id);
                        out.println("perlin_scaled " + id + " "
                                + bits(noise.getValue(x, y, z, yScale, yFreq, fixY)));
                    }
                    case "perlin_broken" -> {
                        int id = integer(args);
                        double d = number(args);
                        PerlinNoise noise = (PerlinNoise) samplers.get(id);
                        out.println("perlin_broken " + id + " "
                                + bits(noise.maxBrokenValue(d)));
                    }
                    case "perlin_octave" -> {
                        int id = integer(args);
                        int index = integer(args);
                        double x = number(args), y = number(args), z = number(args);
                        double yScale = number(args), yFreq = number(args);
                        PerlinNoise noise = (PerlinNoise) samplers.get(id);
                        ImprovedNoise octave = noise.getOctaveNoise(index);
                        if (octave == null) {
                            out.println("perlin_octave " + id + " null");
                        } else {
                            out.println("perlin_octave " + id + " present "
                                    + bits(octave.xo) + " " + bits(octave.yo) + " "
                                    + bits(octave.zo) + " "
                                    + permHashBytes((byte[]) field(octave, "p")) + " "
                                    + bits(octave.noise(x, y, z)) + " "
                                    + bits(octave.noise(x, y, z, yScale, yFreq)));
                        }
                    }
                    case "normal_create" -> {
                        String stream = args.nextToken();
                        long seed = Long.parseLong(args.nextToken());
                        int legacy = integer(args);
                        int firstOctave = integer(args);
                        double[] amplitudes = numbers(args);
                        RandomSource rng = random(stream, seed);
                        NormalNoise.NoiseParameters parameters = new NormalNoise.NoiseParameters(
                                firstOctave, doubles(amplitudes));
                        try {
                            NormalNoise noise = legacy != 0
                                    ? NormalNoise.createLegacyNetherBiome(rng, parameters)
                                    : NormalNoise.create(rng, parameters);
                            long next = rng.nextLong();
                            int id = samplers.size();
                            PerlinNoise first = (PerlinNoise) field(noise, "first");
                            PerlinNoise second = (PerlinNoise) field(noise, "second");
                            out.println("normal " + id + " "
                                    + bits((double) field(noise, "valueFactor")) + " "
                                    + bits(noise.maxValue()) + " "
                                    + bits((double) field(first, "maxValue")) + " "
                                    + bits((double) field(second, "maxValue")) + " " + next);
                            samplers.add(noise);
                        } catch (IllegalArgumentException | IllegalStateException e) {
                            out.println("normal error " + rng.nextLong());
                        }
                    }
                    case "normal_get" -> {
                        int id = integer(args);
                        double x = number(args), y = number(args), z = number(args);
                        NormalNoise noise = (NormalNoise) samplers.get(id);
                        out.println("normal_get " + id + " " + bits(noise.getValue(x, y, z)));
                    }
                    case "perlinsimplex" -> {
                        String stream = args.nextToken();
                        long seed = Long.parseLong(args.nextToken());
                        int[] octaves = integers(args);
                        RandomSource rng = random(stream, seed);
                        try {
                            PerlinSimplexNoise noise =
                                    new PerlinSimplexNoise(rng, octaveList(octaves));
                            long next = rng.nextLong();
                            int id = samplers.size();
                            out.print("perlinsimplex " + id + " "
                                    + bits((double) field(noise, "highestFreqInputFactor")) + " "
                                    + bits((double) field(noise, "highestFreqValueFactor")) + " "
                                    + next);
                            writeSimplexLevels(
                                    out, (SimplexNoise[]) field(noise, "noiseLevels"));
                            out.println();
                            samplers.add(noise);
                        } catch (IllegalArgumentException e) {
                            out.println("perlinsimplex error " + rng.nextLong());
                        }
                    }
                    case "perlinsimplex_get" -> {
                        int id = integer(args);
                        double x = number(args), z = number(args);
                        boolean useOffset = integer(args) != 0;
                        PerlinSimplexNoise noise = (PerlinSimplexNoise) samplers.get(id);
                        out.println("perlinsimplex_get " + id + " "
                                + bits(noise.getValue(x, z, useOffset)));
                    }
                    case "blended_unseeded" -> {
                        double xzScale = number(args), yScale = number(args);
                        double xzFactor = number(args), yFactor = number(args);
                        double smear = number(args);
                        BlendedNoise noise =
                                BlendedNoise.createUnseeded(xzScale, yScale, xzFactor, yFactor, smear);
                        int id = samplers.size();
                        writeBlended(out, id, "unseeded", noise, null);
                        samplers.add(noise);
                    }
                    case "blended_seeded" -> {
                        String stream = args.nextToken();
                        long seed = Long.parseLong(args.nextToken());
                        double xzScale = number(args), yScale = number(args);
                        double xzFactor = number(args), yFactor = number(args);
                        double smear = number(args);
                        RandomSource rng = random(stream, seed);
                        BlendedNoise noise =
                                new BlendedNoise(rng, xzScale, yScale, xzFactor, yFactor, smear);
                        long next = rng.nextLong();
                        int id = samplers.size();
                        writeBlended(out, id, "seeded", noise, next);
                        samplers.add(noise);
                    }
                    case "blended_clone" -> {
                        int source = integer(args);
                        String stream = args.nextToken();
                        long seed = Long.parseLong(args.nextToken());
                        BlendedNoise original = (BlendedNoise) samplers.get(source);
                        RandomSource rng = random(stream, seed);
                        BlendedNoise noise = original.withNewRandom(rng);
                        long next = rng.nextLong();
                        int id = samplers.size();
                        writeBlended(out, id, "clone", noise, next);
                        samplers.add(noise);
                    }
                    case "blended_compute" -> {
                        int id = integer(args);
                        int count = integer(args);
                        BlendedNoise noise = (BlendedNoise) samplers.get(id);
                        out.print("blended_compute " + id);
                        for (int i = 0; i < count; i++) {
                            int x = integer(args), y = integer(args), z = integer(args);
                            out.print(" " + bits(noise.compute(new BlockContext(x, y, z))));
                        }
                        out.println();
                    }
                    default -> throw new AssertionError("unknown operation");
                }
                if (args.hasMoreTokens()) throw new AssertionError("extra argument");
            }
            if (out.checkError()) throw new IOException("reference output failed");
        }
    }
}
