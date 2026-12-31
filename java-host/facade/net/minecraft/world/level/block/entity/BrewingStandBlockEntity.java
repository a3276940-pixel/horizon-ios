package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE BrewingStandBlockEntity: 5 slots (bottles, ingredient, fuel) from the snapshot payload. */
public class BrewingStandBlockEntity extends BaseContainerBlockEntity {
    public BrewingStandBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    public BrewingStandBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected BrewingStandBlockEntity() { super(); }

    @Override public int getContainerSize() {
        return this.horizonItems.isEmpty() ? 5 : this.horizonItems.size();
    }
    public int[] getSlotsForFace(net.minecraft.core.Direction side) { return new int[]{0, 1, 2, 3, 4}; }
}
