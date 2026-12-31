package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE ShulkerBoxBlockEntity: 27 slots from the snapshot's container payload. */
public class ShulkerBoxBlockEntity extends RandomizableContainerBlockEntity {
    public static final int COLUMNS = 9;
    public static final int ROWS = 3;
    public static final int CONTAINER_SIZE = 27;

    public ShulkerBoxBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected ShulkerBoxBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected ShulkerBoxBlockEntity() { super(); }

    @Override public int getContainerSize() {
        return this.horizonItems.isEmpty() ? CONTAINER_SIZE : this.horizonItems.size();
    }
    public float getProgress(float partialTick) { return 0.0F; }
    public net.minecraft.world.item.DyeColor getColor() { return null; }
}
