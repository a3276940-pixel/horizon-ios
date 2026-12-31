package net.minecraft.client.renderer.entity;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.model.EntityModel;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.RenderType;
import net.minecraft.client.renderer.entity.layers.RenderLayer;
import net.minecraft.client.renderer.entity.state.LivingEntityRenderState;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.phys.AABB;
import com.mojang.math.Axis;

/**
 * FACADE LivingEntityRenderer: living-entity renderer base. setupRotations keeps the vanilla
 * death-tilt branch with Mth.sqrt at the exact call site TweakerMore's disableEntityDeathTilting
 * mixin modifies.
 */
public class LivingEntityRenderer<T extends LivingEntity, S extends LivingEntityRenderState, M extends EntityModel<? super S>>
        extends EntityRenderer<T, S> implements RenderLayerParent<S, M> {
    protected final M model;
    protected final List<RenderLayer<S, M>> layers = new ArrayList<>();

    public LivingEntityRenderer(EntityRendererProvider.Context context, M model, float shadowRadius) {
        super(context);
        this.model = model;
        this.shadowRadius = shadowRadius;
    }

    @Override
    public M getModel() {
        return this.model;
    }

    @Override
    protected ResourceLocation getTextureLocation(S state) {
        return ResourceLocation.withDefaultNamespace("textures/entity/zombie/zombie.png");
    }

    protected RenderType getRenderType(S state) {
        return RenderType.entityCutoutNoCull(this.getTextureLocation(state));
    }

    protected RenderType getRenderType(S state, boolean isBodyVisible, boolean isTranslucent, boolean isOutline) {
        return this.getRenderType(state);
    }

    @Override
    public void render(S state, PoseStack poseStack, MultiBufferSource bufferSource, int packedLight) {
        if (state == null) return;
        poseStack.pushPose();
        try {
            this.setupRotations(state, poseStack, state.bodyRot, 0.0F);
            this.scale(state, poseStack);
            if (this.model != null) {
                this.model.setupAnim(state);
            }
            if (this.shouldRenderLayers()) {
                for (RenderLayer<S, M> layer : this.layers) {
                    if (layer == null) continue;
                    try {
                        layer.render(poseStack, bufferSource, packedLight, state, state.walkAnimationPos, 0.0F);
                    } catch (Throwable ignored) {
                        // a mod layer must not abort the entity render pass
                    }
                }
            }
        } catch (Throwable ignored) {
            // keep the render pass alive
        } finally {
            poseStack.popPose();
        }
        super.render(state, poseStack, bufferSource, packedLight);
    }

    /**
     * TweakerMore's disableEntityDeathTilting mixin modifies the Mth.sqrt(F)F call in this method
     * (ordinal 0), so the vanilla death-tilt branch must stay verbatim.
     */
    protected void setupRotations(S state, PoseStack poseStack, float bodyRot, float partialTick) {
        if (state == null || poseStack == null) return;
        if (state.deathTime > 0.0F) {
            float f = (state.deathTime - 1.0F) / 20.0F * 1.6F;
            f = Mth.sqrt(f);
            if (f > 1.0F) f = 1.0F;
            poseStack.mulPose(Axis.ZP.rotationDegrees(f * this.getFlipDegrees()));
        } else if (state.isUpsideDown && state.isBaby) {
            poseStack.translate(0.0F, 0.5F, 0.0F);
            poseStack.mulPose(Axis.ZP.rotationDegrees(-90.0F));
            poseStack.translate(0.0F, -0.5F, 0.0F);
        }
        if (state.bodyRot != 0.0F) {
            poseStack.mulPose(Axis.YP.rotationDegrees(-bodyRot));
        }
    }

    protected float getFlipDegrees() {
        return 90.0F;
    }

    protected float getWhiteOverlayProgress(S state) {
        return 0.0F;
    }

    protected void scale(S state, PoseStack poseStack) {
        if (state != null && poseStack != null && state.scale != 1.0F) {
            poseStack.scale(state.scale, state.scale, state.scale);
        }
    }

    protected int getOverlayCoords(S state, float whiteOverlayProgress) {
        return 0;
    }

    protected boolean isBodyVisible(S state) {
        return state == null || !state.isInvisible;
    }

    protected boolean isShaking(S state) {
        return state != null && state.isFullyFrozen;
    }

    protected boolean isEntityUpsideDown(T entity) {
        return false;
    }

    protected boolean shouldRenderLayers() {
        return true;
    }

    protected int getModelTint(S state) {
        return -1;
    }

    @Override
    protected boolean shouldShowName(S state) {
        return super.shouldShowName(state);
    }

    public boolean shouldRenderLayers(S state) {
        return this.shouldRenderLayers();
    }

    public int getModelTintColor(S state) {
        return this.getModelTint(state);
    }

    @Override
    public AABB getBoundingBoxForCulling(T entity) {
        return super.getBoundingBoxForCulling(entity);
    }

    @Override
    public void extractRenderState(T entity, S state, float partialTick) {
        super.extractRenderState(entity, state, partialTick);
        if (entity == null || state == null) return;
        try {
            if (entity instanceof LivingEntity living) {
                state.bodyRot = living.yBodyRot;
                state.yRot = living.getYRot();
                state.xRot = living.getXRot();
                state.deathTime = living.isDeadOrDying() ? 20.0F : 0.0F;
                state.isBaby = living.isBaby();
                state.ageScale = living.isBaby() ? 0.5F : 1.0F;
                state.isFullyFrozen = living.getTicksFrozen() > 0;
                state.isUpsideDown = this.isEntityUpsideDown(entity);
                state.customName = living.getCustomName();
                state.pose = living.getPose();
                state.isInvisibleToPlayer = living.isInvisible();
                state.appearsGlowing = living.isCurrentlyGlowing();
            }
        } catch (Throwable ignored) {
            // keep the common entity state
        }
    }
}
