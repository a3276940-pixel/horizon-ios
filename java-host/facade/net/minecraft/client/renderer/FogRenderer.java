package net.minecraft.client.renderer;

import com.mojang.blaze3d.shaders.FogShape;
import net.minecraft.client.Camera;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.core.Holder;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import org.joml.Vector4f;

/**
 * FACADE FogRenderer: keeps the setupFog / computeFogColor / getPriorityFogFunction call sites
 * Tweakeroo and TweakerMore mixins target.
 */
public class FogRenderer {
    public enum FogMode {
        FOG,
        NO_FOG
    }

    public interface MobEffectFogFunction {
        Holder<MobEffect> getMobEffect();

        default boolean isEnabled(LivingEntity entity, float partialTick) {
            return entity != null && this.getMobEffect() != null;
        }
    }

    public static MobEffectFogFunction getPriorityFogFunction(Entity entity, float partialTick) {
        return null;
    }

    public static FogParameters setupFog(Camera camera, FogMode fogMode, Vector4f fogColor,
                                         float renderDistance, boolean thickFog, float partialTick) {
        float fogStart = 0.0F;
        float fogEnd = renderDistance;
        int fluid = 0;
        try {
            fluid = camera != null && camera.getFluidInCamera() != null ? 1 : 0;
        } catch (Throwable ignored) {
            fluid = 0;
        }
        if (fogMode == FogMode.FOG && fluid != 0) {
            fogEnd = renderDistance * 0.75F;
        }
        float r = fogColor != null ? fogColor.x : 0.0F;
        float g = fogColor != null ? fogColor.y : 0.0F;
        float b = fogColor != null ? fogColor.z : 0.0F;
        float a = fogColor != null ? fogColor.w : 1.0F;
        return new FogParameters(fogStart, fogEnd, FogShape.CYLINDER, r, g, b, a);
    }

    public static Vector4f computeFogColor(Camera camera, float partialTick, ClientLevel level,
                                           int renderDistance, float darkenWorldAmount) {
        Entity entity = camera != null ? camera.getEntity() : null;
        MobEffectFogFunction fogFunction = getPriorityFogFunction(entity, partialTick);
        if (fogFunction != null && entity instanceof LivingEntity living
                && fogFunction.isEnabled(living, partialTick)) {
            // effect-driven fog colour is left to Horizon's renderer
        }
        float scale = 1.0F;
        try {
            if (level != null) scale = level.getLevelData().getClearColorScale();
        } catch (Throwable ignored) {
            scale = 1.0F;
        }
        return new Vector4f(0.0F, 0.0F, 0.0F, Math.max(0.0F, Math.min(1.0F, scale)));
    }
}
