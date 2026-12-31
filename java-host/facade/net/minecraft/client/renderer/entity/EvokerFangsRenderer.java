package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE EvokerFangsRenderer: minimal evoker fangs renderer. */
public class EvokerFangsRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public EvokerFangsRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
