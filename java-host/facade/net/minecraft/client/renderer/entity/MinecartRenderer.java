package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE MinecartRenderer: minimal minecart renderer. */
public class MinecartRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public MinecartRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
