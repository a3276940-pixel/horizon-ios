package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE BarrelBlockEntity: 27 slots from the snapshot's container payload. */
public class BarrelBlockEntity extends RandomizableContainerBlockEntity {
    public BarrelBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected BarrelBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected BarrelBlockEntity() { super(); }
    @Override public int getContainerSize() { return this.horizonItems.isEmpty() ? 27 : this.horizonItems.size(); }
}
