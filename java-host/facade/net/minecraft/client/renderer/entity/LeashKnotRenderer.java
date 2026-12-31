package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE LeashKnotRenderer: minimal leash knot renderer. */
public class LeashKnotRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public LeashKnotRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
