package net.minecraft.client.renderer.texture;

import java.util.HashMap;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.packs.resources.ResourceManager;

/**
 * FACADE TextureManager: loads mod textures on first use (see {@link SimpleTexture}) and caches them by
 * ResourceLocation. MaLiLib/MiniHUD ask for a texture through {@code getTexture(id)} and then use its recorded
 * GpuTexture; {@code register}/{@code registerAndLoad} keep vanilla's semantics.
 */
public class TextureManager implements AutoCloseable {
    private static final Set<String> LOGGED = ConcurrentHashMap.newKeySet();
    public static final ResourceLocation INTENTIONAL_MISSING_TEXTURE = ResourceLocation.withDefaultNamespace("missingno");
    private final Map<ResourceLocation, AbstractTexture> byPath = new HashMap<>();

    public TextureManager() {}

    public TextureManager(ResourceManager resourceManager) {}

    public synchronized void register(ResourceLocation id, AbstractTexture texture) {
        if (id == null || texture == null) return;
        AbstractTexture old = this.byPath.put(id, texture);
        if (old != null && old != texture) {
            try { old.close(); } catch (Throwable ignored) {}
        }
    }

    public synchronized void registerAndLoad(ResourceLocation id, ReloadableTexture texture) {
        if (id == null || texture == null) return;
        try {
            texture.apply(texture.loadContents(null));
        } catch (Throwable t) {
            logOnce(id, t);
            try { texture.apply(TextureContents.createMissing()); } catch (Throwable ignored) {}
        }
        this.register(id, texture);
    }

    public synchronized void registerForNextReload(ResourceLocation id) {
        if (id == null) return;
        this.registerAndLoad(id, new SimpleTexture(id));
    }

    public synchronized AbstractTexture getTexture(ResourceLocation id) {
        if (id == null) return null;
        AbstractTexture texture = this.byPath.get(id);
        if (texture != null) {
            if (texture instanceof ReloadableTexture reloadable && reloadable.getTexture() == null) {
                try {
                    reloadable.apply(reloadable.loadContents(null));
                } catch (Throwable t) {
                    logOnce(id, t);
                    try { reloadable.apply(TextureContents.createMissing()); } catch (Throwable ignored) {}
                }
            }
            return texture;
        }
        SimpleTexture created = new SimpleTexture(id);
        this.registerAndLoad(id, created);
        return created;
    }

    public void tick() {}

    public void dumpAllSheets(java.nio.file.Path path) {}

    public synchronized void release(ResourceLocation id) {
        if (id == null) return;
        AbstractTexture old = this.byPath.remove(id);
        if (old != null) {
            try { old.close(); } catch (Throwable ignored) {}
        }
    }

    @Override public synchronized void close() {
        for (AbstractTexture texture : this.byPath.values()) {
            try { texture.close(); } catch (Throwable ignored) {}
        }
        this.byPath.clear();
    }

    private static void logOnce(ResourceLocation id, Throwable t) {
        String key = String.valueOf(id);
        if (LOGGED.size() < 200 && LOGGED.add(key)) {
            System.out.println("[horizon-java-host] texture " + key + " failed: " + t);
        }
    }
}
