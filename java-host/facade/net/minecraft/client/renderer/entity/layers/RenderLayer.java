package net.minecraft.client.renderer.entity.layers;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.model.EntityModel;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.entity.RenderLayerParent;
import net.minecraft.client.renderer.entity.state.EntityRenderState;

/** FACADE RenderLayer: minimal layer base class attached to a LivingEntityRenderer. */
public abstract class RenderLayer<S extends EntityRenderState, M extends EntityModel<? super S>> {
    protected final RenderLayerParent<S, M> renderer;

    protected RenderLayer(RenderLayerParent<S, M> renderer) {
        this.renderer = renderer;
    }

    public abstract void render(PoseStack poseStack, MultiBufferSource bufferSource, int packedLight,
                                S state, float limbSwing, float limbSwingAmount);
}
