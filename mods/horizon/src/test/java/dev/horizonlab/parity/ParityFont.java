package dev.horizonlab.parity;

import com.google.gson.JsonParser;
import com.mojang.blaze3d.font.GlyphProvider;
import com.mojang.serialization.JsonOps;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.font.FontSet;
import net.minecraft.client.gui.font.providers.GlyphProviderDefinition;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.server.packs.resources.ResourceManager;

/**
 * The vanilla default font's glyph metrics without a GPU: the `space` and
 * `include/default` providers of the client jar loaded by vanilla's own
 * provider definitions (BitmapProvider scans ascii.png etc. for advances).
 * Glyphs carry metrics only; nothing is stitched.
 */
public final class ParityFont {
    public static ResourceManager resources() throws Exception {
        return resources(Path.of("/nonexistent-horizon-assets"));
    }

    public static ResourceManager resources(Path assets) throws Exception {
        var method = net.minecraft.client.resources.ClientPackSource.class.getDeclaredMethod("createVanillaPackSource", Path.class);
        method.setAccessible(true);
        var pack = (net.minecraft.server.packs.VanillaPackResources) method.invoke(null, assets);
        return new MultiPackResourceManager(PackType.CLIENT_RESOURCES, List.of(pack));
    }

    public static Font create(ResourceManager resources) throws Exception {
        List<GlyphProvider.Conditional> providers = new ArrayList<>();
        for (String include : new String[] {"space", "default"}) {
            var id = ResourceLocation.withDefaultNamespace("font/include/" + include + ".json");
            try (var reader = new InputStreamReader(resources.open(id), StandardCharsets.UTF_8)) {
                var json = JsonParser.parseReader(reader).getAsJsonObject();
                for (var element : json.getAsJsonArray("providers")) {
                    var conditional = GlyphProviderDefinition.Conditional.CODEC.parse(JsonOps.INSTANCE, element).getOrThrow();
                    var loader = conditional.definition().unpack().left().orElseThrow();
                    providers.add(new GlyphProvider.Conditional(loader.load(resources), conditional.filter()));
                }
            }
        }
        return create(providers);
    }

    /** The full default font, including references and the external Unihex fallback. */
    public static Font createDefault(ResourceManager resources) throws Exception {
        List<GlyphProvider.Conditional> providers = new ArrayList<>();
        loadProviders(resources, ResourceLocation.withDefaultNamespace("default"), providers, new HashSet<>());
        return create(providers);
    }

    private static void loadProviders(ResourceManager resources, ResourceLocation font, List<GlyphProvider.Conditional> providers,
                                      Set<ResourceLocation> visiting) throws Exception {
        if (!visiting.add(font)) throw new IllegalArgumentException("Cyclic font reference: " + font);
        var file = font.withPath("font/" + font.getPath() + ".json");
        try (var reader = new InputStreamReader(resources.open(file), StandardCharsets.UTF_8)) {
            var json = JsonParser.parseReader(reader).getAsJsonObject();
            for (var element : json.getAsJsonArray("providers")) {
                var conditional = GlyphProviderDefinition.Conditional.CODEC.parse(JsonOps.INSTANCE, element).getOrThrow();
                if (!conditional.filter().apply(Set.of())) continue;
                var definition = conditional.definition().unpack();
                if (definition.left().isPresent()) {
                    providers.add(new GlyphProvider.Conditional(definition.left().orElseThrow().load(resources), conditional.filter()));
                } else {
                    loadProviders(resources, definition.right().orElseThrow().id(), providers, visiting);
                }
            }
        } finally {
            visiting.remove(font);
        }
    }

    private static Font create(List<GlyphProvider.Conditional> providers) {
        FontSet fontSet = new FontSet(null, ResourceLocation.withDefaultNamespace("default"));
        fontSet.reload(providers, Set.of());
        return new Font(font -> fontSet, false);
    }
}
