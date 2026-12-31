package dev.horizon.facade;

import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.MobCategory;

/**
 * FACADE entity type registry: one canonical {@link EntityType} per registry id, shared by
 * {@code EntityType.*} constants, {@code BuiltInRegistries.ENTITY_TYPE} and the world snapshot's
 * entity-type palette. Types referenced before the first snapshot get placeholder dimensions until
 * the snapshot configures them from {@code entity-types.json}.
 */
public final class HorizonEntities {
    private static final Map<String, EntityType<?>> TYPES = new ConcurrentHashMap<>();
    private static volatile boolean initialized;

    private HorizonEntities() {}

    /** Fills the facade's entity type registry and {@code EntityType.*} constants before mod initializers run. */
    public static synchronized void init() {
        if (initialized) return;
        try {
            for (Field f : EntityType.class.getDeclaredFields()) {
                if (!Modifier.isStatic(f.getModifiers()) || f.getType() != EntityType.class) continue;
                String named = HorizonBlocks.namedField(f.getName());
                String id = "minecraft:" + named.toLowerCase(Locale.ROOT);
                EntityType<?> type = type(id);
                f.setAccessible(true);
                if (f.get(null) == null) f.set(null, type);
            }
        } catch (Throwable t) {
            System.out.println("[horizon-java-host] could not fill EntityType constants: " + t);
        }
        initialized = true;
    }

    private static EntityType<?> create(String id) {
        EntityType<?> existing = TYPES.get(id);
        if (existing != null) return existing;
        EntityType<?> type = new EntityType<>();
        type.horizon$configure(id, 0.6F, 1.8F, 1.62F, MobCategory.MISC, false);
        TYPES.put(id, type);
        BuiltInRegistries.horizon$setEntityType(id, type);
        return type;
    }

    /** The canonical type for {@code id}, creating a placeholder (or registering an unknown kind) on demand. */
    public static synchronized EntityType<?> type(String id) {
        if (id == null || id.isEmpty()) id = "minecraft:unknown";
        return create(id);
    }

    /** Configures a type from the snapshot palette (or creates it if new) and registers it. */
    public static synchronized EntityType<?> configure(String id, float width, float height, float eyeHeight,
                                                       int category, boolean fireImmune) {
        if (id == null || id.isEmpty()) return null;
        EntityType<?> type = create(id);
        MobCategory cat = MobCategory.MISC;
        MobCategory[] values = MobCategory.values();
        if (category >= 0 && category < values.length) cat = values[category];
        type.horizon$configure(id, width, height, eyeHeight, cat, fireImmune);
        return type;
    }

    public static Optional<EntityType<?>> byString(String id) {
        if (id == null || id.isEmpty()) return Optional.empty();
        ResourceLocation rl = ResourceLocation.tryParse(id);
        if (rl == null) return Optional.empty();
        return Optional.ofNullable(TYPES.get(rl.toString()));
    }

    public static String idOf(EntityType<?> type) {
        return type != null ? type.horizon$id() : "minecraft:unknown";
    }
}
