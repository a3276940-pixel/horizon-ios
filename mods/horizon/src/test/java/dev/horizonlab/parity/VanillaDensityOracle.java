package dev.horizonlab.parity;

import com.mojang.serialization.Lifecycle;
import it.unimi.dsi.fastutil.objects.ObjectArrayList;
import java.io.PrintWriter;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.StringTokenizer;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderGetter;
import net.minecraft.core.MappedRegistry;
import net.minecraft.core.RegistrationInfo;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.CubicSpline;
import net.minecraft.util.RandomSource;
import net.minecraft.util.ToFloatFunction;
import net.minecraft.world.level.levelgen.Beardifier;
import net.minecraft.world.level.levelgen.DensityFunction;
import net.minecraft.world.level.levelgen.DensityFunctions;
import net.minecraft.world.level.levelgen.LegacyRandomSource;
import net.minecraft.world.level.levelgen.NoiseChunk;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.NoiseRouter;
import net.minecraft.world.level.levelgen.NoiseSettings;
import net.minecraft.world.level.levelgen.Noises;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.XoroshiroRandomSource;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.structure.BoundingBox;
import net.minecraft.world.level.levelgen.structure.TerrainAdjustment;
import net.minecraft.world.level.levelgen.structure.pools.JigsawJunction;
import net.minecraft.world.level.levelgen.structure.pools.StructureTemplatePool;
import net.minecraft.world.level.levelgen.synth.BlendedNoise;
import net.minecraft.world.level.levelgen.synth.NormalNoise;

/** 1.21.5 density transport: all density evaluation is performed by vanilla classes. */
public final class VanillaDensityOracle {
    private static final String[] SURFACE_NOISE_NAMES = {
        "clay_bands_offset", "surface", "surface_secondary", "badlands_pillar",
        "badlands_pillar_roof", "badlands_surface", "iceberg_pillar",
        "iceberg_pillar_roof", "iceberg_surface"
    };

    private static int integer(StringTokenizer args) {
        return Integer.parseInt(args.nextToken());
    }

    private static double number(StringTokenizer args) {
        return Double.longBitsToDouble(Long.parseUnsignedLong(args.nextToken(), 16));
    }

    private static float small(StringTokenizer args) {
        return Float.intBitsToFloat(Integer.parseUnsignedInt(args.nextToken(), 16));
    }

    private static String bits(double value) {
        return Long.toUnsignedString(Double.doubleToLongBits(value));
    }

    private static ResourceKey<NormalNoise.NoiseParameters> noiseKey(String name) {
        return ResourceKey.create(Registries.NOISE, ResourceLocation.parse(name));
    }

    private static NoiseRouter routerWithFinal(DensityFunction finalDensity) {
        DensityFunction z = DensityFunctions.zero();
        return new NoiseRouter(z, z, z, z, z, z, z, z, z, z, z, finalDensity, z, z, z);
    }

    private static NoiseGeneratorSettings settingsFor(NoiseSettings noiseSettings, NoiseRouter router, boolean legacy) {
        return new NoiseGeneratorSettings(
            noiseSettings, null, null, router, null, List.of(), 0, true, false, false, legacy);
    }

    private static Beardifier emptyBeardifier() {
        ObjectArrayList<Beardifier.Rigid> pieces = new ObjectArrayList<>();
        ObjectArrayList<JigsawJunction> junctions = new ObjectArrayList<>();
        return new Beardifier(pieces.iterator(), junctions.iterator());
    }

    private static DensityFunction beardifierMarker() {
        try {
            Class<?> type = Class.forName("net.minecraft.world.level.levelgen.DensityFunctions$BeardifierMarker");
            Field field = type.getDeclaredField("INSTANCE");
            field.setAccessible(true);
            return (DensityFunction) field.get(null);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    private static DensityFunction weirdScaledSampler(
        DensityFunction input, Holder<NormalNoise.NoiseParameters> holder, String mapperName) {
        try {
            Class<?> mapperType = Class.forName(
                "net.minecraft.world.level.levelgen.DensityFunctions$WeirdScaledSampler$RarityValueMapper");
            Object mapper = mapperType.getField(
                mapperName.equals("type_1") ? "TYPE1" : "TYPE2").get(null);
            Method factory = DensityFunctions.class.getMethod(
                "weirdScaledSampler", DensityFunction.class, Holder.class, mapperType);
            factory.setAccessible(true);
            return (DensityFunction) factory.invoke(null, input, holder, mapper);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    private static DensityFunction shiftedNoise(
        DensityFunction shiftX, DensityFunction shiftY, DensityFunction shiftZ,
        double xzScale, double yScale, Holder<NormalNoise.NoiseParameters> holder) {
        try {
            Class<?> holderType = Class.forName(
                "net.minecraft.world.level.levelgen.DensityFunction$NoiseHolder");
            Constructor<?> holderCtor = holderType.getDeclaredConstructor(Holder.class);
            holderCtor.setAccessible(true);
            Object noiseHolder = holderCtor.newInstance(holder);
            Class<?> type = Class.forName(
                "net.minecraft.world.level.levelgen.DensityFunctions$ShiftedNoise");
            Constructor<?> ctor = type.getDeclaredConstructor(
                DensityFunction.class, DensityFunction.class, DensityFunction.class,
                double.class, double.class, holderType);
            ctor.setAccessible(true);
            return (DensityFunction) ctor.newInstance(
                shiftX, shiftY, shiftZ, xzScale, yScale, noiseHolder);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    @SuppressWarnings("unchecked")
    private static CubicSpline<DensityFunctions.Spline.Point, DensityFunctions.Spline.Coordinate> createMultipoint(
        DensityFunctions.Spline.Coordinate coordinate, float[] locations,
        List<CubicSpline<DensityFunctions.Spline.Point, DensityFunctions.Spline.Coordinate>> values,
        float[] derivatives) {
        try {
            Class<?> type = Class.forName("net.minecraft.util.CubicSpline$Multipoint");
            Method create = type.getDeclaredMethod(
                "create", ToFloatFunction.class, float[].class, List.class, float[].class);
            create.setAccessible(true);
            return (CubicSpline<DensityFunctions.Spline.Point, DensityFunctions.Spline.Coordinate>)
                create.invoke(null, coordinate, locations, values, derivatives);
        } catch (ReflectiveOperationException error) {
            throw new IllegalArgumentException("multipoint create failed", error);
        }
    }

    private static final class VolumeProvider implements DensityFunction.ContextProvider {
        private final int[] sizes;
        private final int[] minimum;
        private final int[] steps;

        VolumeProvider(int[] sizes, int[] minimum, int[] steps) {
            this.sizes = sizes;
            this.minimum = minimum;
            this.steps = steps;
        }

        @Override
        public DensityFunction.FunctionContext forIndex(int index) {
            int sy = sizes[1];
            int y = index % sy;
            int rest = index / sy;
            int x = rest % sizes[0];
            int z = rest / sizes[0];
            int bx = minimum[0] + x * steps[0];
            int by = minimum[1] + y * steps[1];
            int bz = minimum[2] + z * steps[2];
            return new DensityFunction.SinglePointContext(bx, by, bz);
        }

        @Override
        public void fillAllDirectly(double[] values, DensityFunction function) {
            for (int i = 0; i < values.length; i++) {
                values[i] = function.compute(forIndex(i));
            }
        }
    }

    private static final class InterpHandle {
        final NoiseChunk chunk;
        final DensityFunction interpolator;
        final int startX;
        final int startY;
        final int startZ;
        final int cellWidth;
        final int cellHeight;
        final Field fillingField;

        InterpHandle(NoiseChunk chunk, DensityFunction interpolator, int startX, int startY, int startZ,
                     int cellWidth, int cellHeight, Field fillingField) {
            this.chunk = chunk;
            this.interpolator = interpolator;
            this.startX = startX;
            this.startY = startY;
            this.startZ = startZ;
            this.cellWidth = cellWidth;
            this.cellHeight = cellHeight;
            this.fillingField = fillingField;
        }

        double evaluate(int x, int y, int z) {
            chunk.selectCellYZ(0, 0);
            double alphaY = (double) (y - startY) / cellHeight;
            double alphaX = (double) (x - startX) / cellWidth;
            double alphaZ = (double) (z - startZ) / cellWidth;
            chunk.updateForY(y, alphaY);
            chunk.updateForX(x, alphaX);
            chunk.updateForZ(z, alphaZ);
            try {
                // Use NoiseInterpolator's Mth.lerp3 cell-filling path, as real chunk
                // generation does through CacheAllInCell.fillArray.
                fillingField.setBoolean(chunk, true);
            } catch (IllegalAccessException error) {
                throw new IllegalStateException(error);
            }
            return interpolator.compute(chunk);
        }
    }

    private static final class InterpSpec {
        final int nodeId;
        final DensityFunction raw;
        final int xz;
        final int y;
        RandomState state;
        final Map<List<Integer>, InterpHandle> handles = new HashMap<>();

        InterpSpec(int nodeId, DensityFunction raw, int xz, int y) {
            this.nodeId = nodeId;
            this.raw = raw;
            this.xz = xz;
            this.y = y;
        }
    }

    private final List<DensityFunction> nodes = new ArrayList<>();
    private final List<Boolean> needsWiring = new ArrayList<>();
    private final Map<Integer, DensityFunction> wiredCache = new HashMap<>();
    private final List<CubicSpline<DensityFunctions.Spline.Point, DensityFunctions.Spline.Coordinate>> splines =
        new ArrayList<>();
    private final List<Float> splineConstValues = new ArrayList<>();
    private final List<Boolean> splineNeedsWiring = new ArrayList<>();
    private final List<Holder.Reference<NormalNoise.NoiseParameters>> noiseHolders = new ArrayList<>();
    private final Map<Integer, InterpSpec> interpSpecs = new HashMap<>();

    private MappedRegistry<NormalNoise.NoiseParameters> noiseRegistry;
    private HolderGetter<NormalNoise.NoiseParameters> noiseLookup;
    private boolean noiseFrozen;
    private long seed;
    private boolean legacy;

    private VanillaDensityOracle() {
        reset(0, false);
    }

    private void reset(long seed, boolean legacy) {
        nodes.clear();
        needsWiring.clear();
        wiredCache.clear();
        splines.clear();
        splineConstValues.clear();
        splineNeedsWiring.clear();
        noiseHolders.clear();
        interpSpecs.clear();
        noiseRegistry = new MappedRegistry<>(Registries.NOISE, Lifecycle.stable());
        noiseLookup = null;
        noiseFrozen = false;
        this.seed = seed;
        this.legacy = legacy;
    }

    private void ensureNoiseFrozen() {
        if (noiseFrozen) {
            return;
        }
        for (int i = 0; i < SURFACE_NOISE_NAMES.length; i++) {
            ResourceKey<NormalNoise.NoiseParameters> key = noiseKey("minecraft:" + SURFACE_NOISE_NAMES[i]);
            if (noiseRegistry.get(key).isEmpty()) {
                noiseRegistry.register(key, new NormalNoise.NoiseParameters(-1 - i, List.of(0.0)),
                    RegistrationInfo.BUILT_IN);
            }
        }
        noiseLookup = noiseRegistry.freeze();
        noiseFrozen = true;
    }

    private int addNode(DensityFunction node, boolean wiring) {
        ensureNoiseFrozen();
        nodes.add(node);
        needsWiring.add(wiring);
        return nodes.size() - 1;
    }

    private DensityFunction node(int id) {
        return nodes.get(id);
    }

    private boolean nodeNeedsWiring(int id) {
        return needsWiring.get(id);
    }

    private RandomState randomStateFor(DensityFunction finalDensity) {
        ensureNoiseFrozen();
        NoiseGeneratorSettings settings = settingsFor(
            new NoiseSettings(-64, 384, 1, 2), routerWithFinal(finalDensity), legacy);
        return RandomState.create(settings, noiseLookup, seed);
    }

    private DensityFunction wired(int id) {
        DensityFunction raw = nodes.get(id);
        if (!needsWiring.get(id)) {
            return raw;
        }
        return wiredCache.computeIfAbsent(id, key -> randomStateFor(nodes.get(key)).router().finalDensity());
    }

    private InterpHandle interpHandle(InterpSpec spec, int x, int y, int z) {
        int cw = spec.xz;
        int ch = spec.y;
        int startX = Math.floorDiv(x, cw) * cw;
        int startZ = Math.floorDiv(z, cw) * cw;
        int startY = Math.floorDiv(y, ch) * ch;
        List<Integer> key = List.of(startX, startY, startZ);
        InterpHandle handle = spec.handles.get(key);
        if (handle != null) {
            return handle;
        }
        if (spec.state == null) {
            spec.state = randomStateFor(spec.raw);
        }
        NoiseSettings noiseSettings = new NoiseSettings(startY, 2 * ch, cw / 4, ch / 4);
        NoiseGeneratorSettings chunkSettings = settingsFor(
            noiseSettings,
            routerWithFinal(DensityFunctions.zero()),
            legacy);
        NoiseChunk chunk = new NoiseChunk(
            1, spec.state, startX, startZ, noiseSettings, emptyBeardifier(), chunkSettings,
            (bx, by, bz) -> null, Blender.empty());
        DensityFunction interpolator;
        Field fillingField;
        try {
            Field field = NoiseChunk.class.getDeclaredField("interpolators");
            field.setAccessible(true);
            List<?> list = (List<?>) field.get(chunk);
            if (list.size() != 1) {
                throw new IllegalStateException("expected one noise interpolator");
            }
            interpolator = (DensityFunction) list.get(0);
            fillingField = NoiseChunk.class.getDeclaredField("fillingCell");
            fillingField.setAccessible(true);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
        chunk.initializeForFirstCellX();
        chunk.advanceCellX(0);
        handle = new InterpHandle(chunk, interpolator, startX, startY, startZ, cw, ch, fillingField);
        spec.handles.put(key, handle);
        return handle;
    }

    private double interpValue(int nodeId, int x, int y, int z) {
        InterpSpec spec = interpSpecs.get(nodeId);
        if (spec == null) {
            throw new IllegalStateException("not an interpolated node");
        }
        return interpHandle(spec, x, y, z).evaluate(x, y, z);
    }

    private static DensityFunction directNoiseNode(Holder<NormalNoise.NoiseParameters> holder,
                                                    NormalNoise noise, double xzScale, double yScale) {
        DensityFunction raw = DensityFunctions.noise(holder, xzScale, yScale);
        return raw.mapAll(new DensityFunction.Visitor() {
            @Override
            public DensityFunction apply(DensityFunction function) {
                return function;
            }

            @Override
            public DensityFunction.NoiseHolder visitNoise(DensityFunction.NoiseHolder noiseHolder) {
                return new DensityFunction.NoiseHolder(holder, noise);
            }
        });
    }

    public static void main(String[] paths) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        VanillaDensityOracle oracle = new VanillaDensityOracle();
        try (var reader = Files.newBufferedReader(Path.of(paths[0]), StandardCharsets.UTF_8);
             var out = new PrintWriter(Files.newBufferedWriter(Path.of(paths[1]), StandardCharsets.UTF_8))) {
            String line;
            while ((line = reader.readLine()) != null) {
                var args = new StringTokenizer(line);
                String command = args.nextToken();
                switch (command) {
                    case "reset" -> {
                        long seed = Long.parseLong(args.nextToken());
                        boolean legacy = integer(args) != 0;
                        oracle.reset(seed, legacy);
                        out.println("reset");
                    }
                    case "noise_reg" -> {
                        String name = args.nextToken();
                        int first = integer(args);
                        int count = integer(args);
                        List<Double> amplitudes = new ArrayList<>(count);
                        for (int i = 0; i < count; i++) {
                            amplitudes.add(number(args));
                        }
                        if (oracle.noiseFrozen) {
                            throw new IllegalStateException("noise registration after freeze");
                        }
                        NormalNoise.NoiseParameters parameters =
                            new NormalNoise.NoiseParameters(first, amplitudes);
                        ResourceKey<NormalNoise.NoiseParameters> key = noiseKey(name);
                        Holder.Reference<NormalNoise.NoiseParameters> holder = oracle.noiseRegistry.register(
                            key, parameters, RegistrationInfo.BUILT_IN);
                        oracle.noiseHolders.add(holder);
                        out.println("noise-reg " + (oracle.noiseHolders.size() - 1));
                    }
                    case "const" -> {
                        double value = number(args);
                        oracle.addNode(DensityFunctions.constant(value), false);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "ygrad" -> {
                        int from = integer(args);
                        int to = integer(args);
                        double low = number(args);
                        double high = number(args);
                        oracle.addNode(DensityFunctions.yClampedGradient(from, to, low, high), false);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "mapped" -> {
                        String kind = args.nextToken();
                        int inputId = integer(args);
                        DensityFunction input = oracle.node(inputId);
                        DensityFunction result = switch (kind) {
                            case "abs" -> input.abs();
                            case "square" -> input.square();
                            case "cube" -> input.cube();
                            case "half_negative" -> input.halfNegative();
                            case "quarter_negative" -> input.quarterNegative();
                            case "squeeze" -> input.squeeze();
                            default -> throw new AssertionError(kind);
                        };
                        oracle.addNode(result, oracle.nodeNeedsWiring(inputId));
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "clamp" -> {
                        int inputId = integer(args);
                        double min = number(args);
                        double max = number(args);
                        oracle.addNode(oracle.node(inputId).clamp(min, max), oracle.nodeNeedsWiring(inputId));
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "binary" -> {
                        String kind = args.nextToken();
                        int leftId = integer(args);
                        int rightId = integer(args);
                        DensityFunction left = oracle.node(leftId);
                        DensityFunction right = oracle.node(rightId);
                        DensityFunction result = switch (kind) {
                            case "add" -> DensityFunctions.add(left, right);
                            case "mul" -> DensityFunctions.mul(left, right);
                            case "min" -> DensityFunctions.min(left, right);
                            case "max" -> DensityFunctions.max(left, right);
                            default -> throw new AssertionError(kind);
                        };
                        oracle.addNode(result, oracle.nodeNeedsWiring(leftId) || oracle.nodeNeedsWiring(rightId));
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "choice" -> {
                        int inputId = integer(args);
                        double min = number(args);
                        double max = number(args);
                        int insideId = integer(args);
                        int outsideId = integer(args);
                        DensityFunction result = DensityFunctions.rangeChoice(
                            oracle.node(inputId), min, max, oracle.node(insideId), oracle.node(outsideId));
                        oracle.addNode(result, oracle.nodeNeedsWiring(inputId) || oracle.nodeNeedsWiring(insideId)
                            || oracle.nodeNeedsWiring(outsideId));
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "spline_const" -> {
                        float value = small(args);
                        oracle.splines.add(CubicSpline
                            .<DensityFunctions.Spline.Point, DensityFunctions.Spline.Coordinate>constant(value));
                        oracle.splineConstValues.add(value);
                        oracle.splineNeedsWiring.add(false);
                        out.println("spline " + (oracle.splines.size() - 1));
                    }
                    case "spline_multi" -> {
                        int coordId = integer(args);
                        int count = integer(args);
                        float[] locations = new float[count];
                        float[] derivatives = new float[count];
                        int[] valueIds = new int[count];
                        for (int i = 0; i < count; i++) {
                            locations[i] = small(args);
                            derivatives[i] = small(args);
                            valueIds[i] = integer(args);
                        }
                        boolean wiring = oracle.nodeNeedsWiring(coordId);
                        boolean allZeroDerivatives = true;
                        boolean allConstantValues = true;
                        for (int i = 0; i < count; i++) {
                            wiring |= oracle.splineNeedsWiring.get(valueIds[i]);
                            if (derivatives[i] != 0.0f) {
                                allZeroDerivatives = false;
                            }
                            if (oracle.splineConstValues.get(valueIds[i]) == null) {
                                allConstantValues = false;
                            }
                        }
                        DensityFunction coordNode = oracle.node(coordId);
                        DensityFunctions.Spline.Coordinate coordinate =
                            new DensityFunctions.Spline.Coordinate(Holder.<DensityFunction>direct(coordNode));
                        CubicSpline<DensityFunctions.Spline.Point, DensityFunctions.Spline.Coordinate> spline = null;
                        try {
                            CubicSpline.Builder<DensityFunctions.Spline.Point, DensityFunctions.Spline.Coordinate> b =
                                CubicSpline.builder(coordinate);
                            if (allZeroDerivatives) {
                                for (int i = 0; i < count; i++) {
                                    b.addPoint(locations[i], oracle.splines.get(valueIds[i]));
                                }
                            } else if (allConstantValues) {
                                for (int i = 0; i < count; i++) {
                                    b.addPoint(locations[i], oracle.splineConstValues.get(valueIds[i]),
                                        derivatives[i]);
                                }
                            } else {
                                throw new IllegalArgumentException("nested values with derivatives");
                            }
                            spline = b.build();
                        } catch (IllegalArgumentException | IllegalStateException builderError) {
                            if (count == 0) {
                                out.println("spline error");
                                break;
                            }
                            // Vanilla's package-private factory permits non-ascending/NaN
                            // test points and computes the declared bounds like the codec.
                            List<CubicSpline<DensityFunctions.Spline.Point, DensityFunctions.Spline.Coordinate>> values =
                                new ArrayList<>(count);
                            for (int i = 0; i < count; i++) {
                                values.add(oracle.splines.get(valueIds[i]));
                            }
                            try {
                                spline = createMultipoint(coordinate, locations, values, derivatives);
                            } catch (IllegalArgumentException constructorError) {
                                out.println("spline error");
                                break;
                            }
                        }
                        oracle.splines.add(spline);
                        oracle.splineConstValues.add(null);
                        oracle.splineNeedsWiring.add(wiring);
                        out.println("spline " + (oracle.splines.size() - 1));
                    }
                    case "spline_node" -> {
                        int splineId = integer(args);
                        DensityFunction result = DensityFunctions.spline(oracle.splines.get(splineId));
                        oracle.addNode(result, oracle.splineNeedsWiring.get(splineId));
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "noise" -> {
                        int noiseId = integer(args);
                        double xz = number(args);
                        double y = number(args);
                        oracle.addNode(DensityFunctions.noise(oracle.noiseHolders.get(noiseId), xz, y), true);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "noise_direct" -> {
                        String stream = args.nextToken();
                        long noiseSeed = Long.parseLong(args.nextToken());
                        int first = integer(args);
                        int count = integer(args);
                        List<Double> amplitudes = new ArrayList<>(count);
                        for (int i = 0; i < count; i++) {
                            amplitudes.add(number(args));
                        }
                        double xz = number(args);
                        double y = number(args);
                        NormalNoise.NoiseParameters parameters =
                            new NormalNoise.NoiseParameters(first, amplitudes);
                        RandomSource noiseRandom = "legacy".equals(stream)
                            ? new LegacyRandomSource(noiseSeed)
                            : new XoroshiroRandomSource(noiseSeed);
                        NormalNoise noise = NormalNoise.create(noiseRandom, parameters);
                        Holder<NormalNoise.NoiseParameters> holder = Holder.direct(parameters);
                        oracle.addNode(directNoiseNode(holder, noise, xz, y), false);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "shift", "shifta", "shiftb" -> {
                        int noiseId = integer(args);
                        Holder<NormalNoise.NoiseParameters> holder = oracle.noiseHolders.get(noiseId);
                        DensityFunction result = switch (command) {
                            case "shift" -> DensityFunctions.shift(holder);
                            case "shifta" -> DensityFunctions.shiftA(holder);
                            default -> DensityFunctions.shiftB(holder);
                        };
                        oracle.addNode(result, true);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "shifted" -> {
                        int shiftXId = integer(args);
                        int shiftZId = integer(args);
                        double xz = number(args);
                        int noiseId = integer(args);
                        DensityFunction result = DensityFunctions.shiftedNoise2d(
                            oracle.node(shiftXId), oracle.node(shiftZId), xz, oracle.noiseHolders.get(noiseId));
                        oracle.addNode(result, true);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "shifted3" -> {
                        int shiftXId = integer(args);
                        int shiftYId = integer(args);
                        int shiftZId = integer(args);
                        double xz = number(args);
                        double y = number(args);
                        int noiseId = integer(args);
                        DensityFunction result = shiftedNoise(
                            oracle.node(shiftXId), oracle.node(shiftYId), oracle.node(shiftZId),
                            xz, y, oracle.noiseHolders.get(noiseId));
                        oracle.addNode(result, true);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "weird_scaled_sampler" -> {
                        int inputId = integer(args);
                        int noiseId = integer(args);
                        String mapperName = args.nextToken();
                        DensityFunction result = weirdScaledSampler(
                            oracle.node(inputId), oracle.noiseHolders.get(noiseId), mapperName);
                        oracle.addNode(result, true);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "end_islands" -> {
                        oracle.addNode(DensityFunctions.endIslands(0L), true);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "blended", "blended_unseeded" -> {
                        double xzScale = number(args);
                        double yScale = number(args);
                        double xzFactor = number(args);
                        double yFactor = number(args);
                        double smear = number(args);
                        DensityFunction result = BlendedNoise.createUnseeded(
                            xzScale, yScale, xzFactor, yFactor, smear);
                        boolean wiring = command.equals("blended");
                        oracle.addNode(result, wiring);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "blend_alpha" -> {
                        oracle.addNode(DensityFunctions.blendAlpha(), false);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "blend_offset" -> {
                        oracle.addNode(DensityFunctions.blendOffset(), false);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "beard_marker" -> {
                        oracle.addNode(beardifierMarker(), false);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "blend_density" -> {
                        int inputId = integer(args);
                        oracle.addNode(DensityFunctions.blendDensity(oracle.node(inputId)),
                            oracle.nodeNeedsWiring(inputId));
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "beardifier" -> {
                        int pieceCount = integer(args);
                        ObjectArrayList<Beardifier.Rigid> pieces = new ObjectArrayList<>();
                        for (int i = 0; i < pieceCount; i++) {
                            int minX = integer(args);
                            int minY = integer(args);
                            int minZ = integer(args);
                            int maxX = integer(args);
                            int maxY = integer(args);
                            int maxZ = integer(args);
                            int adjustment = integer(args);
                            int groundDelta = integer(args);
                            pieces.add(new Beardifier.Rigid(
                                new BoundingBox(minX, minY, minZ, maxX, maxY, maxZ),
                                TerrainAdjustment.values()[adjustment], groundDelta));
                        }
                        int junctionCount = integer(args);
                        ObjectArrayList<JigsawJunction> junctions = new ObjectArrayList<>();
                        for (int i = 0; i < junctionCount; i++) {
                            int sourceX = integer(args);
                            int sourceY = integer(args);
                            int sourceZ = integer(args);
                            junctions.add(new JigsawJunction(
                                sourceX, sourceY, sourceZ, 0, StructureTemplatePool.Projection.RIGID));
                        }
                        oracle.addNode(new Beardifier(pieces.iterator(), junctions.iterator()), false);
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "cache_once", "cache_2d", "flat_cache", "cache_all_in_cell" -> {
                        int inputId = integer(args);
                        DensityFunction input = oracle.node(inputId);
                        DensityFunction result = switch (command) {
                            case "cache_once" -> DensityFunctions.cacheOnce(input);
                            case "cache_2d" -> DensityFunctions.cache2d(input);
                            case "flat_cache" -> DensityFunctions.flatCache(input);
                            default -> DensityFunctions.cacheAllInCell(input);
                        };
                        oracle.addNode(result, oracle.nodeNeedsWiring(inputId));
                        out.println("create " + (oracle.nodes.size() - 1));
                    }
                    case "interpolated" -> {
                        int inputId = integer(args);
                        int xz = integer(args);
                        int y = integer(args);
                        DensityFunction result = DensityFunctions.interpolated(oracle.node(inputId));
                        int id = oracle.addNode(result, oracle.nodeNeedsWiring(inputId));
                        oracle.interpSpecs.put(id, new InterpSpec(id, result, xz, y));
                        out.println("create " + id);
                    }
                    case "blender_empty" -> {
                        integer(args);
                        out.println("blender");
                    }
                    case "query" -> {
                        int id = integer(args);
                        int x = integer(args);
                        int y = integer(args);
                        int z = integer(args);
                        try {
                            double value;
                            if (oracle.interpSpecs.containsKey(id)) {
                                value = oracle.interpValue(id, x, y, z);
                            } else {
                                value = oracle.wired(id).compute(new DensityFunction.SinglePointContext(x, y, z));
                            }
                            out.println("query " + bits(value));
                        } catch (RuntimeException error) {
                            out.println("query error");
                        }
                    }
                    case "info" -> {
                        int id = integer(args);
                        try {
                            DensityFunction function = oracle.wired(id);
                            out.println("info " + bits(function.minValue()) + " " + bits(function.maxValue()));
                        } catch (RuntimeException error) {
                            out.println("info error");
                        }
                    }
                    case "volume" -> {
                        int id = integer(args);
                        int[] sizes = {integer(args), integer(args), integer(args)};
                        int[] minimum = {integer(args), integer(args), integer(args)};
                        int[] steps = {integer(args), integer(args), integer(args)};
                        long randomSeed = Long.parseLong(args.nextToken());
                        int count = Math.multiplyExact(Math.multiplyExact(sizes[0], sizes[1]), sizes[2]);
                        double[] values = new double[count];
                        LegacyRandomSource random = new LegacyRandomSource(randomSeed);
                        for (int i = 0; i < count; i++) {
                            values[i] = Float.intBitsToFloat(random.nextInt());
                        }
                        boolean ok = true;
                        try {
                            if (oracle.interpSpecs.containsKey(id)) {
                                int sy = sizes[1];
                                int sx = sizes[0];
                                for (int i = 0; i < count; i++) {
                                    int y = i % sy;
                                    int rest = i / sy;
                                    int x = rest % sx;
                                    int z = rest / sx;
                                    int bx = minimum[0] + x * steps[0];
                                    int by = minimum[1] + y * steps[1];
                                    int bz = minimum[2] + z * steps[2];
                                    values[i] = oracle.interpValue(id, bx, by, bz);
                                }
                            } else {
                                oracle.wired(id).fillArray(values, new VolumeProvider(sizes, minimum, steps));
                            }
                        } catch (RuntimeException error) {
                            ok = false;
                        }
                        out.println("volume " + (ok ? "ok" : "error"));
                        for (int i = 0; i < count; i++) {
                            out.println("cell " + i + " " + bits(values[i]));
                        }
                    }
                    default -> throw new AssertionError(command);
                }
                if (args.hasMoreTokens()) {
                    throw new AssertionError("extra argument in " + command);
                }
            }
            if (out.checkError()) {
                throw new java.io.IOException("reference output failed");
            }
        }
    }
}
