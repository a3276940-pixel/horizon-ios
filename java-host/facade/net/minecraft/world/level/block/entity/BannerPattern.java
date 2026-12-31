package net.minecraft.world.level.block.entity;

import net.minecraft.resources.ResourceLocation;

/**
 * FACADE BannerPattern: a banner pattern's asset id and translation key. A Java record like its
 * vanilla counterpart so the facade class keeps the vanilla superclass and constructor bytecode.
 */
public record BannerPattern(ResourceLocation assetId, String translationKey) {
    public BannerPattern {
        translationKey = translationKey == null ? "" : translationKey;
    }

    @Override public String toString() {
        return "BannerPattern[assetId=" + assetId + ", translationKey=" + translationKey + "]";
    }
}
