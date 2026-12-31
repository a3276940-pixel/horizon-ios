package net.minecraft.client.renderer.texture;

import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.resources.ResourceLocation;

/**
 * FACADE TextureAtlas: a minimal atlas whose sprites are resolved from Horizon's shared sprite rects.
 * Only LOCATION_BLOCKS and the GUI atlas are read directly by the mods (MaLiLib resolves block/GUI sprites
 * through it).
 */
public class TextureAtlas extends AbstractTexture {
    public static final ResourceLocation LOCATION_BLOCKS = ResourceLocation.withDefaultNamespace("textures/atlas/blocks.png");
    public static final ResourceLocation LOCATION_PARTICLES = ResourceLocation.withDefaultNamespace("textures/atlas/particles.png");
    private static final ResourceLocation MISSING_SPRITE = ResourceLocation.withDefaultNamespace("missingno");
    private final ResourceLocation location;
    private final Map<ResourceLocation, TextureAtlasSprite> horizonSprites = new ConcurrentHashMap<>();

    public TextureAtlas(ResourceLocation location) {
        this.location = location != null ? location : LOCATION_BLOCKS;
    }

    public ResourceLocation location() { return this.location; }

    public TextureAtlasSprite getSprite(ResourceLocation id) {
        ResourceLocation key = id != null ? id : MISSING_SPRITE;
        TextureAtlasSprite sprite = this.horizonSprites.get(key);
        if (sprite == null) {
            sprite = TextureAtlasSprite.horizon$of(this.location, key);
            TextureAtlasSprite previous = this.horizonSprites.putIfAbsent(key, sprite);
            if (previous != null) sprite = previous;
        }
        return sprite;
    }

    public int maxSupportedTextureSize() {
        return 16384;
    }
}
