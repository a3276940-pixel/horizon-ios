package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE SkullBlockEntity: the block entity exists; its profile is not carried by the snapshot. */
public class SkullBlockEntity extends BlockEntity {
    public SkullBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected SkullBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected SkullBlockEntity() { super(); }
    public net.minecraft.world.item.component.ResolvableProfile getOwnerProfile() { return null; }
    public net.minecraft.resources.ResourceLocation getNoteBlockSound() { return null; }
    public float getAnimation(float partialTick) { return 0.0F; }
}
