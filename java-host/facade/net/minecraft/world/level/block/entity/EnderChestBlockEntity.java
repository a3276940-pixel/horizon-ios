package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE EnderChestBlockEntity: the block entity exists in the snapshot with no carried item data. */
public class EnderChestBlockEntity extends BlockEntity implements LidBlockEntity {
    public EnderChestBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected EnderChestBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected EnderChestBlockEntity() { super(); }
    @Override public float getOpenNess(float partialTick) { return 0.0F; }
}
