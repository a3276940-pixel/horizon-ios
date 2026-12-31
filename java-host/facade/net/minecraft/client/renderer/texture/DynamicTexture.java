package net.minecraft.client.renderer.texture;

import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.blaze3d.textures.GpuTexture;
import com.mojang.blaze3d.textures.TextureFormat;
import java.nio.file.Path;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Supplier;
import net.minecraft.resources.ResourceLocation;

/**
 * FACADE DynamicTexture: CPU pixels (a NativeImage, e.g. Litematica's schematic preview) plus a recorded
 * GpuTexture so {@code getTexture()} is non-null after construction and after upload().
 */
public class DynamicTexture extends AbstractTexture {
    private static final Set<String> LOGGED = ConcurrentHashMap.newKeySet();
    private NativeImage pixels;
    private Supplier<String> labelSupplier;
    private String labelName;
    private int textureWidth = -1;
    private int textureHeight = -1;

    public DynamicTexture(Supplier<String> labelSupplier, NativeImage image) {
        this.labelSupplier = labelSupplier;
        this.pixels = image;
        this.upload();
    }

    public DynamicTexture(String name, int width, int height, boolean clear) {
        this.labelName = name;
        this.pixels = new NativeImage(width, height, clear);
        this.upload();
    }

    public DynamicTexture(Supplier<String> labelSupplier, int width, int height, boolean clear) {
        this(labelSupplier, new NativeImage(width, height, clear));
    }

    private String label() {
        String label = null;
        try {
            if (this.labelSupplier != null) label = this.labelSupplier.get();
        } catch (Throwable ignored) {}
        if (label == null) label = this.labelName;
        return label != null ? label : "horizon-dynamic-texture";
    }

    public void upload() {
        try {
            int w = this.pixels != null ? Math.max(1, this.pixels.getWidth()) : 1;
            int h = this.pixels != null ? Math.max(1, this.pixels.getHeight()) : 1;
            if (this.texture == null || this.textureWidth != w || this.textureHeight != h) {
                GpuTexture created = RenderSystem.getDevice().createTexture(() -> this.label(), TextureFormat.RGBA8, w, h, 1);
                if (created != null) {
                    GpuTexture old = this.texture;
                    this.texture = created;
                    this.textureWidth = w;
                    this.textureHeight = h;
                    if (old != null && old != created) {
                        try { old.close(); } catch (Throwable ignored) {}
                    }
                }
            }
        } catch (Throwable t) {
            if (LOGGED.size() < 200 && LOGGED.add("dynamic:" + this.labelName + ":" + System.identityHashCode(this))) {
                System.out.println("[horizon-java-host] dynamic texture " + this.labelName + " failed: " + t);
            }
        }
    }

    public NativeImage getPixels() {
        return this.pixels;
    }

    public void setPixels(NativeImage image) {
        this.pixels = image;
        this.upload();
    }

    @Override public void close() {
        if (this.pixels != null) {
            try { this.pixels.close(); } catch (Throwable ignored) {}
        }
        super.close();
    }

    public void dumpContents(ResourceLocation id, Path path) {}
}
