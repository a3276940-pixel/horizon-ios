package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE ThrownTridentRenderer: minimal trident renderer. */
public class ThrownTridentRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public ThrownTridentRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
