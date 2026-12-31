package dev.horizon.facade;

import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.lang.reflect.ParameterizedType;
import java.lang.reflect.Type;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.core.Direction;
import net.minecraft.core.FrontAndTop;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.AttachFace;
import net.minecraft.world.level.block.state.properties.BambooLeaves;
import net.minecraft.world.level.block.state.properties.BedPart;
import net.minecraft.world.level.block.state.properties.BellAttachType;
import net.minecraft.world.level.block.state.properties.BooleanProperty;
import net.minecraft.world.level.block.state.properties.ChestType;
import net.minecraft.world.level.block.state.properties.ComparatorMode;
import net.minecraft.world.level.block.state.properties.DoorHingeSide;
import net.minecraft.world.level.block.state.properties.DoubleBlockHalf;
import net.minecraft.world.level.block.state.properties.EnumProperty;
import net.minecraft.world.level.block.state.properties.Half;
import net.minecraft.world.level.block.state.properties.IntegerProperty;
import net.minecraft.world.level.block.state.properties.PistonType;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.level.block.state.properties.RailShape;
import net.minecraft.world.level.block.state.properties.SlabType;
import net.minecraft.world.level.block.state.properties.StairsShape;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.FlowingFluid;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.material.Fluids;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

/**
 * FACADE block/fluid registry: one {@link Block} per registry id, one canonical {@link BlockState} per
 * (block id + property map), and the fluid states, shared by the world snapshot palette and the
 * {@code Blocks.*}/{@code BuiltInRegistries} lookups mods make. Built from Horizon's snapshot; methods
 * are synchronized because snapshot parsing and hook-thread lookups may see concurrent first uses.
 */
public final class HorizonBlocks {
    public static final int F_AIR = 1;
    public static final int F_SOLID_RENDER = 2;
    public static final int F_CAN_OCCLUDE = 4;
    public static final int F_FULL_COLLISION = 8;
    public static final int F_SKYLIGHT_DOWN = 16;
    public static final int F_LEGACY_SOLID = 32;
    public static final int F_BLOCK_ENTITY = 64;
    public static final int F_SHAPE_OCCLUSION = 128;

    private static final Map<String, Block> BLOCKS = new ConcurrentHashMap<>();
    private static final Map<String, BlockState> STATES = new ConcurrentHashMap<>();
    private static final Map<String, BlockState> DEFAULTS = new ConcurrentHashMap<>();
    private static final Map<String, FluidState> FLUIDS = new ConcurrentHashMap<>();
    private static final Map<String, Property<?>> PROPERTIES = new ConcurrentHashMap<>();
    private static final Map<String, FlowingFluid> CUSTOM_FLUIDS = new ConcurrentHashMap<>();
    private static FlowingFluid emptyFluid;
    private static FlowingFluid flowingWater;
    private static FlowingFluid water;
    private static FlowingFluid flowingLava;
    private static FlowingFluid lava;
    private static final Map<String, String> FIELD_NAMES = loadFieldNames();
    private static volatile boolean initialized;

    private HorizonBlocks() {}

    private static Map<String, String> loadFieldNames() {
        Map<String, String> names = new HashMap<>();
        try (var in = HorizonBlocks.class.getResourceAsStream("/dev/horizon/facade/field-names.tsv")) {
            if (in == null) return names;
            String text = new String(in.readAllBytes(), java.nio.charset.StandardCharsets.UTF_8);
            for (String line : text.split("\n")) {
                int tab = line.indexOf('\t');
                if (tab > 0) names.put(line.substring(0, tab), line.substring(tab + 1).trim());
            }
        } catch (Throwable t) {
            System.out.println("[horizon-java-host] could not read field names: " + t);
        }
        return names;
    }

    /** A facade field's runtime (intermediary) name translated back to its Mojang name. */
    public static String namedField(String runtimeName) {
        return FIELD_NAMES.getOrDefault(runtimeName, runtimeName);
    }

    private static void setConstant(Class<?> constants, String namedField, Object value) {
        try {
            for (Field f : constants.getDeclaredFields()) {
                if (!Modifier.isStatic(f.getModifiers())) continue;
                if (!namedField(f.getName()).equals(namedField)) continue;
                f.setAccessible(true);
                if (f.get(null) == null) f.set(null, value);
                return;
            }
        } catch (Throwable ignored) {}
    }

    /** Fills the facade's fluid/block registries and constants before mod initializers run. */
    public static synchronized void init() {
        if (initialized) return;
        initFluids();
        initBlocks();
        initBlockStateProperties();
        initialized = true;
    }

    private static void initFluids() {
        emptyFluid = makeFluid("minecraft:empty", "empty", true, Fluids.class, "EMPTY", 0, false, false);
        water = makeFluid("minecraft:water", "water", false, Fluids.class, "WATER", 8, true, false);
        flowingWater = makeFluid("minecraft:flowing_water", "water", false, Fluids.class, "FLOWING_WATER", 1, false, false);
        lava = makeFluid("minecraft:lava", "lava", false, Fluids.class, "LAVA", 8, true, false);
        flowingLava = makeFluid("minecraft:flowing_lava", "lava", false, Fluids.class, "FLOWING_LAVA", 1, false, false);
        // Fluids.EMPTY must be assigned before FluidState.HORIZON_EMPTY.getType() is used.
        FluidState.HORIZON_EMPTY.getType();
    }

    private static FlowingFluid makeFluid(String id, String family, boolean empty, Class<?> constants,
                                          String fieldName, int amount, boolean source, boolean falling) {
        FlowingFluid fluid = new FlowingFluid();
        fluid.horizon$init(id, family, empty);
        FluidState state = empty ? FluidState.HORIZON_EMPTY : new FluidState(fluid, amount, source, falling);
        fluid.horizon$setDefaultState(state);
        BuiltInRegistries.horizon$setFluid(id, fluid);
        if (fieldName != null) setConstant(constants, fieldName, fluid);
        return fluid;
    }

    private static void initBlocks() {
        // Always have the air block registered; Blocks.* constants that exist in the facade follow.
        getBlock("minecraft:air");
        try {
            for (Field f : Blocks.class.getDeclaredFields()) {
                if (!Modifier.isStatic(f.getModifiers()) || f.getType() != Block.class) continue;
                String named = namedField(f.getName());
                String id = "minecraft:" + named.toLowerCase(Locale.ROOT);
                Block block = getBlock(id);
                f.setAccessible(true);
                if (f.get(null) == null) f.set(null, block);
            }
        } catch (Throwable t) {
            System.out.println("[horizon-java-host] could not fill Blocks constants: " + t);
        }
    }

    private static String propertyNameForField(String field) {
        return switch (field) {
            case "HORIZONTAL_AXIS", "AXIS" -> "axis";
            case "FACING", "FACING_HOPPER", "HORIZONTAL_FACING" -> "facing";
            case "CHEST_TYPE", "PISTON_TYPE", "SLAB_TYPE" -> "type";
            case "MODE_COMPARATOR", "STRUCTUREBLOCK_MODE", "TEST_BLOCK_MODE" -> "mode";
            case "ATTACH_FACE" -> "face";
            case "BELL_ATTACHMENT" -> "attachment";
            case "DOOR_HINGE" -> "hinge";
            case "NOTEBLOCK_INSTRUMENT" -> "instrument";
            case "STAIRS_SHAPE", "RAIL_SHAPE", "RAIL_SHAPE_STRAIGHT" -> "shape";
            case "LEVEL", "LEVEL_CAULDRON", "LEVEL_COMPOSTER", "LEVEL_FLOWING" -> "level";
            case "LEVEL_HONEY" -> "honey_level";
            case "BED_PART" -> "part";
            case "BAMBOO_LEAVES" -> "leaves";
            case "DOUBLE_BLOCK_HALF", "HALF" -> "half";
            case "DRIPSTONE_THICKNESS" -> "thickness";
            case "RESPAWN_ANCHOR_CHARGES" -> "charges";
            case "ROTATION_16" -> "rotation";
            default -> {
                String lower = field.toLowerCase(Locale.ROOT);
                if (lower.startsWith("chiseled_bookshelf_slot_")) {
                    yield lower.substring("chiseled_bookshelf_".length());
                }
                yield lower;
            }
        };
    }

    /** Fills the BlockStateProperties constants the facade's mods reference (they are null stubs otherwise). */
    private static void initBlockStateProperties() {
        try {
            Class<?> bsp = net.minecraft.world.level.block.state.properties.BlockStateProperties.class;
            for (Field f : bsp.getDeclaredFields()) {
                if (!Modifier.isStatic(f.getModifiers())) continue;
                Class<?> type = f.getType();
                if (type != BooleanProperty.class && type != IntegerProperty.class && type != EnumProperty.class) continue;
                try {
                    f.setAccessible(true);
                    if (f.get(null) != null) continue;
                    String name = propertyNameForField(namedField(f.getName()));
                    if (type == BooleanProperty.class) {
                        f.set(null, BooleanProperty.create(name));
                    } else if (type == IntegerProperty.class) {
                        f.set(null, IntegerProperty.create(name, 0, 25));
                    } else {
                        Class<?> enumClass = genericEnumClass(f);
                        EnumProperty prop = enumClass != null ? EnumProperty.create(name, enumClass)
                            : enumProperty(name);
                        if (prop != null) f.set(null, prop);
                    }
                } catch (Throwable t) {
                    System.out.println("[horizon-java-host] could not fill BlockStateProperties."
                        + namedField(f.getName()) + ": " + t);
                }
            }
        } catch (Throwable t) {
            System.out.println("[horizon-java-host] could not fill BlockStateProperties: " + t);
        }
    }

    private static Class<?> genericEnumClass(Field f) {
        try {
            Type generic = f.getGenericType();
            if (generic instanceof ParameterizedType pt && pt.getActualTypeArguments().length == 1
                && pt.getActualTypeArguments()[0] instanceof Class<?> c && c.isEnum()) {
                return c;
            }
        } catch (Throwable ignored) {}
        return null;
    }

    /** One Block instance per id, shared by constants, registries and snapshot states. */
    public static synchronized Block getBlock(String id) {
        if (id == null || id.isEmpty()) id = "minecraft:air";
        Block existing = BLOCKS.get(id);
        if (existing != null) return existing;
        Block block = new Block(id);
        BLOCKS.put(id, block);
        BuiltInRegistries.horizon$setBlock(id, block);
        return block;
    }

    public static String idOf(Block block) {
        return block != null ? block.horizon$id() : "minecraft:air";
    }

    public static boolean isAirId(String id) {
        return "minecraft:air".equals(id) || "minecraft:cave_air".equals(id) || "minecraft:void_air".equals(id);
    }

    private static <E extends Enum<E>> E findEnum(Class<E> cls, String raw) {
        for (E c : cls.getEnumConstants()) {
            String serialized = c instanceof net.minecraft.util.StringRepresentable sr
                ? sr.getSerializedName() : c.name().toLowerCase(Locale.ROOT);
            if (serialized.equals(raw) || c.name().equalsIgnoreCase(raw)) return c;
        }
        return null;
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static EnumProperty enumProperty(String name) {
        Property<?> cached = PROPERTIES.get("enum:" + name);
        if (cached != null) return (EnumProperty) cached;
        EnumProperty prop = EnumProperty.fromParser(name, List.of(),
            new java.util.function.Function<String, Comparable<?>>() {
                @Override public Comparable<?> apply(String raw) {
                    return parseEnum(name, raw);
                }
            });
        PROPERTIES.put("enum:" + name, prop);
        return prop;
    }

    private static Comparable<?> parseEnum(String key, String raw) {
        try {
            switch (key) {
                case "facing":
                case "vertical_direction": {
                    Direction d = findEnum(Direction.class, raw);
                    return d != null ? d : raw;
                }
                case "axis": {
                    Direction.Axis a = findEnum(Direction.Axis.class, raw);
                    return a != null ? a : raw;
                }
                case "half": {
                    Half h = findEnum(Half.class, raw);
                    if (h != null) return h;
                    DoubleBlockHalf d = findEnum(DoubleBlockHalf.class, raw);
                    return d != null ? d : raw;
                }
                case "face": {
                    AttachFace f = findEnum(AttachFace.class, raw);
                    return f != null ? f : raw;
                }
                case "type": {
                    for (Class<? extends Enum<?>> cls : List.of(ChestType.class, SlabType.class,
                            PistonType.class, BedPart.class)) {
                        Enum<?> e = findRaw(cls, raw);
                        if (e != null) return e;
                    }
                    return raw;
                }
                case "hinge": {
                    DoorHingeSide e = findEnum(DoorHingeSide.class, raw);
                    return e != null ? e : raw;
                }
                case "part": {
                    BedPart e = findEnum(BedPart.class, raw);
                    return e != null ? e : raw;
                }
                case "shape": {
                    StairsShape s = findEnum(StairsShape.class, raw);
                    if (s != null) return s;
                    RailShape r = findEnum(RailShape.class, raw);
                    return r != null ? r : raw;
                }
                case "attachment": {
                    BellAttachType e = findEnum(BellAttachType.class, raw);
                    return e != null ? e : raw;
                }
                case "leaves": {
                    BambooLeaves e = findEnum(BambooLeaves.class, raw);
                    return e != null ? e : raw;
                }
                case "mode": {
                    ComparatorMode e = findEnum(ComparatorMode.class, raw);
                    return e != null ? e : raw;
                }
                case "orientation": {
                    FrontAndTop e = findEnum(FrontAndTop.class, raw);
                    return e != null ? e : raw;
                }
                default:
                    return raw;
            }
        } catch (Throwable t) {
            return raw;
        }
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static Enum<?> findRaw(Class<? extends Enum<?>> cls, String raw) {
        return findEnum((Class) cls, raw);
    }

    private static Property<?> propertyFor(String name, String raw) {
        if ("true".equals(raw) || "false".equals(raw)) {
            return PROPERTIES.computeIfAbsent("bool:" + name, k -> BooleanProperty.create(name));
        }
        try {
            int v = Integer.parseInt(raw);
            int min = Math.min(0, v);
            int max = Math.max(25, v);
            return PROPERTIES.computeIfAbsent("int:" + name + ":" + min + ":" + max,
                k -> IntegerProperty.create(name, min, max));
        } catch (NumberFormatException ignored) {}
        return enumProperty(name);
    }

    public static FluidState fluidStateForId(String blockId) {
        if (blockId == null) return FluidState.HORIZON_EMPTY;
        return switch (blockId) {
            case "minecraft:water", "minecraft:bubble_column", "minecraft:kelp",
                 "minecraft:kelp_plant", "minecraft:seagrass", "minecraft:tall_seagrass" ->
                fluidState("minecraft:water", 8, true, false);
            case "minecraft:lava" -> fluidState("minecraft:lava", 8, true, false);
            default -> FluidState.HORIZON_EMPTY;
        };
    }

    public static synchronized FluidState fluidState(String id, int amount, boolean source, boolean falling) {
        if (id == null || id.isEmpty() || amount <= 0) return FluidState.HORIZON_EMPTY;
        String key = id + "|" + amount + "|" + (source ? 1 : 0) + "|" + (falling ? 1 : 0);
        FluidState cached = FLUIDS.get(key);
        if (cached != null) return cached;
        Fluid fluid;
        switch (id) {
            case "minecraft:water" -> fluid = falling || !source ? flowingWater : water;
            case "minecraft:lava" -> fluid = falling || !source ? flowingLava : lava;
            default -> fluid = CUSTOM_FLUIDS.computeIfAbsent(id, k -> {
                FlowingFluid f = new FlowingFluid();
                String family = k.contains(":") ? k.substring(k.indexOf(':') + 1) : k;
                f.horizon$init(k, family, false);
                BuiltInRegistries.horizon$setFluid(k, f);
                return f;
            });
        }
        if (fluid == null) fluid = flowingWater;
        FluidState state = new FluidState(fluid, Math.max(1, Math.min(8, amount)), source, falling);
        FLUIDS.put(key, state);
        return state;
    }

    public static FluidState emptyFluidState() { return FluidState.HORIZON_EMPTY; }

    private static VoxelShape shapeOf(List<float[]> boxes) {
        if (boxes == null || boxes.isEmpty()) return Shapes.empty();
        VoxelShape shape = Shapes.empty();
        for (float[] b : boxes) {
            if (b == null || b.length < 6) continue;
            shape = Shapes.or(shape, Shapes.box(b[0], b[1], b[2], b[3], b[4], b[5]));
        }
        return shape;
    }

    /** The canonical state for a snapshot palette entry. */
    public static synchronized BlockState state(String blockId, List<String[]> properties, FluidState fluid,
                                                int flags, int emission, int lightBlock, int renderShape,
                                                List<float[]> outline) {
        StringBuilder key = new StringBuilder(blockId == null ? "minecraft:air" : blockId);
        if (properties != null && !properties.isEmpty()) {
            key.append('[');
            boolean first = true;
            for (String[] p : properties) {
                if (p == null || p.length < 2) continue;
                if (!first) key.append(',');
                first = false;
                key.append(p[0]).append('=').append(p[1]);
            }
            key.append(']');
        }
        String stateKey = key.toString();
        BlockState cached = STATES.get(stateKey);
        if (cached != null) return cached;
        Block block = getBlock(blockId);
        Map<Property<?>, Comparable<?>> values = new LinkedHashMap<>();
        Map<String, Comparable<?>> byName = new LinkedHashMap<>();
        if (properties != null) {
            for (String[] p : properties) {
                if (p == null || p.length < 2) continue;
                Property<?> prop = propertyFor(p[0], p[1]);
                Comparable<?> typed = prop.horizonParse(p[1]);
                values.put(prop, typed);
                byName.put(p[0], typed);
            }
        }
        boolean air = (flags & F_AIR) != 0;
        VoxelShape shape = shapeOf(outline);
        BlockState state = new BlockState(block, values, byName, fluid != null ? fluid : FluidState.HORIZON_EMPTY,
            air, (flags & F_SOLID_RENDER) != 0, (flags & F_CAN_OCCLUDE) != 0,
            (flags & F_FULL_COLLISION) != 0, (flags & F_SKYLIGHT_DOWN) != 0,
            (flags & F_LEGACY_SOLID) != 0, (flags & F_BLOCK_ENTITY) != 0,
            (flags & F_SHAPE_OCCLUSION) != 0, emission, lightBlock, renderShape, shape, "");
        STATES.put(stateKey, state);
        block.horizon$setDefaultState(state);
        Block.BLOCK_STATE_REGISTRY.add(state);
        return state;
    }

    /** The placeholder default state for a block no snapshot state has described yet. */
    public static synchronized BlockState defaultState(String blockId) {
        String id = blockId == null ? "minecraft:air" : blockId;
        BlockState cached = DEFAULTS.get(id);
        if (cached != null) return cached;
        Block block = getBlock(id);
        BlockState snapshot = STATES.get(id);
        if (snapshot != null) return snapshot;
        boolean air = isAirId(id);
        FluidState fluid = fluidStateForId(id);
        boolean liquid = !fluid.isEmpty();
        VoxelShape shape = air || liquid ? Shapes.empty() : Shapes.block();
        int flags = (air ? F_AIR : 0)
            | (!air && !liquid ? F_SOLID_RENDER | F_CAN_OCCLUDE | F_FULL_COLLISION | F_LEGACY_SOLID | F_SHAPE_OCCLUSION : 0)
            | (air ? F_SKYLIGHT_DOWN : 0);
        BlockState state = new BlockState(block, new LinkedHashMap<>(), new LinkedHashMap<>(), fluid,
            air, (flags & F_SOLID_RENDER) != 0, (flags & F_CAN_OCCLUDE) != 0,
            (flags & F_FULL_COLLISION) != 0, (flags & F_SKYLIGHT_DOWN) != 0,
            (flags & F_LEGACY_SOLID) != 0, false, (flags & F_SHAPE_OCCLUSION) != 0,
            0, 0, 0, shape, "");
        DEFAULTS.put(id, state);
        block.horizon$setDefaultState(state);
        Block.BLOCK_STATE_REGISTRY.add(state);
        return state;
    }

    public static synchronized BlockState airState() {
        return defaultState("minecraft:air");
    }
}
