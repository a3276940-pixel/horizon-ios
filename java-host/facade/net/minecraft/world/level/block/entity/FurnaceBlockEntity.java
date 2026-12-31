package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE FurnaceBlockEntity: input/fuel/result slots from the snapshot payload. */
public class FurnaceBlockEntity extends AbstractFurnaceBlockEntity {
    public FurnaceBlockEntity(BlockPos pos, BlockState state) { this(null, pos, state); }
    public FurnaceBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected FurnaceBlockEntity() { super(); }
}
