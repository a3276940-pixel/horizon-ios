package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE BoatRenderer: minimal boat/raft renderer. */
public class BoatRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public BoatRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    public BoatRenderer(EntityRendererProvider.Context context, boolean chest) {
        this(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
