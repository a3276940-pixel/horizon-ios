package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE EndCrystalRenderer: minimal end crystal renderer. */
public class EndCrystalRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public EndCrystalRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
