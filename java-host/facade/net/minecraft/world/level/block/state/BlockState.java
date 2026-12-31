package net.minecraft.world.level.block.state;

import com.mojang.serialization.MapCodec;
import dev.horizon.facade.HorizonBlocks;
import it.unimi.dsi.fastutil.objects.Reference2ObjectArrayMap;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.Holder;
import net.minecraft.resources.ResourceKey;
import net.minecraft.tags.TagKey;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Mirror;
import net.minecraft.world.level.block.Rotation;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.shapes.CollisionContext;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

/**
 * FACADE BlockState: one canonical state per (block id + property map), carrying the flags, outline
 * shape and fluid state from Horizon's world snapshot. Shapes/light/air/solidity are real; redstone
 * signals, tags and property cycling/setValue are approximated.
 */
public class BlockState extends BlockBehaviour.BlockStateBase {
    private final Block horizonBlock;
    private final int horizonId;
    private final String horizonBlockId;
    private final List<Property<?>> horizonProperties;
    private final Map<Property<?>, Comparable<?>> horizonValues;
    private final Map<String, Comparable<?>> horizonValuesByName;
    private final FluidState horizonFluid;
    private final boolean horizonAir;
    private final boolean horizonSolidRender;
    private final boolean horizonCanOcclude;
    private final boolean horizonFullCollision;
    private final boolean horizonSkylightDown;
    private final boolean horizonLegacySolid;
    private final boolean horizonBlockEntity;
    private final boolean horizonShapeOcclusion;
    private final int horizonEmission;
    private final int horizonLightBlock;
    private final int horizonRenderShape;
    private final VoxelShape horizonShape;
    private final String horizonDescription;
    private Holder<Block> horizonHolder;

    /** Plain constructor used by the few places that build a placeholder directly (air). */
    public BlockState(Block block, Reference2ObjectArrayMap<Property<?>, Comparable<?>> values, MapCodec<BlockState> codec) {
        this(block, values, null, null, false, false, false, false, false, false, false, false,
            0, 0, 0, null, "");
    }

    /** Constructor used by {@link HorizonBlocks} for a snapshot palette entry. */
    public BlockState(Block block, Map<Property<?>, Comparable<?>> values, Map<String, Comparable<?>> byName,
                      FluidState fluid, boolean air, boolean solidRender, boolean canOcclude,
                      boolean fullCollision, boolean skylightDown, boolean legacySolid,
                      boolean blockEntity, boolean shapeOcclusion, int emission, int lightBlock,
                      int renderShape, VoxelShape shape, String description) {
        this(block, arrayMap(values), byName, fluid, air, solidRender, canOcclude, fullCollision,
            skylightDown, legacySolid, blockEntity, shapeOcclusion, emission, lightBlock,
            renderShape, shape, description);
    }

    private BlockState(Block block, Reference2ObjectArrayMap<Property<?>, Comparable<?>> values,
                       Map<String, Comparable<?>> byName, FluidState fluid, boolean air,
                       boolean solidRender, boolean canOcclude, boolean fullCollision,
                       boolean skylightDown, boolean legacySolid, boolean blockEntity,
                       boolean shapeOcclusion, int emission, int lightBlock, int renderShape,
                       VoxelShape shape, String description) {
        super(block, values != null ? values : new Reference2ObjectArrayMap<>(), null);
        this.horizonBlock = block;
        this.horizonId = com.horizon.facade.Marker.nextId();
        this.horizonBlockId = block != null && block.horizon$id() != null ? block.horizon$id() : "minecraft:unknown";
        boolean plainPlaceholder = shape == null && description != null && description.isEmpty();
        if (plainPlaceholder) {
            // Direct construction (Miss fallback): derive minimal defaults from the block id.
            boolean inferredAir = isAirId(this.horizonBlockId);
            boolean inferredSolid = !inferredAir;
            air = inferredAir;
            solidRender = inferredSolid;
            canOcclude = inferredSolid;
            fullCollision = inferredSolid;
            skylightDown = inferredAir;
            legacySolid = inferredSolid;
            shape = inferredAir ? Shapes.empty() : Shapes.block();
            if (fluid == null) fluid = HorizonBlocks.fluidStateForId(this.horizonBlockId);
        }
        this.horizonFluid = fluid != null ? fluid : FluidState.HORIZON_EMPTY;
        this.horizonAir = air;
        this.horizonSolidRender = solidRender;
        this.horizonCanOcclude = canOcclude;
        this.horizonFullCollision = fullCollision;
        this.horizonSkylightDown = skylightDown;
        this.horizonLegacySolid = legacySolid;
        this.horizonBlockEntity = blockEntity;
        this.horizonShapeOcclusion = shapeOcclusion;
        this.horizonEmission = emission;
        this.horizonLightBlock = lightBlock;
        this.horizonRenderShape = renderShape;
        this.horizonShape = shape != null ? shape : Shapes.empty();
        Map<Property<?>, Comparable<?>> props = new LinkedHashMap<>();
        Map<String, Comparable<?>> names = new LinkedHashMap<>();
        List<Property<?>> list = new ArrayList<>();
        if (values != null) {
            for (var e : values.entrySet()) {
                Property<?> p = e.getKey();
                if (p == null) continue;
                list.add(p);
                props.put(p, e.getValue());
                names.put(p.getName(), e.getValue());
            }
        }
        if (byName != null) {
            for (var e : byName.entrySet()) names.putIfAbsent(e.getKey(), e.getValue());
        }
        Collections.sort(list, (a, b) -> a.getName().compareTo(b.getName()));
        this.horizonProperties = List.copyOf(list);
        this.horizonValues = Collections.unmodifiableMap(props);
        this.horizonValuesByName = Collections.unmodifiableMap(names);
        StringBuilder sb = new StringBuilder(this.horizonBlockId);
        if (!this.horizonValuesByName.isEmpty()) {
            sb.append('[');
            boolean first = true;
            for (Property<?> p : this.horizonProperties) {
                if (!first) sb.append(',');
                first = false;
                sb.append(p.getName()).append('=').append(((Property) p).getName((Comparable) this.horizonValues.get(p)));
            }
            sb.append(']');
        }
        this.horizonDescription = description == null || description.isEmpty() ? sb.toString() : description;
    }

    private static boolean isAirId(String id) {
        return "minecraft:air".equals(id) || "minecraft:cave_air".equals(id) || "minecraft:void_air".equals(id);
    }

    private static Reference2ObjectArrayMap<Property<?>, Comparable<?>> arrayMap(Map<Property<?>, Comparable<?>> map) {
        Reference2ObjectArrayMap<Property<?>, Comparable<?>> out = new Reference2ObjectArrayMap<>();
        if (map != null) out.putAll(map);
        return out;
    }

    @Override public Block getBlock() { return this.horizonBlock; }
    @Override protected BlockState asState() { return this; }
    @Override public Holder<Block> getBlockHolder() {
        if (this.horizonHolder == null) this.horizonHolder = new Holder.Reference<>(this.horizonBlock);
        return this.horizonHolder;
    }
    @Override public boolean isAir() { return this.horizonAir; }
    @Override public boolean blocksMotion() { return !this.horizonAir && (this.horizonLegacySolid || this.horizonFullCollision); }
    @Override public boolean isSolid() { return this.horizonLegacySolid; }
    @Override public boolean isSolidRender() { return this.horizonSolidRender; }
    @Override public boolean canOcclude() { return this.horizonCanOcclude; }
    @Override public boolean liquid() { return !this.horizonFluid.isEmpty(); }
    @Override public boolean propagatesSkylightDown() { return this.horizonSkylightDown; }
    @Override public int getLightBlock() { return this.horizonLightBlock; }
    @Override public int getLightEmission() { return this.horizonEmission; }
    @Override public net.minecraft.world.level.block.RenderShape getRenderShape() {
        // 1.21.5's RenderShape only has MODEL and INVISIBLE; special/animated renderers are flagged
        // separately through horizon$isAnimated().
        if (this.horizonRenderShape == 1) return net.minecraft.world.level.block.RenderShape.INVISIBLE;
        return net.minecraft.world.level.block.RenderShape.MODEL;
    }
    /** Horizon: raw wire render shape (0 = MODEL, 1 = INVISIBLE, 2 = ENTITYBLOCK_ANIMATED). */
    public int horizon$renderShape() {
        return this.horizonRenderShape;
    }
    /** Horizon: true for blocks the client draws with block-entity/special renderers, not baked cubes. */
    public boolean horizon$isAnimated() {
        return this.horizonRenderShape == 2;
    }
    @Override public float getShadeBrightness(BlockGetter level, BlockPos pos) { return this.horizonFullCollision ? 0.2F : 1.0F; }
    @Override public boolean hasBlockEntity() { return this.horizonBlockEntity; }
    @Override public boolean isRandomlyTicking() { return false; }
    @Override public long getSeed(BlockPos pos) { return pos == null ? 0L : pos.asLong(); }
    @Override public VoxelShape getShape(BlockGetter level, BlockPos pos) { return this.horizonShape; }
    @Override public VoxelShape getShape(BlockGetter level, BlockPos pos, CollisionContext context) { return this.horizonShape; }
    @Override public VoxelShape getCollisionShape(BlockGetter level, BlockPos pos) {
        return this.horizonFullCollision ? Shapes.block() : this.horizonShape;
    }
    @Override public VoxelShape getCollisionShape(BlockGetter level, BlockPos pos, CollisionContext context) {
        return this.getCollisionShape(level, pos);
    }
    @Override public VoxelShape getInteractionShape(BlockGetter level, BlockPos pos) { return this.horizonShape; }
    @Override public VoxelShape getBlockSupportShape(BlockGetter level, BlockPos pos) { return this.horizonShape; }
    @Override public VoxelShape getVisualShape(BlockGetter level, BlockPos pos, CollisionContext context) { return this.horizonShape; }
    @Override public VoxelShape getEntityInsideCollisionShape(BlockGetter level, BlockPos pos, Entity entity) { return this.horizonShape; }
    @Override public VoxelShape getFaceOcclusionShape(Direction direction) {
        if (direction == null) return Shapes.empty();
        try {
            if (!this.horizonCanOcclude) return Shapes.empty();
            VoxelShape shape = this.horizonShape;
            if (shape == null || shape.isEmpty()) return Shapes.empty();
            VoxelShape face = shape.getFaceShape(direction);
            if (face == null || face.isEmpty()) return Shapes.empty();
            if (face == Shapes.block() || face.equals(Shapes.block())) return Shapes.block();
            AABB bounds = shape.bounds();
            if (bounds != null && isFullCubeBounds(bounds) && touchesBoundary(bounds, direction)) return Shapes.block();
            return face;
        } catch (Throwable ignored) {
            return this.horizonCanOcclude ? Shapes.block() : Shapes.empty();
        }
    }
    private static boolean isFullCubeBounds(AABB bounds) {
        if (bounds == null) return false;
        final double eps = 1.0E-4;
        return bounds.minX <= eps && bounds.minY <= eps && bounds.minZ <= eps
            && bounds.maxX >= 1.0 - eps && bounds.maxY >= 1.0 - eps && bounds.maxZ >= 1.0 - eps;
    }
    private static boolean touchesBoundary(AABB bounds, Direction direction) {
        if (bounds == null || direction == null) return false;
        final double eps = 1.0E-4;
        if (direction == Direction.DOWN) return bounds.minY <= eps;
        if (direction == Direction.UP) return bounds.maxY >= 1.0 - eps;
        if (direction == Direction.NORTH) return bounds.minZ <= eps;
        if (direction == Direction.SOUTH) return bounds.maxZ >= 1.0 - eps;
        if (direction == Direction.WEST) return bounds.minX <= eps;
        if (direction == Direction.EAST) return bounds.maxX >= 1.0 - eps;
        return false;
    }
    @Override public VoxelShape getOcclusionShape() {
        return this.horizonShapeOcclusion || this.horizonFullCollision ? Shapes.block() : Shapes.empty();
    }
    @Override public boolean isFaceSturdy(BlockGetter level, BlockPos pos, Direction direction) { return this.horizonFullCollision; }
    @Override public boolean isCollisionShapeFullBlock(BlockGetter level, BlockPos pos) { return this.horizonFullCollision; }
    @Override public boolean isRedstoneConductor(BlockGetter level, BlockPos pos) { return this.horizonFullCollision; }
    @Override public boolean isSignalSource() { return false; }
    @Override public boolean isViewBlocking(BlockGetter level, BlockPos pos) { return this.horizonFullCollision; }
    @Override public boolean isSuffocating(BlockGetter level, BlockPos pos) { return this.horizonFullCollision; }
    @Override public boolean canBeReplaced() { return false; }
    @Override public boolean canBeReplaced(net.minecraft.world.item.context.BlockPlaceContext context) { return false; }
    @Override public boolean canSurvive(LevelReader level, BlockPos pos) { return true; }
    @Override public BlockState rotate(Rotation rotation) { return this; }
    @Override public BlockState mirror(Mirror mirror) { return this; }
    @Override public boolean is(TagKey<Block> tag) { return false; }
    @Override public boolean is(Block block) { return this.horizonBlock == block; }
    @Override public boolean is(Holder<Block> holder) { return holder != null && holder.value() == this.horizonBlock; }
    @Override public boolean is(ResourceKey<Block> key) {
        return key != null && this.horizonBlockId.equals(key.location().toString());
    }
    @Override public int getSignal(BlockGetter level, BlockPos pos, Direction direction) { return 0; }
    @Override public int getDirectSignal(BlockGetter level, BlockPos pos, Direction direction) { return 0; }
    @Override public FluidState getFluidState() { return this.horizonFluid; }
    @Override public Collection<Property<?>> getProperties() { return this.horizonProperties; }
    @Override public boolean hasProperty(Property<?> property) {
        return property != null && this.horizonValuesByName.containsKey(property.getName());
    }
    @Override public <T extends Comparable<T>> T getValue(Property<T> property) {
        if (property == null) return null;
        Comparable<?> v = this.horizonValuesByName.get(property.getName());
        if (v instanceof Comparable<?> c) return (T) c;
        return null;
    }
    @Override public <T extends Comparable<T>> Optional<T> getOptionalValue(Property<T> property) {
        return Optional.ofNullable(this.getValue(property));
    }
    @Override public <T extends Comparable<T>> T getValueOrElse(Property<T> property, T fallback) {
        T v = this.getValue(property);
        return v != null ? v : fallback;
    }
    public Map<Property<?>, Comparable<?>> getValues() { return this.horizonValues; }
    @Override public <T extends Comparable<T>, V extends T> BlockState setValue(Property<T> property, V value) { return this; }
    @Override public int hashCode() {
        return this.horizonBlockId.hashCode() * 31 + this.horizonValuesByName.hashCode();
    }
    @Override public boolean equals(Object o) {
        if (this == o) return true;
        if (!(o instanceof BlockState other)) return false;
        return this.horizonBlockId.equals(other.horizonBlockId)
            && this.horizonValuesByName.equals(other.horizonValuesByName);
    }
    @Override public String toString() { return this.horizonDescription; }
}
