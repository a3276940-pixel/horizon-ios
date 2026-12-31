package net.minecraft.client.renderer;

import com.mojang.blaze3d.framegraph.FrameGraphBuilder;
import com.mojang.blaze3d.resource.GraphicsResourceAllocator;
import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Camera;
import net.minecraft.client.DeltaTracker;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.particle.Particle;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.renderer.block.ModelBlockRenderer;
import net.minecraft.client.renderer.blockentity.BlockEntityRenderDispatcher;
import net.minecraft.client.renderer.chunk.SectionRenderDispatcher;
import net.minecraft.client.renderer.culling.Frustum;
import net.minecraft.client.renderer.entity.EntityRenderDispatcher;
import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.core.particles.ParticleOptions;
import net.minecraft.util.profiling.InactiveProfiler;
import net.minecraft.util.profiling.ProfilerFiller;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.level.BlockAndTintGetter;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.Vec3;
import org.joml.Matrix4f;
import org.joml.Matrix4fStack;
import com.mojang.blaze3d.systems.RenderSystem;

/**
 * FACADE LevelRenderer (Yarn: WorldRenderer): the world-space render event target for MaLiLib/Litematica mixins.
 * renderLevel() creates the ProfilerFiller, Frustum and FrameGraphBuilder locals the mixins capture with
 * MixinExtras @Local and calls setupRender, addMainPass, addWeatherPass, addLateDebugPass, renderSectionLayer
 * (solid, cutoutMipped, cutout, translucent, tripwire), renderEntities, renderBlockEntities,
 * DebugRenderer.render and renderBlockOutline, then executes the frame graph passes added by the mods.
 */
public class LevelRenderer {
    public static final int SECTION_SIZE = 16;
    public static final int HALF_SECTION_SIZE = 8;
    public static final int NEARBY_SECTION_DISTANCE_IN_BLOCKS = 32;
    private static final int MINIMUM_TRANSPARENT_SORT_COUNT = 2;

    private final Minecraft minecraft;
    private final EntityRenderDispatcher entityRenderDispatcher;
    private final BlockEntityRenderDispatcher blockEntityRenderDispatcher;
    private final RenderBuffers renderBuffers;
    private ClientLevel level;
    private final LevelTargetBundle targets = new LevelTargetBundle();
    private ViewArea viewArea = new ViewArea();
    private SectionRenderDispatcher sectionRenderDispatcher;
    private int ticks;
    private int lastCameraSectionX;
    private int lastCameraSectionY;
    private int lastCameraSectionZ;
    private double prevCamX;
    private double prevCamY;
    private double prevCamZ;
    private boolean captureFrustum;
    private Frustum capturedFrustum;
    private Frustum horizon$renderFrustum;

    public LevelRenderer(Minecraft minecraft, EntityRenderDispatcher entityRenderDispatcher,
                         BlockEntityRenderDispatcher blockEntityRenderDispatcher, RenderBuffers renderBuffers) {
        this.minecraft = minecraft;
        this.entityRenderDispatcher = entityRenderDispatcher;
        this.blockEntityRenderDispatcher = blockEntityRenderDispatcher;
        this.renderBuffers = renderBuffers != null ? renderBuffers : new RenderBuffers(4);
    }

    public void setLevel(ClientLevel level) {
        this.level = level;
        if (level != null) this.allChanged();
    }

    public void allChanged() {
        this.capturedFrustum = null;
    }

    /** Tweakeroo's freecam marks the camera section dirty; the facade has no section graph. */
    public void setSectionDirty(int x, int y, int z) {
    }

    public void setSectionDirtyWithNeighbors(int x, int y, int z) {
        this.setSectionDirty(x, y, z);
    }

    public void tick() {
        ++this.ticks;
    }

    /**
     * Vanilla scene setup: Tweakeroo's MixinWorldRenderer injects at the prevCamX write and after
     * ViewArea.repositionCamera (free camera rebuild). The facade has no section graph to update; the
     * camera-section bookkeeping is kept so those hooks fire at the vanilla sites.
     */
    public void setupRender(Camera camera, Frustum frustum, boolean hasForcedFrustum, boolean spectator) {
        if (camera == null) return;
        Vec3 cameraPos = camera.getPosition();
        int sectionX = SectionPos.posToSectionCoord(cameraPos.x);
        int sectionY = SectionPos.posToSectionCoord(cameraPos.y);
        int sectionZ = SectionPos.posToSectionCoord(cameraPos.z);
        if (sectionX != this.lastCameraSectionX || sectionY != this.lastCameraSectionY || sectionZ != this.lastCameraSectionZ) {
            this.lastCameraSectionX = sectionX;
            this.lastCameraSectionY = sectionY;
            this.lastCameraSectionZ = sectionZ;
            if (this.viewArea != null) {
                this.viewArea.repositionCamera(SectionPos.of(cameraPos));
            }
        }
        double camX = Math.floor(cameraPos.x / 8.0);
        double camY = Math.floor(cameraPos.y / 8.0);
        double camZ = Math.floor(cameraPos.z / 8.0);
        if (camX != this.prevCamX || camY != this.prevCamY || camZ != this.prevCamZ) {
            // the facade has no SectionOcclusionGraph to invalidate here
        }
        this.prevCamX = camX;
        this.prevCamY = camY;
        this.prevCamZ = camZ;
    }

    /**
     * Vanilla entity visibility collection: Tweakeroo's MixinWorldRenderer redirects the fourth
     * Camera.getEntity() call (the local player check) at this site.
     */
    private boolean collectVisibleEntities(Camera camera, Frustum frustum, List<Entity> output) {
        boolean anyGlowing = false;
        if (camera == null || output == null) return false;
        Iterable<Entity> entities = this.minecraft != null && this.minecraft.level != null
            ? this.minecraft.level.entitiesForRendering() : List.<Entity>of();
        for (Entity entity : entities) {
            if (entity == null) continue;
            if (frustum != null && !frustum.isVisible(entity.getBoundingBox())) continue;
            if (entity == camera.getEntity() && !camera.isDetached()
                    && camera.getEntity() instanceof LivingEntity
                    && !((LivingEntity) camera.getEntity()).isSleeping()) {
                continue;
            }
            if (entity instanceof LocalPlayer && camera.getEntity() != entity) {
                continue;
            }
            output.add(entity);
        }
        return anyGlowing;
    }

    public void renderLevel(GraphicsResourceAllocator allocator, DeltaTracker deltaTracker, boolean renderBlockOutline,
                            Camera camera, GameRenderer gameRenderer, Matrix4f positionMatrix, Matrix4f projectionMatrix) {
        ProfilerFiller profiler = InactiveProfiler.INSTANCE;
        profiler.push("level");
        Vec3 cameraPos = camera != null ? camera.getPosition() : Vec3.ZERO;
        if (this.doesMobEffectBlockSky(camera)) {
            // Horizon's sky pass handles blindness/darkness; the facade has no sky pass of its own.
        }
        Frustum frustum = new Frustum(positionMatrix, projectionMatrix);
        frustum.prepare(cameraPos.x, cameraPos.y, cameraPos.z);
        this.horizon$renderFrustum = frustum;
        profiler.popPush("terrain_setup");
        this.setupRender(camera, frustum, false, false);
        profiler.popPush("compile_sections");
        FrameGraphBuilder frameGraphBuilder = new FrameGraphBuilder();
        FogParameters fogParameters = FogParameters.NO_FOG;
        float partialTick = deltaTracker != null ? deltaTracker.getGameTimeDeltaPartialTick(false) : 1.0F;
        this.addMainPass(frameGraphBuilder, frustum, camera, positionMatrix, projectionMatrix, fogParameters,
            renderBlockOutline, false, deltaTracker, profiler);
        this.addWeatherPass(frameGraphBuilder, cameraPos, partialTick, fogParameters);
        this.addLateDebugPass(frameGraphBuilder, cameraPos, fogParameters);
        profiler.push("main");
        Matrix4fStack modelViewStack = RenderSystem.getModelViewStack();
        modelViewStack.pushMatrix();
        try {
            double camX = cameraPos.x;
            double camY = cameraPos.y;
            double camZ = cameraPos.z;
            this.renderSectionLayer(RenderType.solid(), camX, camY, camZ, positionMatrix, projectionMatrix);
            this.renderSectionLayer(RenderType.cutoutMipped(), camX, camY, camZ, positionMatrix, projectionMatrix);
            this.renderSectionLayer(RenderType.cutout(), camX, camY, camZ, positionMatrix, projectionMatrix);
            this.renderSectionLayer(RenderType.translucent(), camX, camY, camZ, positionMatrix, projectionMatrix);
            this.renderSectionLayer(RenderType.tripwire(), camX, camY, camZ, positionMatrix, projectionMatrix);
            PoseStack poseStack = new PoseStack();
            MultiBufferSource.BufferSource bufferSource = this.renderBuffers.bufferSource();
            MultiBufferSource.BufferSource crumblingBufferSource = this.renderBuffers.crumblingBufferSource();
            List<Entity> visibleEntities = new ArrayList<>();
            if (this.level != null) {
                this.collectVisibleEntities(camera, frustum, visibleEntities);
            }
            this.renderEntities(poseStack, bufferSource, camera, deltaTracker, visibleEntities);
            bufferSource.endBatch();
            this.renderBlockEntities(poseStack, bufferSource, crumblingBufferSource, camera, partialTick);
            bufferSource.endBatch();
            crumblingBufferSource.endBatch();
            if (this.minecraft != null && this.minecraft.debugRenderer != null) {
                this.minecraft.debugRenderer.render(poseStack, frustum, bufferSource, camX, camY, camZ);
                bufferSource.endBatch();
            }
            this.renderBlockOutline(camera, bufferSource, poseStack, renderBlockOutline);
            bufferSource.endBatch();
            profiler.pop();
            frameGraphBuilder.execute(allocator);
            bufferSource.endBatch();
            crumblingBufferSource.endBatch();
            if (this.captureFrustum) {
                this.capturedFrustum = frustum;
            }
        } finally {
            try {
                modelViewStack.popMatrix();
            } catch (RuntimeException | Error t) {
                // A mod's world-render-last hook can throw before popMatrix runs: keep the stack balanced.
                modelViewStack.popMatrix();
                throw t;
            }
        }
        profiler.pop();
    }

    public void addMainPass(FrameGraphBuilder frameGraphBuilder, Frustum frustum, Camera camera, Matrix4f positionMatrix,
                            Matrix4f projectionMatrix, FogParameters fogParameters, boolean renderBlockOutline,
                            boolean renderEntityOutlines, DeltaTracker deltaTracker, ProfilerFiller profiler) {
        if (frameGraphBuilder != null) {
            frameGraphBuilder.addPass("main");
        }
    }

    public void addWeatherPass(FrameGraphBuilder frameGraphBuilder, Vec3 cameraPos, float partialTick, FogParameters fogParameters) {
        if (frameGraphBuilder != null) {
            frameGraphBuilder.addPass("weather").executes(() -> {
            });
        }
    }

    public void addLateDebugPass(FrameGraphBuilder frameGraphBuilder, Vec3 cameraPos, FogParameters fogParameters) {
        if (frameGraphBuilder != null) {
            frameGraphBuilder.addPass("late_debug").executes(() -> {
            });
        }
    }

    public void renderSectionLayer(RenderType renderType, double x, double y, double z, Matrix4f positionMatrix, Matrix4f projectionMatrix) {
    }

    /**
     * Vanilla entity render pass. Horizon draws entity geometry itself; this pass exists so mods'
     * EntityRenderDispatcher/EntityRenderer mixins (Tweakeroo/TweakerMore/Litematica) see every
     * non-player entity once per world frame while {@code Bridge.worldRenderActive} is set.
     */
    public void renderEntities(PoseStack poseStack, MultiBufferSource.BufferSource bufferSource, Camera camera,
                               DeltaTracker deltaTracker, List<Entity> entities) {
        if (!dev.horizon.host.Bridge.worldRenderActive) return;
        Minecraft mc = Minecraft.getInstance();
        if (mc == null || mc.level == null || camera == null || poseStack == null || bufferSource == null) return;
        EntityRenderDispatcher dispatcher = mc.getEntityRenderDispatcher();
        if (dispatcher == null) return;
        float partialTick = deltaTracker != null ? deltaTracker.getGameTimeDeltaPartialTick(false) : 1.0F;
        Vec3 cameraPos = camera.getPosition();
        double camX = cameraPos != null ? cameraPos.x : 0.0;
        double camY = cameraPos != null ? cameraPos.y : 0.0;
        double camZ = cameraPos != null ? cameraPos.z : 0.0;
        try {
            dispatcher.prepare(mc.level, camera, mc.player);
        } catch (Throwable ignored) {
            // a mod's prepare hook must not abort the world pass
        }
        int playerId = mc.player != null ? mc.player.getId() : Integer.MIN_VALUE;
        Iterable<Entity> all = entities != null ? entities : mc.level.getAllEntities();
        if (all == null) return;
        for (Entity entity : all) {
            if (entity == null || entity.getId() == playerId) continue;
            try {
                Vec3 pos = entity.getPosition(partialTick);
                double x = pos.x - camX;
                double y = pos.y - camY;
                double z = pos.z - camZ;
                if (!dispatcher.shouldRender(entity, this.horizon$renderFrustum, x, y, z)) continue;
                this.renderEntity(entity, x, y, z, partialTick, poseStack, bufferSource);
            } catch (Throwable ignored) {
                // one entity renderer or mod hook must not abort the world pass
            }
        }
    }

    /** Vanilla per-entity call site: TweakerMore's disableEntityRenderInterpolation injects at HEAD. */
    public void renderEntity(Entity entity, double x, double y, double z, float partialTick,
                             PoseStack poseStack, MultiBufferSource bufferSource) {
        if (entity == null || poseStack == null || bufferSource == null) return;
        Minecraft mc = Minecraft.getInstance();
        EntityRenderDispatcher dispatcher = mc != null ? mc.getEntityRenderDispatcher() : null;
        if (dispatcher == null) return;
        int packedLight = dispatcher.getPackedLightCoords(entity, partialTick);
        dispatcher.render(entity, x, y, z, partialTick, poseStack, bufferSource, packedLight);
    }

    /**
     * Vanilla block-entity render pass: calls the dispatcher for each snapshot block entity so
     * Tweakeroo/TweakerMore's BlockEntityRenderDispatcher mixins fire; facade renderers return null.
     */
    public void renderBlockEntities(PoseStack poseStack, MultiBufferSource.BufferSource entityBufferSource,
                                    MultiBufferSource.BufferSource effectBufferSource, Camera camera, float partialTick) {
        if (!dev.horizon.host.Bridge.worldRenderActive) return;
        Minecraft mc = Minecraft.getInstance();
        if (mc == null || mc.level == null || camera == null || poseStack == null || entityBufferSource == null) return;
        BlockEntityRenderDispatcher dispatcher = mc.getBlockEntityRenderDispatcher();
        if (dispatcher == null) return;
        try {
            dispatcher.prepare(mc.level, camera, mc.hitResult);
        } catch (Throwable ignored) {
            // a mod's prepare hook must not abort the block entity pass
        }
        Vec3 cameraPos = camera.getPosition();
        double camX = cameraPos != null ? cameraPos.x : 0.0;
        double camY = cameraPos != null ? cameraPos.y : 0.0;
        double camZ = cameraPos != null ? cameraPos.z : 0.0;
        for (BlockEntity blockEntity : dev.horizon.facade.HorizonWorld.allBlockEntities()) {
            if (blockEntity == null || blockEntity.getBlockPos() == null) continue;
            BlockPos pos = blockEntity.getBlockPos();
            poseStack.pushPose();
            try {
                poseStack.translate((double) pos.getX() + 0.5 - camX, (double) pos.getY() - camY,
                    (double) pos.getZ() + 0.5 - camZ);
                dispatcher.render(blockEntity, partialTick, poseStack, entityBufferSource);
            } catch (Throwable ignored) {
                // one block entity renderer or mod hook must not abort the world pass
            } finally {
                poseStack.popPose();
            }
        }
    }

    public void renderBlockOutline(Camera camera, MultiBufferSource.BufferSource bufferSource, PoseStack poseStack, boolean renderBlockOutline) {
        if (!renderBlockOutline || camera == null || poseStack == null || bufferSource == null) return;
        Minecraft mc = Minecraft.getInstance();
        if (mc == null || mc.hitResult == null) return;
        try {
            if (mc.hitResult instanceof net.minecraft.world.phys.BlockHitResult hit) {
                BlockPos pos = hit.getBlockPos();
                BlockState state = mc.level != null ? mc.level.getBlockState(pos) : null;
                if (state != null) {
                    this.renderHitOutline(poseStack, bufferSource.getBuffer(RenderType.lines()), camera.getEntity(),
                        0.0, 0.0, 0.0, pos, state, 0);
                }
            }
        } catch (Throwable ignored) {
            // block outline hooks must not abort the world pass
        }
    }

    /** TweakerMore's movingPistonBlockSelectable injects at HEAD and TAIL. */
    private void renderHitOutline(PoseStack poseStack, VertexConsumer vertexConsumer, Entity entity,
                                  double x, double y, double z, BlockPos pos, BlockState state, int color) {
        // Horizon draws block outlines natively.
    }

    public void addParticle(ParticleOptions options, boolean force, boolean important,
                            double x, double y, double z, double xd, double yd, double zd) {
        this.addParticleInternal(options, force, important, x, y, z, xd, yd, zd);
    }

    /** TweakerMore's disableRedstoneParticle injects at HEAD (cancellable). */
    private Particle addParticleInternal(ParticleOptions options, boolean force, boolean important,
                                         double x, double y, double z, double xd, double yd, double zd) {
        return null;
    }

    /** Vanilla light helpers used by mod renderers. */
    public static int getLightColor(BlockAndTintGetter level, BlockPos pos) {
        return ModelBlockRenderer.horizon$packedLight(level, pos);
    }

    public static int getLightColor(BrightnessGetter brightnessGetter, BlockAndTintGetter level,
                                    BlockState state, BlockPos pos) {
        if (brightnessGetter != null) {
            try {
                return brightnessGetter.getLightColor(level, state, pos);
            } catch (Throwable ignored) {
                // fall through to the level lookup
            }
        }
        return getLightColor(level, pos);
    }

    public interface BrightnessGetter {
        BrightnessGetter DEFAULT = (level, state, pos) -> LevelRenderer.getLightColor(level, pos);

        int getLightColor(BlockAndTintGetter level, BlockState state, BlockPos pos);
    }

    /**
     * Vanilla sky-darkening check: blindness or darkness on the camera's living entity. TweakerMore's
     * disableDarknessEffect modifies the second LivingEntity.hasEffect(Holder) call here (ordinal 1,
     * DARKNESS), so both calls must stay in this method in vanilla's order.
     */
    private boolean doesMobEffectBlockSky(Camera camera) {
        if (camera == null) return false;
        Entity entity = camera.getEntity();
        if (!(entity instanceof LivingEntity living)) return false;
        return living.hasEffect(MobEffects.BLINDNESS) || living.hasEffect(MobEffects.DARKNESS);
    }

    public int countRenderedSections() {
        return 0;
    }

    public String getSectionStatistics() {
        return "C: 0/0";
    }
    public String getEntityStatistics() {
        return "E: 0/0";
    }

    public SectionRenderDispatcher getSectionRenderDispatcher() {
        return this.sectionRenderDispatcher;
    }

    public boolean isSectionCompiled(BlockPos pos) {
        return true;
    }

    public boolean hasRenderedAllSections() {
        return true;
    }
}
