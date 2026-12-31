package net.minecraft.client.renderer.texture;

import com.mojang.blaze3d.platform.NativeImage;
import dev.horizon.facade.HorizonSprites;
import net.minecraft.client.resources.metadata.animation.FrameSize;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.packs.resources.ResourceMetadata;

/**
 * FACADE TextureAtlasSprite: one sprite rectangle of Horizon's shared atlas.
 *
 * <p>Vanilla's UV accessors and fields are kept (x, y, u0, u1, v0, v1, atlasLocation). Real mods only
 * use the type and the UV methods; {@link #horizon$of(ResourceLocation)} builds a sprite from the rect
 * {@link HorizonSprites} received from Rust. {@link #contents()} returns a synthetic contents object
 * carrying the sprite id so vanilla/GUI code can name the sprite, while {@link #horizon$id()} exposes
 * the same id to Horizon's GUI path.
 */
public class TextureAtlasSprite {
    private final ResourceLocation atlasLocation;
    private SpriteContents contents;
    final int x;
    final int y;
    private float u0;
    private float u1;
    private float v0;
    private float v1;
    private ResourceLocation horizonId;
    private float horizonWidth;
    private float horizonHeight;

    protected TextureAtlasSprite(ResourceLocation atlasLocation, SpriteContents contents, int x, int y, int width, int height) {
        this.atlasLocation = atlasLocation != null ? atlasLocation : TextureAtlas.LOCATION_BLOCKS;
        this.contents = contents;
        this.x = x;
        this.y = y;
        this.horizonId = atlasLocation != null ? atlasLocation : ResourceLocation.withDefaultNamespace("white");
    }

    /** Horizon: a sprite for {@code id} from the blocks-atlas rects, falling back to the white sprite. */
    public static TextureAtlasSprite horizon$of(ResourceLocation id) {
        return horizon$of(TextureAtlas.LOCATION_BLOCKS, id);
    }

    /**
     * Horizon: a sprite for {@code id} on the atlas at {@code atlasLocation}. Blocks atlas ids
     * ({@code minecraft:block/stone}) are looked up directly; GUI sprite ids ({@code minecraft:widget/button})
     * fall back to their {@code gui/sprites/...} atlas key. Missing sprites resolve to Horizon's white
     * placeholder rather than null.
     */
    public static TextureAtlasSprite horizon$of(ResourceLocation atlasLocation, ResourceLocation id) {
        ResourceLocation loc = id != null ? id : ResourceLocation.withDefaultNamespace("missingno");
        ResourceLocation atlasLoc = atlasLocation != null ? atlasLocation : TextureAtlas.LOCATION_BLOCKS;
        float[] rect = HorizonSprites.lookup(loc.toString());
        if (rect == null) {
            String path = loc.getPath();
            while (path.startsWith("/")) path = path.substring(1);
            if (path.startsWith("textures/")) path = path.substring("textures/".length());
            if (path.endsWith(".png")) path = path.substring(0, path.length() - ".png".length());
            if (!path.isEmpty()) {
                if (!path.startsWith("gui/sprites/")) path = "gui/sprites/" + path;
                rect = HorizonSprites.lookup(loc.getNamespace() + ":" + path);
            }
        }
        if (rect == null) rect = HorizonSprites.lookupOrWhite(loc.toString());
        TextureAtlasSprite sprite = new TextureAtlasSprite(atlasLoc, null, 0, 0, 0, 0);
        sprite.horizonId = loc;
        sprite.contents = new HorizonSpriteContents(loc);
        if (rect != null && rect.length >= 6) {
            sprite.u0 = rect[0];
            sprite.v0 = rect[1];
            sprite.u1 = rect[2];
            sprite.v1 = rect[3];
            sprite.horizonWidth = rect[4];
            sprite.horizonHeight = rect[5];
        }
        return sprite;
    }

    /** Horizon: the sprite id this facade sprite stands for (used by the facade GUI/probes). */
    public ResourceLocation horizon$id() {
        return this.horizonId;
    }

    public int getX() { return this.x; }
    public int getY() { return this.y; }
    public float getU0() { return this.u0; }
    public float getU1() { return this.u1; }
    public SpriteContents contents() {
        SpriteContents c = this.contents;
        if (c == null) {
            ResourceLocation name = this.horizonId != null ? this.horizonId : ResourceLocation.withDefaultNamespace("missingno");
            c = new HorizonSpriteContents(name);
            this.contents = c;
        }
        return c;
    }

    public float getU(float u) {
        float f = this.u1 - this.u0;
        return this.u0 + f * u;
    }

    public float getUOffset(float u) {
        float f = this.u1 - this.u0;
        return f == 0.0F ? 0.0F : (u - this.u0) / f;
    }

    public float getV0() { return this.v0; }
    public float getV1() { return this.v1; }

    public float getV(float v) {
        float f = this.v1 - this.v0;
        return this.v0 + f * v;
    }

    public float getVOffset(float v) {
        float f = this.v1 - this.v0;
        return f == 0.0F ? 0.0F : (v - this.v0) / f;
    }

    public ResourceLocation atlasLocation() { return this.atlasLocation; }

    @Override public String toString() {
        return "TextureAtlasSprite{id=" + this.horizonId + ", x=" + this.x + ", y=" + this.y
            + ", u0=" + this.u0 + ", u1=" + this.u1 + ", v0=" + this.v0 + ", v1=" + this.v1 + "}";
    }

    private float atlasSize() {
        float f = this.u1 - this.u0;
        float f1 = this.v1 - this.v0;
        float w = f > 0.0F && this.horizonWidth > 0.0F ? this.horizonWidth / f : 16384.0F;
        float h = f1 > 0.0F && this.horizonHeight > 0.0F ? this.horizonHeight / f1 : 16384.0F;
        return Math.max(w, h);
    }

    public float uvShrinkRatio() {
        return 4.0F / this.atlasSize();
    }

    /**
     * Horizon: a SpriteContents stand-in that only carries the sprite's resource id (the facade has no
     * pixels). Subclassing the facade stub keeps SpriteContents.name() deterministic for GuiGraphics.
     */
    public static final class HorizonSpriteContents extends SpriteContents {
        private final ResourceLocation name;

        public HorizonSpriteContents(ResourceLocation name) {
            super(name, (FrameSize) null, (NativeImage) null, (ResourceMetadata) null);
            this.name = name;
        }

        @Override public ResourceLocation name() {
            return this.name;
        }

        @Override public String toString() {
            return "HorizonSpriteContents{" + this.name + "}";
        }
    }
}
