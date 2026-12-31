package net.minecraft.client.renderer;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.Camera;
import net.minecraft.client.DeltaTracker;
import net.minecraft.client.Minecraft;
import net.minecraft.client.OptionInstance;
import net.minecraft.client.Options;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.server.packs.resources.ResourceManager;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntitySelector;
import net.minecraft.world.entity.projectile.ProjectileUtil;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.EntityHitResult;
import net.minecraft.world.phys.HitResult;
import net.minecraft.world.phys.Vec3;
import org.joml.Matrix4f;

/**
 * FACADE GameRenderer: owns the main Camera and a minimal perspective projection. Horizon updates the camera
 * from Minecraft.getCameraEntity() on tick; mods read getMainCamera/getProjectionMatrix/getDepthFar and hook
 * the vanilla render/pick/bobView methods below.
 */
public class GameRenderer {
    public static final float PROJECTION_Z_NEAR = 0.05F;
    public static final float GUI_Z_NEAR = 1000.0F;
    /** Enabled by default: the facade raycasts entities through ProjectileUtil; set -Dhorizon.facade.entityPick=false to opt out. */
    private static final boolean HORIZON_ENTITY_PICK = !"false".equalsIgnoreCase(System.getProperty("horizon.facade.entityPick", "true"));
    private final Minecraft minecraft;
    public final ItemInHandRenderer itemInHandRenderer;
    private final ResourceManager resourceManager;
    private final RenderBuffers renderBuffers;
    private final Camera mainCamera = new Camera();
    private float renderDistance = 12.0F * 16.0F;
    /** Far depth used as the near plane of Horizon's reversed zero-to-one projection. */
    private float horizonDepthFar = 12.0F * 16.0F * 4.0F;
    private float fovModifier = 70.0F;
    private float horizonTickDelta = 1.0F;
    /** Tweakeroo's freecam cancels the first-person hand render through renderItemInHand; this mirrors vanilla's renderHand. */
    private boolean renderHand = true;

    public GameRenderer(Minecraft minecraft, ItemInHandRenderer itemInHandRenderer, ResourceManager resourceManager, RenderBuffers renderBuffers) {
        this.minecraft = minecraft;
        this.itemInHandRenderer = itemInHandRenderer;
        this.resourceManager = resourceManager;
        this.renderBuffers = renderBuffers;
    }

    public GameRenderer(Minecraft minecraft) {
        this(minecraft, minecraft != null ? new ItemInHandRenderer(minecraft, null, null, null) : null, null, null);
    }

    public void tick() {
        Entity cameraEntity = this.minecraft != null ? this.minecraft.getCameraEntity() : null;
        if (cameraEntity != null) {
            float partialTick = this.minecraft.getDeltaTracker() != null
                ? this.minecraft.getDeltaTracker().getGameTimeDeltaPartialTick(false) : 1.0F;
            this.mainCamera.setup(this.minecraft.level, cameraEntity, false, false, partialTick);
        }
        this.mainCamera.tick();
        if (this.itemInHandRenderer != null) this.itemInHandRenderer.tick();
    }

    public Minecraft getMinecraft() { return this.minecraft; }
    public Camera getMainCamera() { return this.mainCamera; }
    public void setRenderHand(boolean hand) { this.renderHand = hand; }
    public boolean horizon$renderHand() { return this.renderHand; }
    public float getDepthFar() { return this.horizonDepthFar; }
    public ResourceManager getResourceManager() { return this.resourceManager; }
    public RenderBuffers getRenderBuffers() { return this.renderBuffers; }

    public float getFov(Camera camera, float partialTick) {
        return this.fovModifier;
    }

    /**
     * Vanilla's render entry point: TweakerMore's GameRendererMixin records RenderUtils.tickDelta at HEAD/TAIL
     * from the tickCounter argument. Horizon renders the world through Bridge.renderWorld, so the world-space
     * LevelRenderer hooks live there; GameRenderer.renderLevel still runs for the mods' camera/pick hooks.
     */
    public void render(DeltaTracker deltaTracker, boolean hasScreen) {
        if (deltaTracker != null) {
            this.horizonTickDelta = deltaTracker.getGameTimeDeltaPartialTick(false);
            if (this.minecraft != null && this.minecraft.level != null) {
                this.renderLevel(deltaTracker);
            }
        }
    }

    /**
     * Vanilla's per-frame GameRenderer state update: Tweakeroo's MixinGameRenderer injects at HEAD/RETURN,
     * after the pick call and Tweakeroo's MixinGameRenderer_ViewBob redirects the bobView call. Horizon's
     * world render is Bridge.renderWorld -> LevelRenderer.renderLevel, so this only keeps those call sites.
     */
    public void renderLevel(DeltaTracker deltaTracker) {
        float partialTick = deltaTracker != null ? deltaTracker.getGameTimeDeltaPartialTick(true) : 1.0F;
        this.pick(partialTick);
        this.bobView(new PoseStack(), partialTick);
    }

    /** Vanilla crosshair pick: Tweakeroo redirects the getCameraEntity call at this site. */
    public void pick(float partialTick) {
        if (this.minecraft == null) return;
        Entity entity = this.minecraft.getCameraEntity();
        if (entity == null) return;
        if (this.minecraft.level == null || this.minecraft.player == null) return;
        LocalPlayer player = this.minecraft.player;
        double blockRange = player.blockInteractionRange();
        double entityRange = 3.0;
        HitResult hitResult = this.pick(entity, blockRange, entityRange, partialTick);
        this.minecraft.hitResult = hitResult;
        this.minecraft.crosshairPickEntity = hitResult instanceof EntityHitResult entityHit ? entityHit.getEntity() : null;
    }

    /**
     * Vanilla entity pick: Tweakeroo's MixinGameRenderer and TweakerMore's clientEntityTargetingSelectAll
     * mixins wrap the ProjectileUtil.getEntityHitResult call at this site. The facade raycasts entities over
     * Horizon's snapshot (enabled by default; -Dhorizon.facade.entityPick=false turns it off).
     */
    public HitResult pick(Entity entity, double blockRange, double entityRange, float partialTick) {
        HitResult result = null;
        if (entity != null) {
            double range = Math.max(blockRange, entityRange);
            Vec3 eyePos = entity.getEyePosition(partialTick);
            Vec3 viewVector = entity.getViewVector(partialTick);
            Vec3 endPos = eyePos.add(viewVector.x * range, viewVector.y * range, viewVector.z * range);
            AABB box = entity.getBoundingBox().expandTowards(viewVector.scale(range)).inflate(1.0, 1.0, 1.0);
            double rangeSqr = range * range;
            if (HORIZON_ENTITY_PICK) {
                EntityHitResult entityHit = ProjectileUtil.getEntityHitResult(entity, eyePos, endPos, box, EntitySelector.CAN_BE_PICKED, rangeSqr);
                if (entityHit != null) result = entityHit;
            }
        }
        return result;
    }

    /**
     * Vanilla view bob: Tweakeroo's MixinGameRenderer_ViewBob redirects the renderLevel call site and calls
     * its shadowed bobView when enabled. Horizon's world render builds its own view matrix, so this is a
     * pose-stack-local no-op instead of moving the camera.
     */
    public void bobView(PoseStack poseStack, float partialTick) {
    }

    /** Vanilla hand render hook: Tweakeroo's MixinGameRenderer injects at HEAD (free camera) to cancel it. */
    public void renderItemInHand(Camera camera, float partialTick, Matrix4f projectionMatrix) {
    }

    /** Vanilla FOV computation: Tweakeroo realizes zoom at HEAD and rewrites the 70.0 constant; TweakerMore's
     * fovOverride injects at the Minecraft.options field. Horizon's supplied FOV wins when it is known. */
    public float getFov(Camera camera, float partialTick, boolean useFovSetting) {
        float f = 70.0F;
        Options options = this.minecraft != null ? this.minecraft.options : null;
        if (useFovSetting && options != null) {
            OptionInstance<Double> fov = options.fov();
            if (fov != null) {
                Double value = fov.get();
                if (value != null) f = value.floatValue();
            }
        }
        return this.fovModifier != 0.0F ? this.fovModifier : f;
    }

    public Matrix4f getProjectionMatrix(float partialTick) {
        float aspect = 16.0F / 9.0F;
        if (this.minecraft != null && this.minecraft.getWindow() != null
            && this.minecraft.getWindow().getWidth() > 0 && this.minecraft.getWindow().getHeight() > 0) {
            aspect = (float) this.minecraft.getWindow().getWidth() / (float) this.minecraft.getWindow().getHeight();
        }
        // Horizon uses reversed zero-to-one depth: depthFar is the near plane and PROJECTION_Z_NEAR the far plane.
        return new Matrix4f().setPerspective((float) Math.toRadians(this.fovModifier), aspect, this.getDepthFar(), PROJECTION_Z_NEAR, true);
    }

    /** Horizon world render hook: sets the vertical FOV (degrees) used by the projection matrix. */
    public void horizon$setFov(float fov) {
        if (fov > 0.0F && Float.isFinite(fov)) this.fovModifier = fov;
    }

    /** Horizon world render hook: sets the far depth (reversed-depth near plane) used by the projection matrix. */
    public void horizon$setDepthFar(float far) {
        if (far > 0.0F && Float.isFinite(far)) this.horizonDepthFar = far;
    }

    public float horizon$fov() { return this.fovModifier; }
}
