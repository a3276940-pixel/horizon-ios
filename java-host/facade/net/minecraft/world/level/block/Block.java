package net.minecraft.world.level.block;

import dev.horizon.facade.HorizonBlocks;
import it.unimi.dsi.fastutil.objects.Reference2ObjectArrayMap;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.IdMapper;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MutableComponent;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.context.BlockPlaceContext;
import net.minecraft.world.level.ItemLike;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

/**
 * FACADE Block: one instance per block id, shared by {@code Blocks.*} constants, {@code
 * BuiltInRegistries.BLOCK} and the world snapshot's palette. Its default state is air-like only until
 * the snapshot (or {@link HorizonBlocks}) knows the block's real state.
 */
public class Block extends BlockBehaviour implements ItemLike, EntityBlock {
    public static final IdMapper<BlockState> BLOCK_STATE_REGISTRY = new IdMapper<>();
    private String horizonId = "minecraft:unknown";
    private BlockState horizonDefaultState;

    public Block(BlockBehaviour.Properties properties) { super(properties); }
    public Block(String id) { this((BlockBehaviour.Properties) null); this.horizonId = id; }

    @Override public BlockEntity newBlockEntity(BlockPos pos, BlockState state) { return null; }

    @Override protected com.mojang.serialization.MapCodec<? extends Block> codec() { return null; }

    public String horizon$id() { return this.horizonId; }
    public void horizon$setId(String id) { this.horizonId = id; }

    public final BlockState defaultBlockState() {
        if (this.horizonDefaultState == null) {
            this.horizonDefaultState = HorizonBlocks.defaultState(this.horizonId);
        }
        return this.horizonDefaultState;
    }
    /** Used by HorizonBlocks when the snapshot has a canonical state for this block. */
    public void horizon$setDefaultState(BlockState state) {
        if (this.horizonDefaultState == null) this.horizonDefaultState = state;
    }

    public static int getId(BlockState state) { return BLOCK_STATE_REGISTRY.getId(state); }
    public static BlockState stateById(int id) { return BLOCK_STATE_REGISTRY.byId(id); }

    /**
     * Horizon: vanilla-style face culling test. A face of {@code state} toward {@code direction} is skipped
     * when the neighbour's face-occlusion shape toward {@code direction.getOpposite()} covers the whole face.
     */
    public static boolean shouldRenderFace(BlockState state, BlockState neighbor, Direction direction) {
        if (state == null || neighbor == null || direction == null) return true;
        try {
            if (neighbor.isAir()) return true;
            VoxelShape neighborFace = neighbor.getFaceOcclusionShape(direction.getOpposite());
            if (neighborFace == null || neighborFace.isEmpty()) return true;
            if (neighborFace == Shapes.block() || neighborFace.equals(Shapes.block())) return false;
            VoxelShape ownFace = state.getFaceOcclusionShape(direction);
            if (ownFace == null || ownFace.isEmpty()) return true;
            AABB bounds = neighborFace.bounds();
            if (bounds == null) return true;
            final double eps = 1.0E-4;
            boolean coversFullFace = bounds.minX <= eps && bounds.minY <= eps && bounds.minZ <= eps
                && bounds.maxX >= 1.0 - eps && bounds.maxY >= 1.0 - eps && bounds.maxZ >= 1.0 - eps;
            return !coversFullFace;
        } catch (Throwable ignored) {
            return true;
        }
    }

    public BlockState getStateForPlacement(BlockPlaceContext context) { return this.defaultBlockState(); }
    /** Pre-remap name of Block.onBroken (method_9585): MiniHUD injects at the call in MultiPlayerGameMode.destroyBlock. */
    public void destroy(net.minecraft.world.level.LevelAccessor level, BlockPos pos, BlockState state) {}
    /** Vanilla's default block friction; the facade does not carry per-block properties. */
    public float getFriction() { return 0.6F; }
    public float getSpeedFactor() { return 1.0F; }
    public float getJumpFactor() { return 1.0F; }
    @Override protected Block asBlock() { return this; }
    @Override public Item asItem() {
        try {
            Object item = BuiltInRegistries.ITEM.getOptional(ResourceLocation.tryParse(this.horizonId)).orElse(null);
            return item instanceof Item i ? i : null;
        } catch (Throwable t) {
            return null;
        }
    }
    @Override public String toString() { return this.horizonId; }
    public MutableComponent getName() { return Component.literal(this.horizonId); }
}
