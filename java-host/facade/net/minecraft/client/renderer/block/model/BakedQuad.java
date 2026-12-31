package net.minecraft.client.renderer.block.model;

import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.core.Direction;

/**
 * FACADE BakedQuad: the vanilla record with the face-baked vertex layout.
 *
 * <p>The {@code vertices} array is four vertices of eight ints: {@code [x, y, z, color, u, v, 0, 0]}
 * where positions and UVs are float bits, color is {@code -1} (white), coordinates are block-local
 * 0..1 and UVs are the shared-atlas coordinates from {@link TextureAtlasSprite#getU(float)} /
 * {@link TextureAtlasSprite#getV(float)}.
 */
public record BakedQuad(int[] vertices, int tintIndex, Direction direction, TextureAtlasSprite sprite, boolean shade, int lightEmission) {
    public boolean isTinted() {
        return this.tintIndex != -1;
    }
}
