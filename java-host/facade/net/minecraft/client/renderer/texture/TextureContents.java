package net.minecraft.client.renderer.texture;

import com.mojang.blaze3d.platform.NativeImage;

/**
 * FACADE TextureContents: the decoded image (and the mcmeta flags, always off here). Mods read
 * {@code contents.image().getWidth()}/{@code getHeight()} to validate a texture's expected size before binding it.
 * Vanilla is a record extending java.lang.Record; this stays a record with the image component so the merged
 * class's constructor chains to Record and image() maps to the vanilla accessor (comp_3447).
 */
public record TextureContents(NativeImage image) implements java.io.Closeable {
    private static final int MISSING_SIZE = 16;

    public TextureContents(NativeImage image) {
        this.image = image;
    }

    public boolean blur() {
        return false;
    }

    public boolean clamp() {
        return false;
    }

    @Override public void close() {
        if (this.image != null) this.image.close();
    }

    public static TextureContents createMissing() {
        return new TextureContents(new NativeImage(MISSING_SIZE, MISSING_SIZE, true));
    }
}
