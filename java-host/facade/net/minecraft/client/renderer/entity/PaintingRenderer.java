package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.PaintingRenderState;
import net.minecraft.core.Direction;
import net.minecraft.world.entity.decoration.Painting;

/** FACADE PaintingRenderer: minimal painting renderer. */
public class PaintingRenderer extends EntityRenderer<Painting, PaintingRenderState> {
    public PaintingRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public PaintingRenderState createRenderState() {
        return new PaintingRenderState();
    }

    @Override
    public void extractRenderState(Painting entity, PaintingRenderState state, float partialTick) {
        super.extractRenderState(entity, state, partialTick);
        if (entity == null || state == null) return;
        try {
            Direction direction = entity.getDirection();
            state.direction = direction != null ? direction : Direction.NORTH;
        } catch (Throwable ignored) {
            // keep the base state
        }
    }
}
