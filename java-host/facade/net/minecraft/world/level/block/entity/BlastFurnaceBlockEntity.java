package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE BlastFurnaceBlockEntity: a furnace block entity. */
public class BlastFurnaceBlockEntity extends AbstractFurnaceBlockEntity {
    public BlastFurnaceBlockEntity(BlockPos pos, BlockState state) { this(null, pos, state); }
    public BlastFurnaceBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected BlastFurnaceBlockEntity() { super(); }
}
