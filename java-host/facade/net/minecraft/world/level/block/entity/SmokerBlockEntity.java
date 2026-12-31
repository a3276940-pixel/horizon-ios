package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE SmokerBlockEntity: a furnace block entity. */
public class SmokerBlockEntity extends AbstractFurnaceBlockEntity {
    public SmokerBlockEntity(BlockPos pos, BlockState state) { this(null, pos, state); }
    public SmokerBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected SmokerBlockEntity() { super(); }
}
