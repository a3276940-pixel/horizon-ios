package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE ShelfBlockEntity: three displayed stacks from the snapshot's container payload. */
public class ShelfBlockEntity extends BaseContainerBlockEntity {
    public ShelfBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected ShelfBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected ShelfBlockEntity() { super(); }

    @Override public int getContainerSize() {
        return this.horizonItems.isEmpty() ? 3 : this.horizonItems.size();
    }
}
