package net.minecraft.client.renderer.entity;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.math.Axis;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.entity.state.ItemClusterRenderState;
import net.minecraft.client.renderer.entity.state.ItemEntityRenderState;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.item.ItemEntity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.phys.AABB;

/**
 * FACADE ItemEntityRenderer: keeps the exact 1.21.5 method shapes TweakerMore's
 * preciseItemEntityModel mixin targets (render/translate/Axis.rotation/renderMultipleFromCount/
 * extractRenderState and ItemClusterRenderState.count).
 */
public class ItemEntityRenderer extends EntityRenderer<ItemEntity, ItemEntityRenderState> {
    public ItemEntityRenderer(EntityRendererProvider.Context context) {
        super(context);
    }

    @Override
    public ItemEntityRenderState createRenderState() {
        return new ItemEntityRenderState();
    }

    @Override
    public void extractRenderState(ItemEntity entity, ItemEntityRenderState state, float partialTick) {
        super.extractRenderState(entity, state, partialTick);
        try {
            if (entity != null && state != null) {
                ItemStack stack = entity.getItem();
                state.count = stack != null ? stack.getCount() : 0;
                state.item = null;
                state.seed = entity.getId();
                state.bobOffset = 0.0F;
            }
        } catch (Throwable ignored) {
            // keep the base state
        }
    }

    @Override
    public void render(ItemEntityRenderState state, PoseStack poseStack, MultiBufferSource bufferSource, int packedLight) {
        if (state == null) return;
        poseStack.pushPose();
        try {
            poseStack.translate(0.0F, state.bobOffset, 0.0F);
            poseStack.mulPose(Axis.YP.rotation(state.ageInTicks * 0.05F));
            renderMultipleFromCount(poseStack, bufferSource, packedLight, state,
                RandomSource.create(state.seed), (AABB) null);
        } catch (Throwable ignored) {
            // keep the render pass alive
        } finally {
            poseStack.popPose();
        }
        super.render(state, poseStack, bufferSource, packedLight);
    }

    /** TweakerMore's preciseItemEntityModel reads ItemClusterRenderState.count inside this method. */
    public static void renderMultipleFromCount(PoseStack poseStack, MultiBufferSource bufferSource, int packedLight,
                                               ItemClusterRenderState state, RandomSource random, AABB box) {
        if (state == null) return;
        int count = state.count;
        if (count <= 0) return;
        // Horizon draws real item entities natively; schematic items use EntityRenderer's box.
    }
}
