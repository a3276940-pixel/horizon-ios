package net.minecraft.client.renderer.entity.state;

import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.world.item.ItemStack;

/** FACADE ItemFrameRenderState: item frame / glow item frame render state. */
public class ItemFrameRenderState extends EntityRenderState {
    public ItemStack item = ItemStack.EMPTY;
    public int rotation;
    public boolean isGlow;
    public BlockPos pos = BlockPos.ZERO;
    public Direction direction = Direction.NORTH;
}
