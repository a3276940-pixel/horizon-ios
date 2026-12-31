package net.minecraft.client.renderer.blockentity;

import com.mojang.blaze3d.vertex.PoseStack;
import java.util.HashMap;
import java.util.Map;
import net.minecraft.client.Camera;
import net.minecraft.client.renderer.LightTexture;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.LightLayer;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.BlockEntityType;
import net.minecraft.world.phys.HitResult;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE BlockEntityRenderDispatcher: real block-entity renderer dispatch with a non-null default
 * renderer for every block entity type and the prepare/render/shouldRender/setupAndRender call
 * sites Litematica/Tweakeroo/TweakerMore mixins target.
 */
public class BlockEntityRenderDispatcher {
    public Level level;
    public Camera camera;
    public HitResult cameraHitResult;
    private final Map<String, BlockEntityRenderer<?>> horizon$renderers = new HashMap<>();
    private BlockEntityRenderer<BlockEntity> horizon$defaultRenderer;
    private boolean horizon$renderersReady;

    public BlockEntityRenderDispatcher() {}

    /** Vanilla prepare(Level, Camera, HitResult): stores the frame's level/camera/hit result (Litematica calls it). */
    public void prepare(Level level, Camera camera, HitResult cameraHitResult) {
        this.level = level;
        this.camera = camera;
        this.cameraHitResult = cameraHitResult;
    }

    public void setLevel(Level level) { this.level = level; }

    public void onResourceManagerReload(net.minecraft.server.packs.resources.ResourceManager resourceManager) {}

    private void horizon$ensureRenderers() {
        if (this.horizon$renderersReady) return;
        this.horizon$renderersReady = true;
        this.horizon$defaultRenderer = new DefaultBlockEntityRenderer();
        this.horizon$renderers.put("minecraft:beacon", new BeaconRenderer());
        this.horizon$renderers.put("minecraft:mob_spawner", new SpawnerRenderer());
        SignRenderer signRenderer = new SignRenderer();
        this.horizon$renderers.put("minecraft:sign", signRenderer);
        this.horizon$renderers.put("minecraft:hanging_sign", signRenderer);
    }

    @SuppressWarnings("unchecked")
    public <E extends BlockEntity> BlockEntityRenderer<E> getRenderer(E blockEntity) {
        if (blockEntity == null) return null;
        this.horizon$ensureRenderers();
        try {
            BlockEntityType<?> type = blockEntity.getType();
            if (type != null) {
                String id = type.horizon$id();
                if (id != null) {
                    BlockEntityRenderer<?> renderer = this.horizon$renderers.get(id);
                    if (renderer != null) return (BlockEntityRenderer<E>) renderer;
                }
            }
        } catch (Throwable ignored) {
            // fall through to the default renderer
        }
        return (BlockEntityRenderer<E>) this.horizon$defaultRenderer;
    }

    /** Tweakeroo injects at HEAD; TweakerMore wraps the BlockEntityRenderer.shouldRender call. */
    @SuppressWarnings("unchecked")
    public <E extends BlockEntity> void render(E blockEntity, float partialTick, PoseStack poseStack, MultiBufferSource bufferSource) {
        if (blockEntity == null) return;
        BlockEntityRenderer<E> renderer = this.getRenderer(blockEntity);
        if (renderer == null) return;
        Vec3 cameraPos = Vec3.ZERO;
        try {
            if (this.camera != null && this.camera.getPosition() != null) cameraPos = this.camera.getPosition();
        } catch (Throwable ignored) {
            cameraPos = Vec3.ZERO;
        }
        if (renderer.shouldRender(blockEntity, cameraPos)) {
            setupAndRender(renderer, blockEntity, partialTick, poseStack, bufferSource, cameraPos);
        }
    }

    /** Tweakeroo's MixinBlockEntityRenderDispatcher injects at HEAD (cancellable). */
    private static <T extends BlockEntity> void setupAndRender(BlockEntityRenderer<T> renderer, T blockEntity, float partialTick, PoseStack poseStack, MultiBufferSource bufferSource, Vec3 cameraPos) {
        if (renderer == null || blockEntity == null) return;
        if (poseStack == null || bufferSource == null) return;
        int packedLight = LightTexture.FULL_BRIGHT;
        try {
            Level level = blockEntity.getLevel();
            BlockPos pos = blockEntity.getBlockPos();
            if (level != null && pos != null) {
                int block = level.getBrightness(LightLayer.BLOCK, pos);
                int sky = level.getBrightness(LightLayer.SKY, pos);
                packedLight = LightTexture.pack(block, sky);
            }
        } catch (Throwable ignored) {
            packedLight = LightTexture.FULL_BRIGHT;
        }
        try {
            renderer.render(blockEntity, partialTick, poseStack, bufferSource, packedLight, 0,
                cameraPos != null ? cameraPos : Vec3.ZERO);
        } catch (Throwable ignored) {
            // one block entity renderer or mod hook must not abort the world pass
        }
    }
}
