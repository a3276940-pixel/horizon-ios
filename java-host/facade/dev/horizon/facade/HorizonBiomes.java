package dev.horizon.facade;

import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.core.Holder;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.level.biome.Biome;

/**
 * FACADE biome identities for the ids in Horizon's world snapshot biome palette: one stable
 * {@link Biome} and keyed {@link Holder.Reference} per registry id, registered in the facade biome
 * registry so `level.registryAccess().lookupOrThrow(Registries.BIOME)` can resolve them.
 *
 * <p>Biome colours arrive through {@code Bridge.setBiomeColors}: either seven values per biome
 * ({@code grass, foliage, dry_foliage, water, sky, fog, water_fog}) or the legacy three
 * ({@code grass, foliage, water}), detected from the array length. They are stored by biome id and
 * applied to already-created biomes as well as biomes created afterwards. Biome climate (grass
 * modifier, base temperature, downfall) arrives through {@code Bridge.setBiomeClimate} the same way.
 */
public final class HorizonBiomes {
    private static final Map<String, Holder.Reference<Biome>> HOLDERS = new ConcurrentHashMap<>();
    private static final Map<String, int[]> COLORS = new ConcurrentHashMap<>();
    private static final Map<String, Climate> CLIMATE = new ConcurrentHashMap<>();
    /** Out-of-region/unloaded positions read this unkeyed placeholder (air-like). */
    private static final Holder.Reference<Biome> EMPTY = new Holder.Reference<>(null, new Biome(""));

    private HorizonBiomes() {}

    public static Holder.Reference<Biome> holder(String id) {
        return HOLDERS.computeIfAbsent(id, HorizonBiomes::create);
    }

    /** The biome for {@code id}, creating it on demand (registered in the facade biome registry). */
    public static Biome biome(String id) {
        if (id == null || id.isEmpty()) return null;
        Holder.Reference<Biome> holder = holder(id);
        return holder != null ? holder.value() : null;
    }

    private static Holder.Reference<Biome> create(String id) {
        Biome biome = new Biome(id);
        int[] colors = id == null ? null : COLORS.get(id);
        if (colors != null) applyColors(biome, colors);
        Climate climate = id == null ? null : CLIMATE.get(id);
        if (climate != null) biome.horizon$setClimate(climate.modifier, climate.temperature, climate.downfall);
        ResourceLocation location = ResourceLocation.tryParse(id);
        ResourceKey<Biome> key = location == null ? null : ResourceKey.create(Registries.BIOME, location);
        BuiltInRegistries.horizon$setBiome(id, biome);
        return new Holder.Reference<>(key, biome);
    }

    private static void applyColors(Biome biome, int[] colors) {
        if (biome == null || colors == null) return;
        if (colors.length >= 7) {
            biome.horizon$setColors(colors[0], colors[1], colors[2], colors[3]);
            biome.horizon$setEnvironment(colors[4], colors[5], colors[6]);
        } else if (colors.length >= 3) {
            biome.horizon$setColors(colors[0], colors[1], colors[2]);
        }
    }

    /**
     * Stores and applies biome colours. Either seven packed 0xRRGGBB values per id (grass, foliage,
     * dry foliage, water, sky, fog, water fog; zeros for absent environment colours) or the legacy
     * three (grass, foliage, water); the layout is detected from the array length. Empty ids are
     * skipped; lengths are clamped defensively.
     */
    public static void setColors(String[] ids, int[] colors) {
        if (ids == null || colors == null || ids.length == 0) return;
        boolean seven;
        if ((long) colors.length == (long) ids.length * 7L) {
            seven = true;
        } else if ((long) colors.length == (long) ids.length * 3L) {
            seven = false;
        } else {
            seven = (long) colors.length >= (long) ids.length * 7L;
        }
        int stride = seven ? 7 : 3;
        int count = Math.min(ids.length, colors.length / stride);
        for (int i = 0; i < count; i++) {
            String id = ids[i];
            if (id == null || id.isEmpty()) continue;
            int o = i * stride;
            int grass = colors[o] & 0xFFFFFF;
            int foliage = colors[o + 1] & 0xFFFFFF;
            int[] stored;
            if (seven) {
                int dry = colors[o + 2] & 0xFFFFFF;
                int water = colors[o + 3] & 0xFFFFFF;
                int sky = colors[o + 4] & 0xFFFFFF;
                int fog = colors[o + 5] & 0xFFFFFF;
                int waterFog = colors[o + 6] & 0xFFFFFF;
                stored = new int[]{grass, foliage, dry, water, sky, fog, waterFog};
            } else {
                int water = colors[o + 2] & 0xFFFFFF;
                stored = new int[]{grass, foliage, water};
            }
            COLORS.put(id, stored);
            Holder.Reference<Biome> holder = HOLDERS.get(id);
            if (holder != null && holder.value() != null) applyColors(holder.value(), stored);
        }
    }

    /**
     * Stores and applies biome climate (grass modifier 0..2, base temperature, downfall) per id in
     * {@code ids}. Null arrays or null/empty ids are skipped; lengths are clamped defensively.
     * Missing biomes are created on demand so later lookups see the same climate.
     */
    public static void setClimate(String[] ids, byte[] modifiers, float[] temperatures, float[] downfalls) {
        if (ids == null || modifiers == null || temperatures == null || downfalls == null) return;
        int count = Math.min(Math.min(ids.length, modifiers.length),
            Math.min(temperatures.length, downfalls.length));
        for (int i = 0; i < count; i++) {
            String id = ids[i];
            if (id == null || id.isEmpty()) continue;
            int modifier = modifiers[i] & 0xff;
            if (modifier > 2) modifier = 0;
            float temperature = Float.isFinite(temperatures[i]) ? temperatures[i] : 0.5F;
            float downfall = Float.isFinite(downfalls[i]) ? downfalls[i] : 0.5F;
            CLIMATE.put(id, new Climate(modifier, temperature, downfall));
            Holder.Reference<Biome> holder = holder(id);
            if (holder != null && holder.value() != null) {
                holder.value().horizon$setClimate(modifier, temperature, downfall);
            }
        }
    }

    public static Holder<Biome> empty() {
        return EMPTY;
    }

    private static final class Climate {
        final int modifier;
        final float temperature;
        final float downfall;

        Climate(int modifier, float temperature, float downfall) {
            this.modifier = modifier;
            this.temperature = temperature;
            this.downfall = downfall;
        }
    }
}
