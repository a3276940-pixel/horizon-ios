package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE FallingBlockRenderer: minimal falling block renderer. */
public class FallingBlockRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public FallingBlockRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
