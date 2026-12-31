package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE ExperienceOrbRenderer: minimal experience orb renderer. */
public class ExperienceOrbRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public ExperienceOrbRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
