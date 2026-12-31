package net.minecraft.client.renderer;

import net.minecraft.world.level.Level;
import net.minecraft.world.phys.Vec3;

/** FACADE WeatherEffectRenderer: keeps the render(Level, MultiBufferSource, float, Vec3) call site. */
public class WeatherEffectRenderer {
    public WeatherEffectRenderer() {}

    /** Tweakeroo's MixinWeatherRendering injects at HEAD (cancellable). */
    public void render(Level level, MultiBufferSource bufferSource, float partialTick, Vec3 cameraPos) {
        // Horizon draws weather in its own renderer.
    }
}
