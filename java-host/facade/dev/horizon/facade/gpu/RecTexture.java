package dev.horizon.facade.gpu;

import com.mojang.blaze3d.textures.GpuTexture;
import com.mojang.blaze3d.textures.TextureFormat;

/**
 * A recorded GPU texture: no GPU memory, only the label (the texture id for textures loaded by the mods) and the
 * closed flag. GpuTexture itself is copied from vanilla, so dimensions and sampler fields are kept there.
 */
public final class RecTexture extends GpuTexture {
    /** Horizon: the texture id (label) this texture was created with; RecPass/WorldDrawList sample the atlas sprite by it. */
    public String textureId;
    private boolean closed;

    public RecTexture(String label, TextureFormat format, int width, int height, int mipLevels) {
        super(label != null ? label : "horizon-texture", format, width, height, mipLevels);
        this.textureId = label;
    }

    @Override public void close() { this.closed = true; }
    @Override public boolean isClosed() { return this.closed; }
}
