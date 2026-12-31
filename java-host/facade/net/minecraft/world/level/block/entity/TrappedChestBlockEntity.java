package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE TrappedChestBlockEntity: a chest block entity. */
public class TrappedChestBlockEntity extends ChestBlockEntity {
    public TrappedChestBlockEntity(BlockPos pos, BlockState state) { super(pos, state); }
    protected TrappedChestBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected TrappedChestBlockEntity() { super(); }
}
