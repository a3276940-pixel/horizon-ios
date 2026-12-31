package net.minecraft.client.renderer.blockentity;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.entity.EntityRenderer;
import net.minecraft.client.renderer.RenderType;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.phys.Vec3;

/** FACADE BlockEntityRenderer: the block-entity renderer contract (1.21.5 render signature). */
public interface BlockEntityRenderer<T extends BlockEntity> {
    void render(T blockEntity, float partialTick, PoseStack poseStack, MultiBufferSource bufferSource,
                int packedLight, int packedOverlay, Vec3 cameraPos);

    default boolean shouldRenderOffScreen(T blockEntity) {
        return false;
    }

    default int getViewDistance() {
        return 64;
    }

    default boolean shouldRender(T blockEntity, Vec3 cameraPos) {
        if (blockEntity == null || cameraPos == null) return true;
        try {
            BlockPos pos = blockEntity.getBlockPos();
            double dx = (double) pos.getX() + 0.5 - cameraPos.x;
            double dy = (double) pos.getY() + 0.5 - cameraPos.y;
            double dz = (double) pos.getZ() + 0.5 - cameraPos.z;
            double view = (double) this.getViewDistance();
            return dx * dx + dy * dy + dz * dz < view * view;
        } catch (Throwable ignored) {
            return true;
        }
    }

    /** Horizon: true when the block entity belongs to a schematic/ghost level, not the client's level. */
    static boolean horizon$isSchematic(BlockEntity blockEntity) {
        if (blockEntity == null) return false;
        try {
            Minecraft mc = Minecraft.getInstance();
            Level entityLevel = blockEntity.getLevel();
            Level clientLevel = mc != null ? mc.level : null;
            return entityLevel != null && entityLevel != clientLevel;
        } catch (Throwable ignored) {
            return false;
        }
    }

    /** Horizon: emits a simple cube for block entities in schematic worlds only. */
    static void horizon$renderSchematicBox(BlockEntity blockEntity, PoseStack poseStack,
                                           MultiBufferSource bufferSource) {
        if (!horizon$isSchematic(blockEntity) || poseStack == null || bufferSource == null) return;
        EntityRenderer.renderBox(poseStack, bufferSource, -0.5F, 0.0F, -0.5F, 0.5F, 1.0F, 0.5F, 0x80FFAA33);
    }
}
