package net.minecraft.client.renderer.texture;

import com.mojang.blaze3d.textures.AddressMode;
import com.mojang.blaze3d.textures.FilterMode;
import com.mojang.blaze3d.textures.GpuTexture;
import net.minecraft.util.TriState;

/**
 * FACADE AbstractTexture: the sampler settings the mods set (MaLiLib's {@code SimpleTexture.setFilter(TriState, boolean)})
 * are stored on the recorded GpuTexture. MaLiLib's {@code IMixinAbstractTexture} is an {@code @Accessor("glTexture")}
 * for the {@code texture} field (vanilla's {@code field_56974}), so the field name and descriptor must stay vanilla's
 * and it must be non-null once the texture is loaded.
 */
public abstract class AbstractTexture implements AutoCloseable {
    protected GpuTexture texture;
    protected boolean defaultBlur;

    public AbstractTexture() {}

    public void setClamp(boolean clamp) {
        if (this.texture == null) return;
        try {
            this.texture.setAddressMode(clamp ? AddressMode.CLAMP_TO_EDGE : AddressMode.REPEAT);
        } catch (Throwable ignored) {}
    }

    public void setFilter(TriState filter, boolean mipmap) {
        boolean blur = filter == null ? this.defaultBlur : filter.toBoolean(this.defaultBlur);
        this.setFilter(blur, mipmap);
    }

    public void setFilter(boolean blur, boolean mipmap) {
        if (this.texture == null) return;
        try {
            this.texture.setTextureFilter(blur ? FilterMode.LINEAR : FilterMode.NEAREST, mipmap);
        } catch (Throwable ignored) {}
    }

    @Override public void close() {
        if (this.texture != null) {
            try { this.texture.close(); } catch (Throwable ignored) {}
            this.texture = null;
        }
    }

    public GpuTexture getTexture() {
        return this.texture;
    }
}
