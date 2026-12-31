package net.minecraft.client.renderer;

import com.mojang.blaze3d.textures.GpuTexture;
import net.minecraft.client.Minecraft;

/**
 * FACADE LightTexture: the packed light-coordinate helpers the vanilla vertex consumer and mods use.
 * The actual lightmap is evaluated by Horizon's renderer; update/upload hooks are no-ops here.
 */
public class LightTexture implements AutoCloseable {
    public static final int FULL_BRIGHT = 15728880;
    public static final int FULL_SKY = 15728640;
    public static final int FULL_BLOCK = 240;
    public static final int TEXTURE_SIZE = 16;

    private final GameRenderer renderer;
    private final Minecraft minecraft;
    private boolean updateLightTexture;
    private float blockLightRedFlicker;

    public LightTexture(GameRenderer renderer, Minecraft minecraft) {
        this.renderer = renderer;
        this.minecraft = minecraft;
    }

    public GpuTexture getTarget() {
        return null;
    }

    @Override public void close() {}

    public void tick() {}

    public void turnOffLightLayer() {}

    public void turnOnLightLayer() {}

    public void updateLightTexture(float partialTick) {
        Minecraft mc = this.minecraft;
        if (mc != null && mc.player != null) {
            // TweakerMore's disableDarknessEffect mixin modifies this getEffectBlendFactor call.
            this.blockLightRedFlicker = mc.player.getEffectBlendFactor(null, partialTick);
        }
    }

    public static int pack(int block, int sky) {
        return block << 4 | sky << 20;
    }

    public static int block(int light) {
        return light >> 4 & 15;
    }

    public static int sky(int light) {
        return light >> 20 & 15;
    }

    public static int lightCoordsWithEmission(int light, int emission) {
        if (emission == 0) return light;
        return pack(Math.max(block(light), emission), Math.max(sky(light), emission));
    }
}
