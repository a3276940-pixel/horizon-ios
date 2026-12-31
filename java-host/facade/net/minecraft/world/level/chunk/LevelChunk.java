package net.minecraft.world.level.chunk;

import java.util.Map;
import net.minecraft.core.BlockPos;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.EntityBlock;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.material.FluidState;

/**
 * FACADE LevelChunk: the concrete chunk used by both facade worlds (ClientLevel snapshot stubs and
 * Litematica's ChunkSchematic / Tweakeroo's FakeChunk subclasses). Holds a plain map of block entities
 * so subclasses can populate it themselves through setBlockEntity / EntityBlock.newBlockEntity.
 */
public class LevelChunk extends ChunkAccess {
    protected final Level level;

    public LevelChunk(Level level, ChunkPos pos) {
        super(pos, level);
        this.level = level;
    }

    public Level getLevel() {
        return this.level;
    }

    @Override
    public BlockState getBlockState(BlockPos pos) {
        return super.getBlockState(pos);
    }

    @Override
    public FluidState getFluidState(BlockPos pos) {
        return super.getFluidState(pos);
    }

    public FluidState getFluidState(int x, int y, int z) {
        return this.getBlockState(x, y, z).getFluidState();
    }

    @Override
    public BlockState setBlockState(BlockPos pos, BlockState state, int flags) {
        if (pos == null || state == null) return null;
        int y = pos.getY();
        if (this.isOutsideBuildHeight(pos)) return null;
        LevelChunkSection section = this.getSection(this.getSectionIndex(y));
        if (section == null) return null;
        if (section.hasOnlyAir() && state.isAir()) return null;
        int localX = pos.getX() & 15;
        int localY = y & 15;
        int localZ = pos.getZ() & 15;
        BlockState old = section.setBlockState(localX, localY, localZ, state);
        if (old == state) return null;
        Block oldBlock = old.getBlock();
        Block newBlock = state.getBlock();
        // Litematica's MixinWorldChunk redirects this Level.isClientSide field read.
        boolean clientSide = this.level != null && this.level.isClientSide;
        if (!clientSide) {
            this.markUnsaved();
        }
        if (oldBlock != newBlock) {
            this.removeBlockEntity(pos);
        }
        if (state.hasBlockEntity() && newBlock instanceof EntityBlock entityBlock) {
            BlockEntity blockEntity = this.getBlockEntity(pos, EntityCreationType.CHECK);
            if (blockEntity == null) {
                blockEntity = entityBlock.newBlockEntity(pos, state);
                if (blockEntity != null) {
                    this.setBlockEntity(blockEntity);
                }
            } else {
                blockEntity.setBlockState(state);
            }
        }
        return old;
    }

    public void addEntity(Entity entity) {
    }

    public BlockEntity getBlockEntity(BlockPos pos) {
        return pos == null ? null : this.blockEntities.get(pos);
    }

    public BlockEntity getBlockEntity(BlockPos pos, EntityCreationType type) {
        if (pos == null) return null;
        BlockEntity blockEntity = this.blockEntities.get(pos);
        if (blockEntity != null && blockEntity.isRemoved()) {
            this.blockEntities.remove(pos);
            return null;
        }
        if (blockEntity == null && type == EntityCreationType.IMMEDIATE) {
            blockEntity = this.createBlockEntity(pos);
            if (blockEntity != null) {
                this.setBlockEntity(blockEntity);
            }
        }
        return blockEntity;
    }

    private BlockEntity createBlockEntity(BlockPos pos) {
        BlockState state = this.getBlockState(pos);
        if (state.hasBlockEntity() && state.getBlock() instanceof EntityBlock entityBlock) {
            return entityBlock.newBlockEntity(pos, state);
        }
        return null;
    }

    public void setBlockEntity(BlockEntity blockEntity) {
        if (blockEntity == null) return;
        BlockPos pos = blockEntity.getBlockPos();
        if (pos == null) return;
        if (this.level != null) {
            blockEntity.setLevel(this.level);
        }
        this.blockEntities.put(pos, blockEntity);
    }

    public void removeBlockEntity(BlockPos pos) {
        if (pos == null) return;
        BlockEntity removed = this.blockEntities.remove(pos);
        if (removed != null) {
            removed.setRemoved();
        }
    }

    public Map<BlockPos, BlockEntity> getBlockEntities() {
        return this.blockEntities;
    }

    public boolean isEmpty() {
        for (LevelChunkSection section : this.getSections()) {
            if (section != null && !section.hasOnlyAir()) return false;
        }
        return true;
    }

    @Override
    public ChunkStatus getPersistedStatus() {
        return ChunkStatus.FULL;
    }

    public enum EntityCreationType {
        IMMEDIATE,
        QUEUED,
        CHECK
    }
}
