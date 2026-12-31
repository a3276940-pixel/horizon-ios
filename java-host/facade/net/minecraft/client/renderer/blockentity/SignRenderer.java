package net.minecraft.client.renderer.blockentity;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.SignBlockEntity;
import net.minecraft.world.level.block.entity.SignText;
import net.minecraft.world.phys.Vec3;

/** FACADE SignRenderer: keeps the textRenderDistanceSq field / isRenderText method mods target. */
public class SignRenderer extends AbstractSignRenderer implements BlockEntityRenderer<BlockEntity> {
    private double textRenderDistanceSq = 64.0;

    public SignRenderer() {}

    @Override
    public void render(BlockEntity blockEntity, float partialTick, PoseStack poseStack,
                       MultiBufferSource bufferSource, int packedLight, int packedOverlay, Vec3 cameraPos) {
        BlockEntityRenderer.horizon$renderSchematicBox(blockEntity, poseStack, bufferSource);
        if (blockEntity instanceof SignBlockEntity sign && this.isRenderText(sign, cameraPos)) {
            try {
                SignText text = sign.getFrontText();
                if (text != null) this.renderSignText(poseStack, bufferSource, packedLight, text);
            } catch (Throwable ignored) {
                // keep the render pass alive
            }
        }
    }

    private boolean isRenderText(SignBlockEntity sign, Vec3 cameraPos) {
        if (sign == null || cameraPos == null) return false;
        double dx = (double) sign.getBlockPos().getX() + 0.5 - cameraPos.x;
        double dy = (double) sign.getBlockPos().getY() + 0.5 - cameraPos.y;
        double dz = (double) sign.getBlockPos().getZ() + 0.5 - cameraPos.z;
        return dx * dx + dy * dy + dz * dz <= this.textRenderDistanceSq;
    }
}
