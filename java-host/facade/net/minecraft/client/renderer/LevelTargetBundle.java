package net.minecraft.client.renderer;

import com.mojang.blaze3d.pipeline.RenderTarget;
import com.mojang.blaze3d.resource.ResourceHandle;
import java.util.Set;
import net.minecraft.resources.ResourceLocation;

/**
 * FACADE LevelTargetBundle (Yarn: DefaultFramebufferSet): public, always non-null handles for the seven
 * level render targets. MaLiLib's world-last pass swaps these through FramePass.transfer/readsAndWrites.
 */
public class LevelTargetBundle {
    public static final ResourceLocation MAIN_TARGET_ID = ResourceLocation.withDefaultNamespace("main");
    public static final ResourceLocation TRANSLUCENT_TARGET_ID = ResourceLocation.withDefaultNamespace("translucent");
    public static final ResourceLocation ITEM_ENTITY_TARGET_ID = ResourceLocation.withDefaultNamespace("item_entity");
    public static final ResourceLocation PARTICLES_TARGET_ID = ResourceLocation.withDefaultNamespace("particles");
    public static final ResourceLocation WEATHER_TARGET_ID = ResourceLocation.withDefaultNamespace("weather");
    public static final ResourceLocation CLOUDS_TARGET_ID = ResourceLocation.withDefaultNamespace("clouds");
    public static final ResourceLocation ENTITY_OUTLINE_TARGET_ID = ResourceLocation.withDefaultNamespace("entity_outline");
    public static final Set<ResourceLocation> MAIN_TARGETS = Set.of(MAIN_TARGET_ID, TRANSLUCENT_TARGET_ID, ITEM_ENTITY_TARGET_ID,
        PARTICLES_TARGET_ID, WEATHER_TARGET_ID, CLOUDS_TARGET_ID);
    public static final Set<ResourceLocation> OUTLINE_TARGETS = Set.of(MAIN_TARGET_ID, ENTITY_OUTLINE_TARGET_ID);
    public static final Set<ResourceLocation> SORTING_TARGETS = Set.of(TRANSLUCENT_TARGET_ID, ITEM_ENTITY_TARGET_ID);

    public ResourceHandle<RenderTarget> main = handle("horizon-main");
    public ResourceHandle<RenderTarget> translucent = handle("horizon-translucent");
    public ResourceHandle<RenderTarget> itemEntity = handle("horizon-item-entity");
    public ResourceHandle<RenderTarget> particles = handle("horizon-particles");
    public ResourceHandle<RenderTarget> weather = handle("horizon-weather");
    public ResourceHandle<RenderTarget> clouds = handle("horizon-clouds");
    public ResourceHandle<RenderTarget> entityOutline = handle("horizon-entity-outline");

    public LevelTargetBundle() {}

    private static ResourceHandle<RenderTarget> handle(String label) {
        RenderTarget target = new RenderTarget(label, true);
        return () -> target;
    }

    public void replace(ResourceLocation id, ResourceHandle<RenderTarget> handle) {
        if (id == null) return;
        ResourceHandle<RenderTarget> h = handle != null ? handle : ResourceHandle.invalid();
        if (MAIN_TARGET_ID.equals(id)) this.main = h;
        else if (TRANSLUCENT_TARGET_ID.equals(id)) this.translucent = h;
        else if (ITEM_ENTITY_TARGET_ID.equals(id)) this.itemEntity = h;
        else if (PARTICLES_TARGET_ID.equals(id)) this.particles = h;
        else if (WEATHER_TARGET_ID.equals(id)) this.weather = h;
        else if (CLOUDS_TARGET_ID.equals(id)) this.clouds = h;
        else if (ENTITY_OUTLINE_TARGET_ID.equals(id)) this.entityOutline = h;
    }

    public ResourceHandle<RenderTarget> get(ResourceLocation id) {
        if (id == null) return ResourceHandle.invalid();
        if (MAIN_TARGET_ID.equals(id)) return this.main;
        if (TRANSLUCENT_TARGET_ID.equals(id)) return this.translucent;
        if (ITEM_ENTITY_TARGET_ID.equals(id)) return this.itemEntity;
        if (PARTICLES_TARGET_ID.equals(id)) return this.particles;
        if (WEATHER_TARGET_ID.equals(id)) return this.weather;
        if (CLOUDS_TARGET_ID.equals(id)) return this.clouds;
        if (ENTITY_OUTLINE_TARGET_ID.equals(id)) return this.entityOutline;
        return ResourceHandle.invalid();
    }

    public void clear() {
        ResourceHandle<RenderTarget> invalid = ResourceHandle.invalid();
        this.main = invalid;
        this.translucent = invalid;
        this.itemEntity = invalid;
        this.particles = invalid;
        this.weather = invalid;
        this.clouds = invalid;
        this.entityOutline = invalid;
    }
}
