package dev.horizonlab.parity;

import com.mojang.serialization.Lifecycle;
import net.minecraft.core.MappedRegistry;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistrationInfo;
import net.minecraft.core.component.DataComponentMap;
import net.minecraft.core.registries.Registries;
import net.minecraft.world.item.Item;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeGenerationSettings;
import net.minecraft.world.level.biome.BiomeSpecialEffects;
import net.minecraft.world.level.biome.Biomes;
import net.minecraft.world.level.biome.MobSpawnSettings;

/** What 1.21.5's API needs where 26.3's oracles used something newer. */
final class Compat1215 {
    private static final Object UNSAFE;
    private static final java.lang.reflect.Method PUT_OBJECT;
    private static final long ITEM_COMPONENTS_OFFSET;

    static {
        try {
            Class<?> unsafeClass = Class.forName("sun.misc.Unsafe");
            var theUnsafe = unsafeClass.getDeclaredField("theUnsafe");
            theUnsafe.setAccessible(true);
            UNSAFE = theUnsafe.get(null);
            PUT_OBJECT = unsafeClass.getMethod("putObject", Object.class, long.class, Object.class);
            var components = Item.class.getDeclaredField("components");
            components.setAccessible(true);
            ITEM_COMPONENTS_OFFSET = (Long) unsafeClass
                    .getMethod("objectFieldOffset", java.lang.reflect.Field.class)
                    .invoke(UNSAFE, components);
        } catch (ReflectiveOperationException e) {
            throw new ExceptionInInitializerError(e);
        }
    }

    private Compat1215() {}

    /**
     * 26.3's built-in holder component binding as 1.21.5 stores it: the item's
     * private final {@code components} map.
     */
    static void setItemComponents(Item item, DataComponentMap components) {
        try {
            PUT_OBJECT.invoke(UNSAFE, item, ITEM_COMPONENTS_OFFSET, components);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    /**
     * A biome registry holding only plains, for chunks whose biomes no oracle reads: 1.21.5's
     * ProtoChunk takes the biome registry where 26.3's takes a PalettedContainerFactory.
     */
    static Registry<Biome> plainsOnly() {
        var registry = new MappedRegistry<Biome>(Registries.BIOME, Lifecycle.stable());
        var effects = new BiomeSpecialEffects.Builder().fogColor(0).waterColor(0).waterFogColor(0).skyColor(0).build();
        var plains = new Biome.BiomeBuilder().hasPrecipitation(false).temperature(0.8f).downfall(0.4f)
                .specialEffects(effects).mobSpawnSettings(MobSpawnSettings.EMPTY)
                .generationSettings(BiomeGenerationSettings.EMPTY).build();
        registry.register(Biomes.PLAINS, plains, RegistrationInfo.BUILT_IN);
        return registry.freeze();
    }

    /**
     * 26.3's block bounce restitution as 1.21.5 hard-codes it: SlimeBlock and BedBlock's
     * updateEntityMovementAfterFallOn (1.0 and 0.66, times 0.8 for non-living entities).
     */
    static float bounceRestitution(net.minecraft.world.level.block.Block block) {
        if (block instanceof net.minecraft.world.level.block.SlimeBlock) return 1.0f;
        if (block instanceof net.minecraft.world.level.block.BedBlock) return 0.66f;
        return 0.0f;
    }

    /**
     * The attributes 26.x added, appended (after 1.21.5's, so its ids stay) with the defaults
     * that make 26.x's formulas 1.21.5's constants: drag and friction multipliers 1, no
     * bounce, the third-person camera at 4 blocks, name tags at their fixed distances, no
     * waypoints. Never synced: 1.21.5 servers don't know them.
     */
    static void addAttributes(com.google.gson.JsonArray defs) {
        String[][] extra = {
            {"minecraft:air_drag_modifier", "3ff0000000000000", "40a0000000000000"},
            {"minecraft:below_name_distance", "4024000000000000", "4080000000000000"},
            {"minecraft:bounciness", "0000000000000000", "3ff0000000000000"},
            {"minecraft:camera_distance", "4010000000000000", "4040000000000000"},
            {"minecraft:friction_modifier", "3ff0000000000000", "40a0000000000000"},
            {"minecraft:name_tag_distance", "4050000000000000", "4080000000000000"},
            {"minecraft:waypoint_transmit_range", "0000000000000000", "418c9c3800000000"},
            {"minecraft:waypoint_receive_range", "0000000000000000", "418c9c3800000000"},
        };
        for (String[] a : extra) {
            var d = new com.google.gson.JsonObject();
            d.addProperty("id", a[0]);
            d.addProperty("default", a[1]);
            d.addProperty("syncable", false);
            d.addProperty("min", "0000000000000000");
            d.addProperty("max", a[2]);
            defs.add(d);
        }
    }

    /** RepeatingPlacement.count, protected in 1.21.5. */
    static int count(net.minecraft.world.level.levelgen.placement.RepeatingPlacement placement, net.minecraft.util.RandomSource random, net.minecraft.core.BlockPos pos) {
        try {
            var m = net.minecraft.world.level.levelgen.placement.RepeatingPlacement.class.getDeclaredMethod("count", net.minecraft.util.RandomSource.class, net.minecraft.core.BlockPos.class);
            m.setAccessible(true);
            return (int) m.invoke(placement, random, pos);
        } catch (java.lang.reflect.InvocationTargetException e) {
            if (e.getCause() instanceof RuntimeException r) throw r;
            throw new IllegalStateException(e.getCause());
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    /**
     * 26.3's fall distance reduction (damage x (1 - r)) as 1.21.5's fallOn overrides scale it:
     * hay and honey causeFallDamage(d, 0.2), slime (0), beds super.fallOn(d * 0.5).
     */
    static float fallDistanceReduction(net.minecraft.world.level.block.Block block) {
        if (block instanceof net.minecraft.world.level.block.HayBlock
                || block instanceof net.minecraft.world.level.block.HoneyBlock) return 0.8f;
        if (block instanceof net.minecraft.world.level.block.SlimeBlock) return 1.0f;
        if (block instanceof net.minecraft.world.level.block.BedBlock) return 0.5f;
        return 0.0f;
    }
}
