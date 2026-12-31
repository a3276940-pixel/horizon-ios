package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE DispenserBlockEntity: 9 slots from the snapshot's container payload. */
public class DispenserBlockEntity extends RandomizableContainerBlockEntity {
    public DispenserBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected DispenserBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected DispenserBlockEntity() { super(); }
    @Override public int getContainerSize() { return this.horizonItems.isEmpty() ? 9 : this.horizonItems.size(); }
}
