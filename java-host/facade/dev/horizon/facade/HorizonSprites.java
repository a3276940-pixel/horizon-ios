package dev.horizon.facade;

import java.util.HashMap;
import java.util.Map;

/**
 * Static registry of Horizon's shared block/GUI atlas sprite rectangles, filled from Rust through
 * {@code Bridge.setSprites} (the Java side of the host's sprite table).
 *
 * <p>Every sprite id is mapped to {@code float[6] {u0, v0, u1, v1, pixelWidth, pixelHeight}} where the
 * UVs are in Horizon's shared atlas space and pixelWidth/pixelHeight are the sprite's texture pixels.
 * Ids are looked up raw first and then in normalized form: {@code minecraft:block/stone},
 * {@code block/stone}, {@code minecraft:textures/block/stone.png}, {@code block/stone.png},
 * {@code minihud:misc/x}, {@code minihud:textures/misc/x.png}, {@code horizon/white} and
 * {@code horizon:white} all reach the same entry. {@code horizon:white} and {@code horizon/white} are
 * aliases of each other.
 */
public final class HorizonSprites {
    private static final String WHITE_ID = "horizon:white";
    private static final String WHITE_PATH = "horizon/white";
    private static volatile Maps HOLDER = new Maps(new HashMap<>(), new HashMap<>());

    private HorizonSprites() {}

    /** Replaces the whole sprite table atomically. Each id owns six floats in {@code rects}. */
    public static void set(String[] ids, float[] rects) {
        if (ids == null || rects == null) return;
        int count = Math.min(ids.length, rects.length / 6);
        Map<String, float[]> raw = new HashMap<>(Math.max(16, count * 2));
        Map<String, float[]> normalized = new HashMap<>(Math.max(16, count * 2));
        for (int i = 0; i < count; i++) {
            String id = ids[i];
            if (id == null || id.isEmpty()) continue;
            int o = i * 6;
            float u0 = rects[o];
            float v0 = rects[o + 1];
            float u1 = rects[o + 2];
            float v1 = rects[o + 3];
            float width = rects[o + 4];
            float height = rects[o + 5];
            if (!Float.isFinite(u0) || !Float.isFinite(v0) || !Float.isFinite(u1) || !Float.isFinite(v1)
                || !Float.isFinite(width) || !Float.isFinite(height)) {
                continue;
            }
            float[] rect = new float[]{u0, v0, u1, v1, width, height};
            raw.put(id, rect);
            String key = normalize(id);
            if (key != null && !key.isEmpty()) {
                normalized.put(key, rect);
                if (WHITE_ID.equals(key)) {
                    normalized.put(WHITE_PATH, rect);
                } else if (WHITE_PATH.equals(key)) {
                    normalized.put(WHITE_ID, rect);
                }
            }
        }
        HOLDER = new Maps(raw, normalized);
    }

    /** The sprite rect for {@code id}, or null when the atlas has no such sprite. */
    public static float[] lookup(String id) {
        if (id == null || id.isEmpty()) return null;
        Maps maps = HOLDER;
        float[] rect = maps.normalized.get(id);
        if (rect != null) return rect;
        String key = normalize(id);
        if (key != null && !key.isEmpty()) {
            rect = maps.normalized.get(key);
            if (rect != null) return rect;
        }
        return maps.raw.get(id);
    }

    /** The sprite rect for {@code id}, falling back to Horizon's white sprite, else null. */
    public static float[] lookupOrWhite(String id) {
        float[] rect = lookup(id);
        if (rect != null) return rect;
        rect = lookup(WHITE_PATH);
        if (rect != null) return rect;
        return lookup(WHITE_ID);
    }

    private static String normalize(String id) {
        if (id == null) return null;
        String s = id.trim();
        if (s.isEmpty()) return "";
        String namespace;
        String path;
        int colon = s.indexOf(':');
        if (colon >= 0) {
            namespace = colon > 0 ? s.substring(0, colon) : "minecraft";
            path = colon + 1 < s.length() ? s.substring(colon + 1) : "";
        } else {
            namespace = "minecraft";
            path = s;
        }
        while (path.startsWith("/")) path = path.substring(1);
        if (path.startsWith("textures/")) path = path.substring("textures/".length());
        if (path.endsWith(".png")) path = path.substring(0, path.length() - ".png".length());
        return "minecraft".equals(namespace) ? path : namespace + ":" + path;
    }

    private static final class Maps {
        final Map<String, float[]> raw;
        final Map<String, float[]> normalized;

        Maps(Map<String, float[]> raw, Map<String, float[]> normalized) {
            this.raw = raw;
            this.normalized = normalized;
        }
    }
}
