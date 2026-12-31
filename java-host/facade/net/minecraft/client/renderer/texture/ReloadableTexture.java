package net.minecraft.client.renderer.texture;

import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.blaze3d.textures.GpuTexture;
import com.mojang.blaze3d.textures.TextureFormat;
import java.io.IOException;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.packs.resources.ResourceManager;

/**
 * FACADE ReloadableTexture: applies a {@link TextureContents} by creating a recorded GpuTexture labelled with the
 * texture id (the name RecPass/WorldDrawList resolve to Horizon's atlas sprite). The image is not uploaded to a GPU.
 */
public abstract class ReloadableTexture extends AbstractTexture {
    private static final Set<String> LOGGED = ConcurrentHashMap.newKeySet();
    private final ResourceLocation resourceId;

    public ReloadableTexture(ResourceLocation resourceId) {
        this.resourceId = resourceId;
    }

    public ResourceLocation resourceId() {
        return this.resourceId;
    }

    public void apply(TextureContents contents) {
        try {
            if (contents != null) {
                this.doLoad(contents.image(), contents.blur(), contents.clamp());
            } else {
                this.doLoad(null, false, false);
            }
        } catch (Throwable t) {
            this.logOnce(t);
        } finally {
            if (contents != null) {
                try { contents.close(); } catch (Throwable ignored) {}
            }
        }
    }

    /** Creates (or replaces) the recorded texture for the image; keeps {@code texture} non-null once called. */
    public void doLoad(NativeImage image, boolean blur, boolean clamp) {
        int w = image != null ? Math.max(1, image.getWidth()) : 1;
        int h = image != null ? Math.max(1, image.getHeight()) : 1;
        try {
            GpuTexture old = this.texture;
            GpuTexture created = RenderSystem.getDevice().createTexture(() -> this.label(), TextureFormat.RGBA8, w, h, 1);
            if (created != null) {
                this.texture = created;
                this.defaultBlur = blur;
                this.setClamp(clamp);
                this.setFilter(blur, false);
            }
            if (old != null && old != created) {
                try { old.close(); } catch (Throwable ignored) {}
            }
        } catch (Throwable t) {
            this.logOnce(t);
        }
    }

    private String label() {
        return this.resourceId != null ? this.resourceId.toString() : "horizon-texture";
    }

    private void logOnce(Throwable t) {
        if (LOGGED.size() < 200 && LOGGED.add("reload:" + this.resourceId)) {
            System.out.println("[horizon-java-host] texture " + this.resourceId + " failed: " + t);
        }
    }

    public abstract TextureContents loadContents(ResourceManager resourceManager) throws IOException;
}
