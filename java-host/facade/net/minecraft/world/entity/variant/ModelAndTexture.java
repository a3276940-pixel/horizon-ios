package net.minecraft.world.entity.variant;

import net.minecraft.core.ClientAsset;

/** FACADE ModelAndTexture: a variant model type paired with its client asset. */
public record ModelAndTexture<T>(T model, ClientAsset asset) {
}
