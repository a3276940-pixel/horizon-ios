package net.minecraft.tags;

import net.minecraft.core.Registry;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;

/**
 * FACADE TagKey: vanilla's tag identifier record (registry key + location). The generated record stub only
 * knew location()/create(); this version keeps the two components so BlockTags/ItemTags/FluidTags constants
 * are real keys and mods comparing tag ids work.
 */
public record TagKey<T>(ResourceKey<? extends Registry<T>> registry, ResourceLocation location) {
    public static <T> TagKey<T> create(ResourceKey<? extends Registry<T>> registry, ResourceLocation location) {
        return new TagKey<>(registry, location);
    }

    public boolean isFor(ResourceKey<? extends Registry<?>> key) {
        return this.registry.equals(key);
    }

    @Override public String toString() {
        return "TagKey[" + this.registry.location() + " / " + this.location + "]";
    }
}
