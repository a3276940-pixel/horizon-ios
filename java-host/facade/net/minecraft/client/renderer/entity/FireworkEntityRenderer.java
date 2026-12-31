package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE FireworkEntityRenderer: minimal firework rocket renderer. */
public class FireworkEntityRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public FireworkEntityRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
