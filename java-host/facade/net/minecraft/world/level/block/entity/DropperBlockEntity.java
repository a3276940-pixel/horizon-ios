package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE DropperBlockEntity: a dispenser-style container block entity. */
public class DropperBlockEntity extends DispenserBlockEntity {
    public DropperBlockEntity(BlockPos pos, BlockState state) { super(pos, state); }
    protected DropperBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected DropperBlockEntity() { super(); }
}
