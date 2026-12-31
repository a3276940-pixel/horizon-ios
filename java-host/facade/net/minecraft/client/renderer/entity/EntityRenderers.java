package net.minecraft.client.renderer.entity;

import dev.horizon.facade.HorizonEntities;
import java.util.HashMap;
import java.util.Map;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.renderer.entity.player.PlayerRenderer;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.decoration.ItemFrame;

/**
 * FACADE EntityRenderers: the per-EntityType renderer provider registry. A generic fallback
 * provider is registered for every known entity type and dedicated providers override the
 * special types.
 */
public final class EntityRenderers {
    public static final Map<EntityType<?>, EntityRendererProvider<?>> PROVIDERS = new HashMap<>();
    public static final Map<EntityType<?>, EntityRendererProvider<?>> PLAYER_PROVIDERS = new HashMap<>();
    private static boolean defaultsRegistered;

    private EntityRenderers() {}

    private static <T extends Entity> EntityRendererProvider<T> provider(EntityRendererProvider<T> provider) {
        return provider;
    }

    private static EntityType<?> entityType(String id) {
        try {
            EntityType<?> existing = EntityType.byString(id).orElse(null);
            if (existing != null) return existing;
            return HorizonEntities.type(id);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static void register(Map<EntityType<?>, EntityRendererProvider<?>> map, String id,
                                 EntityRendererProvider<?> provider) {
        EntityType<?> type = entityType(id);
        if (type != null && provider != null) map.put(type, provider);
    }

    private static synchronized void ensureDefaults() {
        if (defaultsRegistered) return;
        defaultsRegistered = true;
        // Generic fallback for every currently registered entity type.
        try {
            for (Object value : (Iterable<?>) BuiltInRegistries.ENTITY_TYPE) {
                if (!(value instanceof EntityType<?> type)) continue;
                PROVIDERS.putIfAbsent(type, fallbackProvider(type));
            }
        } catch (Throwable ignored) {
            // the registry is best-effort here; the dispatcher still falls back per entity class
        }
        // Player renderers.
        EntityType<?> playerType = entityType("minecraft:player");
        if (playerType != null) {
            PLAYER_PROVIDERS.put(playerType, provider(ctx -> new PlayerRenderer(ctx, false)));
        }
        // Special entity renderers.
        register(PROVIDERS, "minecraft:item", provider(ctx -> new ItemEntityRenderer(ctx)));
        register(PROVIDERS, "minecraft:item_frame", provider(ctx -> new ItemFrameRenderer<ItemFrame>(ctx)));
        register(PROVIDERS, "minecraft:glow_item_frame", provider(ctx -> new ItemFrameRenderer<ItemFrame>(ctx)));
        register(PROVIDERS, "minecraft:painting", provider(ctx -> new PaintingRenderer(ctx)));
        register(PROVIDERS, "minecraft:armor_stand", provider(ctx -> new ArmorStandRenderer(ctx)));
        register(PROVIDERS, "minecraft:experience_orb", provider(ctx -> new ExperienceOrbRenderer(ctx)));
        register(PROVIDERS, "minecraft:falling_block", provider(ctx -> new FallingBlockRenderer(ctx)));
        register(PROVIDERS, "minecraft:boat", provider(ctx -> new BoatRenderer(ctx)));
        register(PROVIDERS, "minecraft:chest_boat", provider(ctx -> new BoatRenderer(ctx, true)));
        register(PROVIDERS, "minecraft:raft", provider(ctx -> new BoatRenderer(ctx)));
        register(PROVIDERS, "minecraft:chest_raft", provider(ctx -> new BoatRenderer(ctx, true)));
        register(PROVIDERS, "minecraft:minecart", provider(ctx -> new MinecartRenderer(ctx)));
        register(PROVIDERS, "minecraft:chest_minecart", provider(ctx -> new MinecartRenderer(ctx)));
        register(PROVIDERS, "minecraft:hopper_minecart", provider(ctx -> new MinecartRenderer(ctx)));
        register(PROVIDERS, "minecraft:furnace_minecart", provider(ctx -> new MinecartRenderer(ctx)));
        register(PROVIDERS, "minecraft:tnt_minecart", provider(ctx -> new MinecartRenderer(ctx)));
        register(PROVIDERS, "minecraft:command_block_minecart", provider(ctx -> new MinecartRenderer(ctx)));
        register(PROVIDERS, "minecraft:spawner_minecart", provider(ctx -> new MinecartRenderer(ctx)));
        register(PROVIDERS, "minecraft:tnt", provider(ctx -> new TntRenderer(ctx)));
        register(PROVIDERS, "minecraft:arrow", provider(ctx -> new ArrowRenderer(ctx)));
        register(PROVIDERS, "minecraft:spectral_arrow", provider(ctx -> new SpectralArrowRenderer(ctx)));
        register(PROVIDERS, "minecraft:trident", provider(ctx -> new ThrownTridentRenderer(ctx)));
        register(PROVIDERS, "minecraft:snowball", provider(ctx -> new ThrownItemRenderer(ctx)));
        register(PROVIDERS, "minecraft:egg", provider(ctx -> new ThrownItemRenderer(ctx)));
        register(PROVIDERS, "minecraft:ender_pearl", provider(ctx -> new ThrownItemRenderer(ctx)));
        register(PROVIDERS, "minecraft:experience_bottle", provider(ctx -> new ThrownItemRenderer(ctx)));
        register(PROVIDERS, "minecraft:potion", provider(ctx -> new ThrownItemRenderer(ctx)));
        register(PROVIDERS, "minecraft:end_crystal", provider(ctx -> new EndCrystalRenderer(ctx)));
        register(PROVIDERS, "minecraft:leash_knot", provider(ctx -> new LeashKnotRenderer(ctx)));
        register(PROVIDERS, "minecraft:firework_rocket", provider(ctx -> new FireworkEntityRenderer(ctx)));
        register(PROVIDERS, "minecraft:wind_charge", provider(ctx -> new WindChargeRenderer(ctx)));
        register(PROVIDERS, "minecraft:breeze_wind_charge", provider(ctx -> new WindChargeRenderer(ctx)));
        register(PROVIDERS, "minecraft:fishing_bobber", provider(ctx -> new FishingHookRenderer(ctx)));
        register(PROVIDERS, "minecraft:evoker_fangs", provider(ctx -> new EvokerFangsRenderer(ctx)));
        register(PROVIDERS, "minecraft:lightning_bolt", provider(ctx -> new LightningBoltRenderer(ctx)));
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static EntityRendererProvider<?> fallbackProvider(EntityType<?> type) {
        return (EntityRendererProvider) (EntityRendererProvider<Entity>) ctx -> (EntityRenderer) defaultRendererFor(type, ctx);
    }

    @SuppressWarnings("unchecked")
    private static EntityRenderer<?, ?> defaultRendererFor(EntityType<?> type, EntityRendererProvider.Context context) {
        if (type != null && type.getBaseClass() != null && LivingEntity.class.isAssignableFrom(type.getBaseClass())) {
            return new GenericLivingRenderer(context);
        }
        return new NoopRenderer(context);
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static EntityRenderer<?, ?> instantiate(EntityRendererProvider<?> provider, EntityRendererProvider.Context context) {
        if (provider == null) return null;
        try {
            return ((EntityRendererProvider) provider).create(context);
        } catch (Throwable ignored) {
            return null;
        }
    }

    public static Map<EntityType<?>, EntityRenderer<?, ?>> createEntityRenderers(EntityRendererProvider.Context context) {
        ensureDefaults();
        Map<EntityType<?>, EntityRenderer<?, ?>> renderers = new HashMap<>();
        for (Map.Entry<EntityType<?>, EntityRendererProvider<?>> entry : PROVIDERS.entrySet()) {
            EntityRenderer<?, ?> renderer = instantiate(entry.getValue(), context);
            if (renderer != null) renderers.put(entry.getKey(), renderer);
        }
        // Also expose the player renderer through the main map for state-based lookup (overrides the generic fallback).
        Map<EntityType<?>, EntityRenderer<?, ?>> players = createPlayerRenderers(context);
        for (Map.Entry<EntityType<?>, EntityRenderer<?, ?>> entry : players.entrySet()) {
            renderers.put(entry.getKey(), entry.getValue());
        }
        return renderers;
    }

    public static Map<EntityType<?>, EntityRenderer<?, ?>> createPlayerRenderers(EntityRendererProvider.Context context) {
        ensureDefaults();
        Map<EntityType<?>, EntityRenderer<?, ?>> renderers = new HashMap<>();
        for (Map.Entry<EntityType<?>, EntityRendererProvider<?>> entry : PLAYER_PROVIDERS.entrySet()) {
            EntityRenderer<?, ?> renderer = instantiate(entry.getValue(), context);
            if (renderer != null) renderers.put(entry.getKey(), renderer);
        }
        return renderers;
    }

    public static void validateRegistrations() {
        ensureDefaults();
        for (Map.Entry<EntityType<?>, EntityRendererProvider<?>> entry : PROVIDERS.entrySet()) {
            if (entry.getKey() == null || entry.getValue() == null) {
                throw new IllegalStateException("Invalid entity renderer registration: " + entry);
            }
        }
        for (Map.Entry<EntityType<?>, EntityRendererProvider<?>> entry : PLAYER_PROVIDERS.entrySet()) {
            if (entry.getKey() == null || entry.getValue() == null) {
                throw new IllegalStateException("Invalid player renderer registration: " + entry);
            }
        }
    }
}
