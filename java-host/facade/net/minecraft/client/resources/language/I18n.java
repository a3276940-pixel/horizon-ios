package net.minecraft.client.resources.language;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;

/**
 * FACADE I18n: en_us strings of vanilla + every loaded mod (Horizon would pass its selected language).
 * Mod lang files are read straight from the mod jars through the Knot class loader.
 */
public class I18n {
    private static Map<String, String> table;

    private static synchronized Map<String, String> table() {
        if (table == null) {
            Map<String, String> t = new HashMap<>();
            for (var mod : net.fabricmc.loader.api.FabricLoader.getInstance().getAllMods()) {
                String id = mod.getMetadata().getId();
                mod.findPath("assets/" + id + "/lang/en_us.json").ifPresent(p -> load(t, p));
            }
            try (InputStream in = I18n.class.getResourceAsStream("/assets/minecraft/lang/en_us.json")) { if (in != null) load(t, in); } catch (Exception e) {}
            table = t;
        }
        return table;
    }
    private static void load(Map<String, String> t, java.nio.file.Path p) {
        try (InputStream in = java.nio.file.Files.newInputStream(p)) { load(t, in); } catch (Exception e) {}
    }
    private static void load(Map<String, String> t, InputStream in) {
        JsonObject o = JsonParser.parseReader(new InputStreamReader(in, StandardCharsets.UTF_8)).getAsJsonObject();
        for (var e : o.entrySet()) t.putIfAbsent(e.getKey(), e.getValue().getAsString());
    }

    public static String get(String key, Object... args) {
        String f = table().getOrDefault(key, key);
        try { return String.format(f, args); } catch (Exception e) { return "Format error: " + f; }
    }
    public static boolean exists(String key) { return table().containsKey(key); }
}
