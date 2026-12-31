package net.minecraft.client.renderer.texture;

import com.mojang.blaze3d.platform.NativeImage;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import net.fabricmc.loader.api.FabricLoader;
import net.fabricmc.loader.api.ModContainer;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.packs.resources.ResourceManager;

/**
 * FACADE SimpleTexture: loads {@code assets/<namespace>/<path>} from the mod jar that owns the namespace (or the
 * class loaders); the ResourceManager argument is ignored (it is null in the host). A missing texture falls back to
 * a blank image of the known expected size so MaLiLib's size-validation loop terminates.
 */
public class SimpleTexture extends ReloadableTexture {
    private static final Set<String> LOGGED = ConcurrentHashMap.newKeySet();
    /** Decoded images by resource path: RenderObjectVbo validates a bound texture by calling loadContents while binding. */
    private static final Map<String, NativeImage> CACHED = new ConcurrentHashMap<>();

    public SimpleTexture(ResourceLocation id) {
        super(id);
    }

    @Override
    public TextureContents loadContents(ResourceManager resourceManager) throws IOException {
        ResourceLocation id = this.resourceId();
        if (id == null) return TextureContents.createMissing();
        String namespace = id.getNamespace();
        String path = id.getPath();
        String resource = "assets/" + namespace + "/" + path;
        NativeImage cached = CACHED.get(resource);
        if (cached != null) return new TextureContents(cached);
        byte[] bytes = null;
        try {
            FabricLoader loader = FabricLoader.getInstance();
            if (loader != null) {
                try {
                    Optional<ModContainer> container = loader.getModContainer(namespace);
                    if (container.isPresent()) {
                        Optional<Path> found = container.get().findPath(resource);
                        if (found.isPresent()) {
                            try { bytes = Files.readAllBytes(found.get()); } catch (Throwable ignored) {}
                        }
                    }
                } catch (Throwable ignored) {}
                if (bytes == null) {
                    try {
                        for (ModContainer mod : loader.getAllMods()) {
                            if (mod == null) continue;
                            try {
                                for (Path root : mod.getRootPaths()) {
                                    if (root == null) continue;
                                    Path p = root.resolve(resource);
                                    if (Files.isRegularFile(p)) {
                                        try { bytes = Files.readAllBytes(p); } catch (Throwable ignored) {}
                                        if (bytes != null) break;
                                    }
                                }
                            } catch (Throwable ignored) {}
                            if (bytes != null) break;
                        }
                    } catch (Throwable ignored) {}
                }
            }
        } catch (Throwable ignored) {}
        if (bytes == null) bytes = readFrom(SimpleTexture.class.getClassLoader(), resource);
        if (bytes == null) bytes = readFrom(Thread.currentThread().getContextClassLoader(), resource);
        if (bytes == null) bytes = readFrom(ClassLoader.getSystemClassLoader(), resource);
        NativeImage image = null;
        if (bytes != null) {
            try {
                image = NativeImage.read(new ByteArrayInputStream(bytes));
            } catch (Throwable t) {
                logOnce(String.valueOf(id), "could not decode " + resource + " (" + t + ")");
            }
        } else {
            logOnce(String.valueOf(id), "missing " + resource);
        }
        if (image == null) {
            int size = 16;
            if ("minihud".equals(namespace) && "textures/misc/light_level_numbers.png".equals(path)) size = 256;
            image = new NativeImage(size, size, true);
        }
        NativeImage existing = CACHED.putIfAbsent(resource, image);
        return new TextureContents(existing != null ? existing : image);
    }

    private static byte[] readFrom(ClassLoader loader, String resource) {
        if (loader == null) return null;
        try (InputStream in = loader.getResourceAsStream(resource)) {
            if (in == null) return null;
            return in.readAllBytes();
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static void logOnce(String key, String message) {
        if (LOGGED.size() < 200 && LOGGED.add(key)) {
            System.out.println("[horizon-java-host] texture " + message);
        }
    }
}
