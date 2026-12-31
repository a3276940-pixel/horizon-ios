package dev.horizon.facade;

import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.level.block.entity.BlockEntityType;

/**
 * FACADE block entity type registry: one canonical {@link BlockEntityType} per registry id,
 * shared by {@code BlockEntityType.*} constants, {@code BuiltInRegistries.BLOCK_ENTITY_TYPE} and
 * the world snapshot's block entity type palette.
 */
public final class HorizonBlockEntities {
    private static final Map<String, BlockEntityType<?>> TYPES = new ConcurrentHashMap<>();
    private static volatile boolean initialized;

    private HorizonBlockEntities() {}

    /** Fills the facade's block entity type registry and {@code BlockEntityType.*} constants. */
    public static synchronized void init() {
        if (initialized) return;
        try {
            for (var f : BlockEntityType.class.getDeclaredFields()) {
                if (!java.lang.reflect.Modifier.isStatic(f.getModifiers()) || f.getType() != BlockEntityType.class) continue;
                String named = HorizonBlocks.namedField(f.getName());
                String id = "minecraft:" + named.toLowerCase(java.util.Locale.ROOT);
                BlockEntityType<?> type = type(id);
                f.setAccessible(true);
                if (f.get(null) == null) f.set(null, type);
            }
        } catch (Throwable t) {
            System.out.println("[horizon-java-host] could not fill BlockEntityType constants: " + t);
        }
        initialized = true;
    }

    /** The canonical type for {@code id}, creating and registering it on demand. */
    public static synchronized BlockEntityType<?> type(String id) {
        if (id == null || id.isEmpty()) id = "minecraft:unknown";
        BlockEntityType<?> existing = TYPES.get(id);
        if (existing != null) return existing;
        BlockEntityType<?> type = new BlockEntityType<>(id);
        TYPES.put(id, type);
        BuiltInRegistries.horizon$setBlockEntityType(id, type);
        return type;
    }

    public static String idOf(BlockEntityType<?> type) {
        return type != null ? type.horizon$id() : "minecraft:unknown";
    }
}
