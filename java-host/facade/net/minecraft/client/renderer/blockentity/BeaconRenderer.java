package net.minecraft.client.renderer.blockentity;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE BeaconRenderer: keeps the static renderBeaconBeam call site Tweakeroo/TweakerMore inject
 * into, plus schematic box geometry through the default block entity renderer path.
 */
public class BeaconRenderer implements BlockEntityRenderer<BlockEntity> {
    public static final ResourceLocation BEAM_LOCATION =
        ResourceLocation.withDefaultNamespace("textures/entity/beacon_beam.png");

    public BeaconRenderer() {}

    @Override
    public void render(BlockEntity blockEntity, float partialTick, PoseStack poseStack,
                       MultiBufferSource bufferSource, int packedLight, int packedOverlay, Vec3 cameraPos) {
        BlockEntityRenderer.horizon$renderSchematicBox(blockEntity, poseStack, bufferSource);
    }

    /** Tweakeroo/TweakerMore inject at HEAD of this method (cancel to disable beams). */
    public static void renderBeaconBeam(PoseStack poseStack, MultiBufferSource bufferSource, ResourceLocation location,
                                        float partialTick, float textureScale, long gameTime, int yOffset,
                                        int height, int color, float beamRadius, float beamGlowScale) {
        // Horizon renders beacon beams in its own world renderer.
    }
}
