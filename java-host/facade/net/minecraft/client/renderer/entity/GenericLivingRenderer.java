package net.minecraft.client.renderer.entity;

import net.minecraft.client.model.HumanoidModel;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.renderer.entity.state.LivingEntityRenderState;
import net.minecraft.world.entity.LivingEntity;

/** FACADE GenericLivingRenderer: fallback renderer for living entities without a dedicated renderer. */
public class GenericLivingRenderer
        extends LivingEntityRenderer<LivingEntity, LivingEntityRenderState, HumanoidModel<LivingEntityRenderState>> {
    public GenericLivingRenderer(EntityRendererProvider.Context context) {
        super(context, new HumanoidModel<>(new ModelPart()), 0.5F);
    }

    @Override
    public LivingEntityRenderState createRenderState() {
        return new LivingEntityRenderState();
    }
}
