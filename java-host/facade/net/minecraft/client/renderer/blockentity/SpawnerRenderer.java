package net.minecraft.client.renderer.blockentity;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.entity.EntityRenderDispatcher;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.phys.Vec3;

/** FACADE SpawnerRenderer: keeps renderEntityInSpawner's mixin call site. */
public class SpawnerRenderer implements BlockEntityRenderer<BlockEntity> {
    public SpawnerRenderer() {}

    @Override
    public void render(BlockEntity blockEntity, float partialTick, PoseStack poseStack,
                       MultiBufferSource bufferSource, int packedLight, int packedOverlay, Vec3 cameraPos) {
        BlockEntityRenderer.horizon$renderSchematicBox(blockEntity, poseStack, bufferSource);
    }

    /** Tweakeroo's MixinMobSpawnerBlockEntityRenderer injects at HEAD (cancellable). */
    public static void renderEntityInSpawner(float partialTick, PoseStack poseStack, MultiBufferSource bufferSource,
                                             int packedLight, Entity entity, EntityRenderDispatcher entityRenderDispatcher,
                                             double x, double y) {
        // Horizon renders spawner entities in its own world renderer.
    }
}
