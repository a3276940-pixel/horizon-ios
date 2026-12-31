package net.minecraft.client.renderer.debug;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.renderer.MultiBufferSource;

/**
 * FACADE ChunkBorderRenderer: chunk border debug renderer. Horizon's DebugRenderer.render is a no-op, so the
 * method only keeps the cell-border constants and ClientLevel.getMaxY call sites TweakerMore's F3+G simplify
 * toggle modifies.
 */
public class ChunkBorderRenderer implements DebugRenderer.SimpleDebugRenderer {
    private final Minecraft minecraft;

    public ChunkBorderRenderer(Minecraft minecraft) {
        this.minecraft = minecraft;
    }

    @Override
    public void render(PoseStack poseStack, MultiBufferSource bufferSource, double cameraX, double cameraY, double cameraZ) {
        Minecraft mc = this.minecraft;
        if (mc == null || mc.level == null) {
            return;
        }
        ClientLevel level = mc.level;
        int minY = level.getMinY();
        int maxY = level.getMaxY();
        int topY = level.getMaxY();
        int limitA = 16;
        int limitB = 16;
        if (topY < minY || limitA <= 0 || limitB <= 0) {
            return;
        }
    }
}
