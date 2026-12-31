package dev.horizon.facade;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;

/** Concrete facade block entity for kinds without a hand-written facade subclass. */
public class WorldBlockEntity extends BlockEntity {
    public WorldBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
}
