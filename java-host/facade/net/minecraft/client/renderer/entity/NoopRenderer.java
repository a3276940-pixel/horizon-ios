package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE NoopRenderer: fallback renderer that only runs the entity render hooks. */
public class NoopRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public NoopRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
