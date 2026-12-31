package net.minecraft.client.renderer.entity;

import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;

/** FACADE ThrownItemRenderer: minimal thrown item renderer. */
public class ThrownItemRenderer extends EntityRenderer<Entity, EntityRenderState> {
    public ThrownItemRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    public ThrownItemRenderer(EntityRendererProvider.Context context, boolean fullBright) {
        this(context);
    }

    @Override
    public EntityRenderState createRenderState() {
        return new EntityRenderState();
    }
}
