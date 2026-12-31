package net.minecraft.world.level.block;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE EntityBlock: the block-side hook that creates block entities (used by LevelChunk and Litematica). */
public interface EntityBlock {
    BlockEntity newBlockEntity(BlockPos pos, BlockState state);
}
