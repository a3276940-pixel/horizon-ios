package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE ChestBlockEntity: 27 slots from the snapshot's container payload. */
public class ChestBlockEntity extends RandomizableContainerBlockEntity implements LidBlockEntity {
    public ChestBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected ChestBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected ChestBlockEntity() { super(); }

    @Override public int getContainerSize() {
        return this.horizonItems.isEmpty() ? 27 : this.horizonItems.size();
    }
    @Override public float getOpenNess(float partialTick) { return 0.0F; }
}
