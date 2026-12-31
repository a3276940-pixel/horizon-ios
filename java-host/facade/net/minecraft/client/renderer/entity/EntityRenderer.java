package net.minecraft.client.renderer.entity;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.renderer.LightTexture;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.RenderType;
import net.minecraft.client.renderer.culling.Frustum;
import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.core.BlockPos;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.LightLayer;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import org.joml.Matrix4f;

/**
 * FACADE EntityRenderer: the render-state based entity renderer base (1.21.5 split).
 * Rendering itself is geometry-free: Horizon draws the real entity natively. For entities that
 * belong to a schematic/ghost level (not the client's main level) a simple cube is emitted so
 * schematic entities show up in the world draw list.
 */
public class EntityRenderer<T extends Entity, S extends EntityRenderState> {
    protected final EntityRenderDispatcher entityRenderDispatcher;
    protected final Font font;
    protected float shadowRadius;
    protected float shadowStrength = 1.0F;
    protected S reusedState;

    public EntityRenderer(EntityRendererProvider.Context context) {
        this.entityRenderDispatcher = context != null ? context.getEntityRenderDispatcher() : null;
        this.font = context != null ? context.getFont() : null;
    }

    public void render(S state, PoseStack poseStack, MultiBufferSource bufferSource, int packedLight) {
        if (state == null) return;
        if (state.horizon$schematic) {
            this.renderSchematicBox(state, poseStack, bufferSource);
        }
        if (this.shouldShowName(state) && state.nameTag != null) {
            try {
                this.renderNameTag(state, state.nameTag, poseStack, bufferSource, packedLight);
            } catch (Throwable ignored) {
                // a mod's name tag hook must not abort the entity render pass
            }
        }
    }

    /** Horizon: emits a simple world-space cube for schematic entities only. */
    protected void renderSchematicBox(S state, PoseStack poseStack, MultiBufferSource bufferSource) {
        if (state == null || poseStack == null || bufferSource == null) return;
        float width = Math.max(0.25F, state.boundingBoxWidth);
        float height = Math.max(0.25F, state.boundingBoxHeight);
        renderBox(poseStack, bufferSource, -width / 2.0F, 0.0F, -width / 2.0F,
            width / 2.0F, height, width / 2.0F, 0x80FFAA33);
    }

    public static void renderBox(PoseStack poseStack, MultiBufferSource bufferSource,
                                 float x0, float y0, float z0, float x1, float y1, float z1, int argb) {
        if (poseStack == null || bufferSource == null) return;
        try {
            VertexConsumer consumer = bufferSource.getBuffer(RenderType.debugFilledBox());
            if (consumer == null) return;
            Matrix4f matrix = poseStack.last().pose();
            int r = (argb >> 16) & 255;
            int g = (argb >> 8) & 255;
            int b = argb & 255;
            int a = (argb >>> 24) & 255;
            // down, up, north, south, west, east
            quad(consumer, matrix, r, g, b, a, x0, y0, z1, x1, y0, z1, x1, y0, z0, x0, y0, z0);
            quad(consumer, matrix, r, g, b, a, x0, y1, z0, x1, y1, z0, x1, y1, z1, x0, y1, z1);
            quad(consumer, matrix, r, g, b, a, x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0);
            quad(consumer, matrix, r, g, b, a, x1, y0, z1, x0, y0, z1, x0, y1, z1, x1, y1, z1);
            quad(consumer, matrix, r, g, b, a, x0, y0, z1, x0, y0, z0, x0, y1, z0, x0, y1, z1);
            quad(consumer, matrix, r, g, b, a, x1, y0, z0, x1, y0, z1, x1, y1, z1, x1, y1, z0);
        } catch (Throwable ignored) {
            // schematic helper geometry must never break the render pass
        }
    }

    private static void quad(VertexConsumer consumer, Matrix4f matrix, int r, int g, int b, int a,
                             float x0, float y0, float z0, float x1, float y1, float z1,
                             float x2, float y2, float z2, float x3, float y3, float z3) {
        consumer.addVertex(matrix, x0, y0, z0).setColor(r, g, b, a);
        consumer.addVertex(matrix, x1, y1, z1).setColor(r, g, b, a);
        consumer.addVertex(matrix, x2, y2, z2).setColor(r, g, b, a);
        consumer.addVertex(matrix, x3, y3, z3).setColor(r, g, b, a);
    }

    public boolean shouldRender(T entity, Frustum frustum, double x, double y, double z) {
        if (entity == null) return false;
        try {
            if (!entity.shouldRender(x, y, z)) return false;
            if (this.affectedByCulling(entity)) {
                if (frustum == null) return true;
                AABB box = this.getBoundingBoxForCulling(entity);
                if (box == null) return true;
                if (box.maxX - box.minX < 1.0E-4 && box.maxY - box.minY < 1.0E-4
                        && box.maxZ - box.minZ < 1.0E-4) {
                    box = box.inflate(0.25);
                }
                return frustum.isVisible(box.inflate(0.5));
            }
            return true;
        } catch (Throwable ignored) {
            return true;
        }
    }

    public AABB getBoundingBoxForCulling(T entity) {
        return entity != null ? entity.getBoundingBox() : null;
    }

    protected boolean affectedByCulling(T entity) {
        return true;
    }

    public Vec3 getRenderOffset(S state) {
        return Vec3.ZERO;
    }

    protected boolean shouldShowName(S state) {
        return state != null && state.nameTag != null;
    }

    protected boolean shouldShowName(T entity, double distanceToCameraSq) {
        return entity != null && entity.getCustomName() != null && entity.isCustomNameVisible();
    }

    public Component getNameTag(T entity) {
        return entity != null ? entity.getCustomName() : null;
    }

    public Font getFont() {
        if (this.font != null) return this.font;
        Minecraft mc = Minecraft.getInstance();
        return mc != null ? mc.font : null;
    }

    public float getShadowRadius(S state) {
        return this.shadowRadius;
    }

    public float getShadowStrength(S state) {
        return this.shadowStrength;
    }

    /** TweakerMore's nameTagRenderStrategy injects at HEAD (cancellable) of this method. */
    protected void renderNameTag(S state, Component component, PoseStack poseStack,
                                 MultiBufferSource bufferSource, int packedLight) {
        // Horizon renders real name tags natively; schematic name tags stay empty here.
    }

    @SuppressWarnings("unchecked")
    public S createRenderState() {
        return (S) new EntityRenderState();
    }

    public S createRenderState(T entity, float partialTick) {
        S state = this.createRenderState();
        if (state != null) this.extractRenderState(entity, state, partialTick);
        return state;
    }

    public void extractRenderState(T entity, S state, float partialTick) {
        if (entity == null || state == null) return;
        Vec3 pos = entity.getPosition(partialTick);
        state.entityType = entity.getType();
        state.x = pos.x;
        state.y = pos.y;
        state.z = pos.z;
        state.ageInTicks = (float) entity.tickCount + partialTick;
        state.boundingBoxWidth = entity.getBbWidth();
        state.boundingBoxHeight = entity.getBbHeight();
        state.eyeHeight = entity.getEyeHeight();
        state.distanceToCameraSq = this.entityRenderDispatcher != null
            ? this.entityRenderDispatcher.distanceToSqr(entity) : 0.0;
        state.isInvisible = entity.isInvisible();
        state.displayFireAnimation = entity.getRemainingFireTicks() > 0 && !entity.isInvisible();
        state.nameTag = entity.getCustomName();
        state.nameTagAttachment = new Vec3(0.0, (double) entity.getBbHeight() + 0.5, 0.0);
        Minecraft mc = Minecraft.getInstance();
        Level entityLevel = entity.level();
        Level clientLevel = mc != null ? mc.level : null;
        state.horizon$schematic = entityLevel != null && entityLevel != clientLevel;
    }

    public int getPackedLightCoords(T entity, float partialTick) {
        if (this.entityRenderDispatcher != null) {
            return this.entityRenderDispatcher.getPackedLightCoords(entity, partialTick);
        }
        return LightTexture.FULL_BRIGHT;
    }

    protected int getSkyLightLevel(T entity, BlockPos pos) {
        if (entity == null || entity.level() == null || pos == null) return 0;
        try {
            return entity.level().getBrightness(LightLayer.SKY, pos);
        } catch (Throwable ignored) {
            return 0;
        }
    }

    protected int getBlockLightLevel(T entity, BlockPos pos) {
        if (entity == null || entity.level() == null || pos == null) return 0;
        try {
            return entity.level().getBrightness(LightLayer.BLOCK, pos);
        } catch (Throwable ignored) {
            return 0;
        }
    }

    protected ResourceLocation getTextureLocation(S state) {
        return ResourceLocation.withDefaultNamespace("textures/entity/zombie/zombie.png");
    }
}
