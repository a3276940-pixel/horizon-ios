package net.minecraft.client.renderer.entity;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import dev.horizon.facade.HorizonWorld;
import java.util.HashMap;
import java.util.Map;
import net.minecraft.client.Camera;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.ItemInHandRenderer;
import net.minecraft.client.renderer.LightTexture;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.ShapeRenderer;
import net.minecraft.client.renderer.culling.Frustum;
import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.client.renderer.entity.state.HitboxesRenderState;
import net.minecraft.server.packs.resources.ResourceManager;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.Vec3;
import org.joml.Quaternionf;
import org.joml.Vector3f;

/**
 * FACADE EntityRenderDispatcher: real renderer dispatch over the EntityRenderers registry with a
 * non-null fallback for every entity type, the 1.21.5 render-state chain and the exact call sites
 * Tweakeroo/TweakerMore/Litematica mixins target.
 */
public class EntityRenderDispatcher {
    public Camera camera;
    private Level level;
    public Entity crosshairPickEntity;
    private final Map<EntityType<?>, EntityRenderer<?, ?>> renderers = new HashMap<>();
    private final Map<EntityType<?>, EntityRenderer<?, ?>> playerRenderers = new HashMap<>();
    private final Map<String, EntityRenderer<?, ?>> horizon$renderersById = new HashMap<>();
    private final Quaternionf cameraOrientation = new Quaternionf();
    private EntityRendererProvider.Context context;
    private EntityRenderer<?, ?> horizon$fallbackLiving;
    private EntityRenderer<?, ?> horizon$fallbackNoop;
    private boolean renderShadow = true;
    private boolean renderHitBoxes;

    public EntityRenderDispatcher() {}

    /** Vanilla per-frame state: stores the level/camera the renderer hooks and distance helpers read. */
    public void prepare(Level level, Camera camera, Entity entity) {
        this.level = level;
        this.camera = camera;
        if (camera != null) {
            try {
                Quaternionf rotation = camera.rotation();
                if (rotation != null) this.cameraOrientation.set(rotation);
            } catch (Throwable ignored) {
                // keep the previous orientation
            }
        }
        Minecraft mc = Minecraft.getInstance();
        this.crosshairPickEntity = mc != null ? mc.crosshairPickEntity : null;
        this.ensureRenderers();
    }

    public void setLevel(Level level) {
        this.level = level;
    }

    public <E extends Entity> int getPackedLightCoords(E entity, float partialTick) {
        if (entity == null) return LightTexture.FULL_BRIGHT;
        try {
            if (!HorizonWorld.hasSnapshot()) return LightTexture.FULL_BRIGHT;
            int x = (int) Math.floor(entity.getX());
            int y = (int) Math.floor(entity.getY() + Math.max(0.5, entity.getEyeHeight()));
            int z = (int) Math.floor(entity.getZ());
            int raw = HorizonWorld.getPackedLight(x, y, z);
            int block = raw & 15;
            int sky = (raw >> 4) & 15;
            return LightTexture.pack(block, sky);
        } catch (Throwable ignored) {
            return LightTexture.FULL_BRIGHT;
        }
    }

    public ItemInHandRenderer getItemInHandRenderer() {
        Minecraft mc = Minecraft.getInstance();
        return mc != null && mc.gameRenderer != null ? mc.gameRenderer.itemInHandRenderer : null;
    }

    public Quaternionf cameraOrientation() {
        return this.cameraOrientation;
    }

    public double distanceToSqr(Entity entity) {
        if (entity == null) return 0.0;
        return this.distanceToSqr(entity.getX(), entity.getY(), entity.getZ());
    }

    public double distanceToSqr(double x, double y, double z) {
        if (this.camera == null || this.camera.getPosition() == null) return 0.0;
        Vec3 pos = this.camera.getPosition();
        double dx = x - pos.x;
        double dy = y - pos.y;
        double dz = z - pos.z;
        return dx * dx + dy * dy + dz * dz;
    }

    public void setRenderShadow(boolean renderShadow) {
        this.renderShadow = renderShadow;
    }

    public boolean shouldRenderShadow() {
        return this.renderShadow;
    }

    public void setRenderHitBoxes(boolean renderHitBoxes) {
        this.renderHitBoxes = renderHitBoxes;
    }

    public boolean shouldRenderHitBoxes() {
        return this.renderHitBoxes;
    }

    public void onResourceManagerReload(ResourceManager resourceManager) {
        // renderers hold no reloadable state in the facade
    }

    private EntityRendererProvider.Context horizon$createContext() {
        Minecraft mc = Minecraft.getInstance();
        return new EntityRendererProvider.Context(this, null,
            mc != null ? mc.getBlockRenderer() : null,
            mc != null && mc.gameRenderer != null ? mc.gameRenderer.itemInHandRenderer : null,
            null,
            mc != null ? mc.getTextureManager() : null,
            mc != null ? mc.getModelManager() : null,
            mc != null ? mc.font : null,
            null,
            mc != null ? mc.getBlockEntityRenderDispatcher() : null);
    }

    private synchronized void ensureRenderers() {
        if (this.context != null) return;
        try {
            EntityRendererProvider.Context ctx = this.horizon$createContext();
            this.context = ctx;
            this.horizon$fallbackLiving = new GenericLivingRenderer(ctx);
            this.horizon$fallbackNoop = new NoopRenderer(ctx);
            Map<EntityType<?>, EntityRenderer<?, ?>> created = EntityRenderers.createEntityRenderers(ctx);
            this.renderers.putAll(created);
            Map<EntityType<?>, EntityRenderer<?, ?>> players = EntityRenderers.createPlayerRenderers(ctx);
            this.playerRenderers.putAll(players);
            for (Map.Entry<EntityType<?>, EntityRenderer<?, ?>> entry : created.entrySet()) {
                EntityType<?> type = entry.getKey();
                if (type == null) continue;
                String id = type.horizon$id();
                if (id != null) this.horizon$renderersById.put(id, entry.getValue());
            }
            for (Map.Entry<EntityType<?>, EntityRenderer<?, ?>> entry : players.entrySet()) {
                EntityType<?> type = entry.getKey();
                if (type == null) continue;
                String id = type.horizon$id();
                if (id != null) this.horizon$renderersById.put(id, entry.getValue());
            }
        } catch (Throwable ignored) {
            // keep the fallback renderers available even if registry creation failed
        }
    }

    private EntityRenderer<?, ?> horizon$fallbackFor(Entity entity) {
        EntityRenderer<?, ?> fallback = entity instanceof LivingEntity ? this.horizon$fallbackLiving : this.horizon$fallbackNoop;
        if (fallback == null) {
            EntityRendererProvider.Context ctx = this.context != null ? this.context : this.horizon$createContext();
            this.context = ctx;
            fallback = entity instanceof LivingEntity ? new GenericLivingRenderer(ctx) : new NoopRenderer(ctx);
            if (entity instanceof LivingEntity) this.horizon$fallbackLiving = fallback;
            else this.horizon$fallbackNoop = fallback;
        }
        return fallback;
    }

    private EntityRenderer<?, ?> horizon$resolve(Entity entity) {
        if (entity == null) return null;
        this.ensureRenderers();
        EntityType<?> type = entity.getType();
        EntityRenderer<?, ?> renderer = type != null ? this.renderers.get(type) : null;
        if (renderer == null && entity instanceof Player && type != null) {
            renderer = this.playerRenderers.get(type);
        }
        if (renderer == null && type != null) {
            String id = type.horizon$id();
            if (id != null) renderer = this.horizon$renderersById.get(id);
            if (renderer == null) {
                renderer = this.horizon$fallbackFor(entity);
                if (id != null) this.horizon$renderersById.put(id, renderer);
                this.renderers.put(type, renderer);
            }
        }
        if (renderer instanceof NoopRenderer && entity instanceof LivingEntity) {
            renderer = this.horizon$fallbackFor(entity);
            if (type != null) {
                this.renderers.put(type, renderer);
                String id = type.horizon$id();
                if (id != null) this.horizon$renderersById.put(id, renderer);
            }
        }
        if (renderer == null) renderer = this.horizon$fallbackFor(entity);
        return renderer;
    }

    @SuppressWarnings("unchecked")
    public <T extends Entity> EntityRenderer<? super T, ?> getRenderer(T entity) {
        return (EntityRenderer<? super T, ?>) this.horizon$resolve(entity);
    }

    public EntityRenderer<?, ?> getRenderer(EntityRenderState state) {
        this.ensureRenderers();
        EntityRenderer<?, ?> renderer = null;
        if (state != null && state.entityType != null) {
            renderer = this.renderers.get(state.entityType);
            if (renderer == null) renderer = this.playerRenderers.get(state.entityType);
        }
        if (renderer == null) renderer = this.horizon$fallbackNoop;
        if (renderer == null) {
            EntityRendererProvider.Context ctx = this.context != null ? this.context : this.horizon$createContext();
            this.context = ctx;
            renderer = new NoopRenderer(ctx);
            this.horizon$fallbackNoop = renderer;
        }
        return renderer;
    }

    @SuppressWarnings("rawtypes")
    public <E extends Entity> void render(E entity, double x, double y, double z, float partialTick, PoseStack poseStack, MultiBufferSource bufferSource, int packedLight) {
        if (entity == null) return;
        EntityRenderer renderer = this.getRenderer(entity);
        if (renderer != null) {
            this.render(entity, x, y, z, partialTick, poseStack, bufferSource, packedLight, renderer);
        }
    }

    /** TweakerMore's disableEntityModelRendering wraps the EntityRenderState render call inside this method. */
    @SuppressWarnings({"rawtypes", "unchecked"})
    public <E extends Entity> void render(E entity, double x, double y, double z, float partialTick, PoseStack poseStack, MultiBufferSource bufferSource, int packedLight, EntityRenderer renderer) {
        if (entity == null || renderer == null) return;
        EntityRenderState state = null;
        try {
            state = renderer.createRenderState(entity, partialTick);
        } catch (Throwable ignored) {
            // a broken renderer must not abort the entity pass; fall through to the state render hook
        }
        this.render(state, x, y, z, poseStack, bufferSource, packedLight, renderer);
    }

    @SuppressWarnings("rawtypes")
    public <S extends EntityRenderState> void render(S state, double x, double y, double z, PoseStack poseStack, MultiBufferSource bufferSource, int packedLight) {
        if (state == null) return;
        EntityRenderer renderer = this.getRenderer(state);
        if (renderer != null) {
            this.render(state, x, y, z, poseStack, bufferSource, packedLight, renderer);
        }
    }

    @SuppressWarnings("rawtypes")
    public void render(EntityRenderState state, double x, double y, double z, PoseStack poseStack, MultiBufferSource bufferSource, int packedLight, EntityRenderer renderer) {
        if (state == null || renderer == null || poseStack == null) return;
        poseStack.pushPose();
        try {
            poseStack.translate(x, y, z);
            renderer.render(state, poseStack, bufferSource, packedLight);
        } catch (Throwable ignored) {
            // one entity renderer or mod hook must not abort the world pass
        } finally {
            poseStack.popPose();
        }
    }

    /** TweakerMore wraps ShapeRenderer.renderVector and modifies the Vec3.scale argument here. */
    private static void renderHitboxesAndViewVector(PoseStack poseStack, HitboxesRenderState hitboxes, VertexConsumer vertexConsumer, float partialTick) {
        if (hitboxes == null || vertexConsumer == null) return;
        Vec3 viewVector = Vec3.ZERO.scale(1.0);
        ShapeRenderer.renderVector(poseStack, vertexConsumer, new Vector3f(), viewVector, 0xFFFFFFFF);
    }

    /** Tweakeroo's MixinEntityRenderDispatcher injects at HEAD. */
    public <E extends Entity> boolean shouldRender(E entity, Frustum frustum, double x, double y, double z) {
        if (entity == null) return false;
        try {
            if (!entity.shouldRender(x, y, z)) return false;
            EntityRenderer renderer = this.getRenderer(entity);
            if (renderer != null && !renderer.shouldRender(entity, frustum, x, y, z)) return false;
            return true;
        } catch (Throwable ignored) {
            return true;
        }
    }
}
