package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE HangingSignBlockEntity: a sign block entity with hanging-sign line metrics. */
public class HangingSignBlockEntity extends SignBlockEntity {
    public HangingSignBlockEntity(BlockPos pos, BlockState state) { super(pos, state); }
    public HangingSignBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected HangingSignBlockEntity() { super(); }

    @Override public int getTextLineHeight() { return 9; }
    @Override public int getMaxTextLineWidth() { return 60; }
}
