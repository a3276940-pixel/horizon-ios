package net.minecraft.client.renderer.entity.state;

import net.minecraft.core.Direction;

/** FACADE PaintingRenderState: painting render state. */
public class PaintingRenderState extends EntityRenderState {
    public Direction direction = Direction.NORTH;
    public int width = 1;
    public int height = 1;
    public int variantId = -1;
}
