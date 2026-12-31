package net.minecraft.client.renderer.blockentity;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.phys.Vec3;

/** FACADE default block-entity renderer: only emits schematic helper geometry; main world stays empty. */
public class DefaultBlockEntityRenderer implements BlockEntityRenderer<BlockEntity> {
    @Override
    public void render(BlockEntity blockEntity, float partialTick, PoseStack poseStack,
                       MultiBufferSource bufferSource, int packedLight, int packedOverlay, Vec3 cameraPos) {
        BlockEntityRenderer.horizon$renderSchematicBox(blockEntity, poseStack, bufferSource);
    }
}
