package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE FishingHookRenderer: minimal fishing hook renderer. */
public class FishingHookRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public FishingHookRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
