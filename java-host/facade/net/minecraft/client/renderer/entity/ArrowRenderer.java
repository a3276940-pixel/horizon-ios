package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE ArrowRenderer: generic arrow renderer fallback. */
public class ArrowRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public ArrowRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
