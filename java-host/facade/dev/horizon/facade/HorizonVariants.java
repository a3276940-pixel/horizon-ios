package dev.horizon.facade;

import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.core.ClientAsset;
import net.minecraft.core.Holder;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.animal.CatVariant;
import net.minecraft.world.entity.animal.ChickenVariant;
import net.minecraft.world.entity.animal.CowVariant;
import net.minecraft.world.entity.animal.PigVariant;
import net.minecraft.world.entity.animal.frog.FrogVariant;
import net.minecraft.world.entity.animal.wolf.WolfVariant;
import net.minecraft.world.entity.decoration.PaintingVariant;
import net.minecraft.world.entity.npc.VillagerProfession;
import net.minecraft.world.entity.npc.VillagerType;
import net.minecraft.world.entity.variant.ModelAndTexture;
import net.minecraft.world.entity.variant.SpawnPrioritySelectors;

/**
 * FACADE data-driven variant holders: stable keyed {@link Holder.Reference} instances per registry id,
 * created on demand in the vanilla variant order used by Horizon's world snapshot.
 *
 * <p>Vanilla's variant registries are data-driven; the facade does not run the registry loader, so
 * this helper synthesizes the same variant records/texture paths as the vanilla defaults and caches
 * one {@code Holder.Reference} per id. Variant ids from the snapshot are accepted in short form
 * ({@code tabby}), namespaced form ({@code minecraft:tabby}) or path form ({@code minecraft:cat/tabby});
 * {@link #normalize(String)} strips everything up to the last slash.
 */
public final class HorizonVariants {
    public static final String[] CAT_VARIANTS = {
        "tabby", "black", "red", "siamese", "british_shorthair", "calico", "persian",
        "ragdoll", "white", "jellie", "all_black"
    };
    public static final String[] WOLF_VARIANTS = {
        "pale", "spotted", "snowy", "black", "ashen", "rusty", "woods", "chestnut", "striped"
    };
    public static final String[] FROG_VARIANTS = {"temperate", "warm", "cold"};
    public static final String[] CLIMATE_VARIANTS = {"temperate", "warm", "cold"};
    /** Rust VILLAGER_TYPES order from the snapshot; index 0 = plains. Not vanilla registry ids. */
    public static final String[] VILLAGER_TYPES = {"plains", "desert", "jungle", "savanna", "snow", "swamp", "taiga"};
    /** Vanilla profession order; index 0 = none, 1 = armorer ... 14 = weaponsmith. */
    public static final String[] VILLAGER_PROFESSIONS = {
        "none", "armorer", "butcher", "cartographer", "cleric", "farmer", "fisherman", "fletcher",
        "leatherworker", "librarian", "mason", "nitwit", "shepherd", "toolsmith", "weaponsmith"
    };

    private static final Map<String, Holder.Reference<CatVariant>> CATS = new ConcurrentHashMap<>();
    private static final Map<String, Holder.Reference<WolfVariant>> WOLVES = new ConcurrentHashMap<>();
    private static final Map<String, Holder.Reference<FrogVariant>> FROGS = new ConcurrentHashMap<>();
    private static final Map<String, Holder.Reference<PigVariant>> PIGS = new ConcurrentHashMap<>();
    private static final Map<String, Holder.Reference<CowVariant>> COWS = new ConcurrentHashMap<>();
    private static final Map<String, Holder.Reference<ChickenVariant>> CHICKENS = new ConcurrentHashMap<>();
    private static final Map<String, Holder.Reference<PaintingVariant>> PAINTINGS = new ConcurrentHashMap<>();
    private static final Map<String, Holder.Reference<VillagerType>> VILLAGER_TYPE_HOLDERS = new ConcurrentHashMap<>();
    private static final Map<String, Holder.Reference<VillagerProfession>> VILLAGER_PROFESSION_HOLDERS = new ConcurrentHashMap<>();

    private HorizonVariants() {}

    /** Strips namespace/prefix folders, extension and case: {@code minecraft:cat/tabby} -> {@code tabby}. */
    public static String normalize(String id) {
        if (id == null) return "";
        String s = id.trim().toLowerCase(Locale.ROOT);
        if (s.isEmpty()) return "";
        int colon = s.indexOf(':');
        if (colon >= 0) s = s.substring(colon + 1);
        while (s.startsWith("/")) s = s.substring(1);
        int slash = s.lastIndexOf('/');
        if (slash >= 0) s = s.substring(slash + 1);
        if (s.endsWith(".png")) s = s.substring(0, s.length() - 4);
        if (s.startsWith("textures/")) s = s.substring("textures/".length());
        return s;
    }

    /** Full vanilla-style registry key for a variant name. */
    @SuppressWarnings({"unchecked", "rawtypes"})
    public static <T> ResourceKey<T> variantKey(String registryPath, String name) {
        ResourceKey registryKey = ResourceKey.createRegistryKey(ResourceLocation.withDefaultNamespace(registryPath));
        return (ResourceKey<T>) ResourceKey.create(registryKey, ResourceLocation.withDefaultNamespace(name));
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static <T> Holder.Reference<T> keyedHolder(String registryPath, String name, T value) {
        ResourceKey registryKey = ResourceKey.createRegistryKey(ResourceLocation.withDefaultNamespace(registryPath));
        ResourceKey key = ResourceKey.create(registryKey, ResourceLocation.withDefaultNamespace(name));
        return new Holder.Reference<>(key, value);
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static <T> Holder.Reference<T> keyedHolder(String registryPath, ResourceLocation location, T value) {
        ResourceKey registryKey = ResourceKey.createRegistryKey(ResourceLocation.withDefaultNamespace(registryPath));
        ResourceKey key = ResourceKey.create(registryKey, location);
        return new Holder.Reference<>(key, value);
    }

    private static String nameOr(String id, String[] known, int index) {
        String name = normalize(id);
        if (name.isEmpty() && known != null && known.length > 0) {
            int i = index;
            if (i < 0 || i >= known.length) i = 0;
            name = known[i];
        }
        return name;
    }

    // ---- cat ----

    public static Holder.Reference<CatVariant> catVariant(String id) {
        return catVariant(id, 0);
    }

    public static Holder.Reference<CatVariant> catVariant(String id, int fallbackIndex) {
        String name = nameOr(id, CAT_VARIANTS, fallbackIndex);
        if (name.isEmpty()) name = CAT_VARIANTS[0];
        final String n = name;
        return CATS.computeIfAbsent(n, key -> {
            ClientAsset asset = new ClientAsset(ResourceLocation.withDefaultNamespace("entity/cat/" + key));
            return keyedHolder("cat_variant", key, new CatVariant(asset, SpawnPrioritySelectors.EMPTY));
        });
    }

    public static Holder.Reference<CatVariant> catVariantById(int index) {
        return catVariant("", index);
    }

    // ---- wolf ----

    public static Holder.Reference<WolfVariant> wolfVariant(String id, int fallbackIndex) {
        String name = nameOr(id, WOLF_VARIANTS, fallbackIndex);
        if (name.isEmpty()) name = WOLF_VARIANTS[0];
        final String n = name;
        return WOLVES.computeIfAbsent(n, key ->
            keyedHolder("wolf_variant", key, new WolfVariant(makeWolfAssets(key), SpawnPrioritySelectors.EMPTY)));
    }

    public static Holder.Reference<WolfVariant> wolfVariantById(int index) {
        return wolfVariant("", index);
    }

    public static WolfVariant.AssetInfo makeWolfAssets(String name) {
        String normalized = normalize(name);
        if (normalized.isEmpty() || "pale".equals(normalized)) {
            return new WolfVariant.AssetInfo(
                new ClientAsset(ResourceLocation.withDefaultNamespace("entity/wolf/wolf")),
                new ClientAsset(ResourceLocation.withDefaultNamespace("entity/wolf/wolf_tame")),
                new ClientAsset(ResourceLocation.withDefaultNamespace("entity/wolf/wolf_angry")));
        }
        String stem = "entity/wolf/wolf_" + normalized;
        return new WolfVariant.AssetInfo(
            new ClientAsset(ResourceLocation.withDefaultNamespace(stem)),
            new ClientAsset(ResourceLocation.withDefaultNamespace(stem + "_tame")),
            new ClientAsset(ResourceLocation.withDefaultNamespace(stem + "_angry")));
    }

    // ---- frog ----

    public static Holder.Reference<FrogVariant> frogVariant(String id, int fallbackIndex) {
        String name = nameOr(id, FROG_VARIANTS, fallbackIndex);
        if (name.isEmpty()) name = FROG_VARIANTS[0];
        final String n = name;
        return FROGS.computeIfAbsent(n, key -> {
            ClientAsset asset = new ClientAsset(
                ResourceLocation.withDefaultNamespace("frog/" + key),
                ResourceLocation.withDefaultNamespace("textures/entity/frog/" + key + "_frog.png"));
            return keyedHolder("frog_variant", key, new FrogVariant(asset, SpawnPrioritySelectors.EMPTY));
        });
    }

    public static Holder.Reference<FrogVariant> frogVariantById(int index) {
        return frogVariant("", index);
    }

    // ---- pig / cow / chicken ----

    public static Holder.Reference<PigVariant> pigVariant(String id, int fallbackIndex) {
        String name = nameOr(id, CLIMATE_VARIANTS, fallbackIndex);
        if (name.isEmpty()) name = CLIMATE_VARIANTS[0];
        final String n = name;
        return PIGS.computeIfAbsent(n, key -> {
            PigVariant.ModelType model = "cold".equals(key) ? PigVariant.ModelType.COLD : PigVariant.ModelType.NORMAL;
            ClientAsset asset = new ClientAsset(ResourceLocation.withDefaultNamespace("entity/pig/" + key + "_pig"));
            return keyedHolder("pig_variant", key,
                new PigVariant(new ModelAndTexture<>(model, asset), SpawnPrioritySelectors.EMPTY));
        });
    }

    public static Holder.Reference<PigVariant> pigVariantById(int index) {
        return pigVariant("", index);
    }

    public static Holder.Reference<CowVariant> cowVariant(String id, int fallbackIndex) {
        String name = nameOr(id, CLIMATE_VARIANTS, fallbackIndex);
        if (name.isEmpty()) name = CLIMATE_VARIANTS[0];
        final String n = name;
        return COWS.computeIfAbsent(n, key -> {
            CowVariant.ModelType model = "cold".equals(key) ? CowVariant.ModelType.COLD
                : ("warm".equals(key) ? CowVariant.ModelType.WARM : CowVariant.ModelType.NORMAL);
            ClientAsset asset = new ClientAsset(ResourceLocation.withDefaultNamespace("entity/cow/" + key + "_cow"));
            return keyedHolder("cow_variant", key,
                new CowVariant(new ModelAndTexture<>(model, asset), SpawnPrioritySelectors.EMPTY));
        });
    }

    public static Holder.Reference<CowVariant> cowVariantById(int index) {
        return cowVariant("", index);
    }

    public static Holder.Reference<ChickenVariant> chickenVariant(String id, int fallbackIndex) {
        String name = nameOr(id, CLIMATE_VARIANTS, fallbackIndex);
        if (name.isEmpty()) name = CLIMATE_VARIANTS[0];
        final String n = name;
        return CHICKENS.computeIfAbsent(n, key -> {
            ChickenVariant.ModelType model = "cold".equals(key)
                ? ChickenVariant.ModelType.COLD : ChickenVariant.ModelType.NORMAL;
            ClientAsset asset = new ClientAsset(ResourceLocation.withDefaultNamespace("entity/chicken/" + key + "_chicken"));
            return keyedHolder("chicken_variant", key,
                new ChickenVariant(new ModelAndTexture<>(model, asset), SpawnPrioritySelectors.EMPTY));
        });
    }

    public static Holder.Reference<ChickenVariant> chickenVariantById(int index) {
        return chickenVariant("", index);
    }

    // ---- painting ----

    public static Holder.Reference<PaintingVariant> paintingVariant(String id) {
        ResourceLocation location = null;
        if (id != null && !id.trim().isEmpty()) {
            try {
                location = ResourceLocation.tryParse(id.trim());
            } catch (Throwable ignored) {
                location = null;
            }
        }
        if (location == null) location = ResourceLocation.withDefaultNamespace("kebab");
        final ResourceLocation loc = location;
        final String cacheKey = loc.toString();
        return PAINTINGS.computeIfAbsent(cacheKey, key -> {
            PaintingVariant variant = new PaintingVariant(1, 1, loc, Optional.empty(), Optional.empty());
            return keyedHolder("painting_variant", loc, variant);
        });
    }

    // ---- villager ----

    public static Holder.Reference<VillagerType> villagerType(String id) {
        String name = nameOr(id, VILLAGER_TYPES, 0);
        if (name.isEmpty()) name = VILLAGER_TYPES[0];
        final String n = name;
        return VILLAGER_TYPE_HOLDERS.computeIfAbsent(n, key ->
            keyedHolder("villager_type", key, new VillagerType(key)));
    }

    public static Holder.Reference<VillagerType> villagerTypeByIndex(int index) {
        int i = index;
        if (i < 0 || i >= VILLAGER_TYPES.length) i = 0;
        return villagerType(VILLAGER_TYPES[i]);
    }

    public static Holder.Reference<VillagerProfession> villagerProfession(String id) {
        String name = nameOr(id, VILLAGER_PROFESSIONS, 0);
        if (name.isEmpty()) name = VILLAGER_PROFESSIONS[0];
        final String n = name;
        return VILLAGER_PROFESSION_HOLDERS.computeIfAbsent(n, key ->
            keyedHolder("villager_profession", key, new VillagerProfession(key)));
    }

    public static Holder.Reference<VillagerProfession> villagerProfessionByIndex(int index) {
        int i = index;
        if (i < 0 || i >= VILLAGER_PROFESSIONS.length) i = 0;
        return villagerProfession(VILLAGER_PROFESSIONS[i]);
    }
}
