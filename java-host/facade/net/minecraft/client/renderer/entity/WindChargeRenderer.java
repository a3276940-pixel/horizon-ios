package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE WindChargeRenderer: minimal wind charge renderer. */
public class WindChargeRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public WindChargeRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
