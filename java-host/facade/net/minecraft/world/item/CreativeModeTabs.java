package net.minecraft.world.item;

import dev.horizon.facade.HorizonCreativeTabs;
import dev.horizon.facade.HorizonItems;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Supplier;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.Registry;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.flag.FeatureFlagSet;

/**
 * FACADE CreativeModeTabs: the 14 vanilla creative tabs in registration order, registered in
 * {@link BuiltInRegistries#CREATIVE_MODE_TAB}. Tab objects are stable; their items come from
 * {@link HorizonCreativeTabs} and their contents are rebuilt by {@link #tryRebuildTabContents}.
 */
public class CreativeModeTabs {
    private static final ResourceKey<Registry<CreativeModeTab>> CREATIVE_TAB_REGISTRY_KEY =
        ResourceKey.createRegistryKey(ResourceLocation.withDefaultNamespace("creative_mode_tab"));

    public static final ResourceKey<CreativeModeTab> BUILDING_BLOCKS = createKey("building_blocks");
    public static final ResourceKey<CreativeModeTab> COLORED_BLOCKS = createKey("colored_blocks");
    public static final ResourceKey<CreativeModeTab> NATURAL_BLOCKS = createKey("natural_blocks");
    public static final ResourceKey<CreativeModeTab> FUNCTIONAL_BLOCKS = createKey("functional_blocks");
    public static final ResourceKey<CreativeModeTab> REDSTONE_BLOCKS = createKey("redstone_blocks");
    public static final ResourceKey<CreativeModeTab> HOTBAR = createKey("hotbar");
    public static final ResourceKey<CreativeModeTab> SEARCH = createKey("search");
    public static final ResourceKey<CreativeModeTab> TOOLS_AND_UTILITIES = createKey("tools_and_utilities");
    public static final ResourceKey<CreativeModeTab> COMBAT = createKey("combat");
    public static final ResourceKey<CreativeModeTab> FOOD_AND_DRINKS = createKey("food_and_drinks");
    public static final ResourceKey<CreativeModeTab> INGREDIENTS = createKey("ingredients");
    public static final ResourceKey<CreativeModeTab> SPAWN_EGGS = createKey("spawn_eggs");
    public static final ResourceKey<CreativeModeTab> OP_BLOCKS = createKey("op_blocks");
    public static final ResourceKey<CreativeModeTab> INVENTORY = createKey("inventory");

    private static final List<CreativeModeTab> ALL_TABS = new ArrayList<>();
    private static final Map<String, CreativeModeTab> BY_ID = new LinkedHashMap<>();
    private static CreativeModeTab DEFAULT_TAB;
    private static CreativeModeTab SEARCH_TAB;
    private static boolean horizon$bootstrapped;
    private static boolean horizon$bootstrapping;
    private static CreativeModeTab.ItemDisplayParameters horizon$lastParameters;

    static {
        horizon$bootstrap();
    }

    private static ResourceKey<CreativeModeTab> createKey(String name) {
        return ResourceKey.create(CREATIVE_TAB_REGISTRY_KEY, ResourceLocation.withDefaultNamespace(name));
    }

    /** Creates and registers the 14 fixed tab objects once. Safe to call repeatedly or re-entrantly. */
    public static void horizon$bootstrap() {
        if (horizon$bootstrapped || horizon$bootstrapping) return;
        horizon$bootstrapping = true;
        try {
            ALL_TABS.clear();
            BY_ID.clear();
            DEFAULT_TAB = null;
            SEARCH_TAB = null;
            for (int i = 0; i < HorizonCreativeTabs.TAB_IDS.length; i++) {
                String fullId = HorizonCreativeTabs.TAB_IDS[i];
                int kind = HorizonCreativeTabs.TAB_KINDS[i];
                int flags = HorizonCreativeTabs.TAB_FLAGS[i];
                CreativeModeTab.Row row = HorizonCreativeTabs.TAB_ROWS[i] == 0
                    ? CreativeModeTab.Row.TOP : CreativeModeTab.Row.BOTTOM;
                final String fillId = fullId;
                CreativeModeTab.Builder builder = CreativeModeTab.builder(row, HorizonCreativeTabs.TAB_COLUMNS[i])
                    .title(Component.translatable(HorizonCreativeTabs.TAB_TITLES[i]))
                    .icon(iconSupplier(HorizonCreativeTabs.TAB_ICONS[i]))
                    .displayItems((parameters, output) -> HorizonCreativeTabs.horizon$fillTab(fillId, parameters, output))
                    .type(HorizonCreativeTabs.horizon$typeOf(kind));
                if ((flags & HorizonCreativeTabs.FLAG_HIDE_TITLE) != 0) builder.hideTitle();
                if ((flags & HorizonCreativeTabs.FLAG_NO_SCROLL) != 0) builder.noScrollBar();
                if ((flags & HorizonCreativeTabs.FLAG_ALIGNED_RIGHT) != 0) builder.alignedRight();
                CreativeModeTab tab = builder.build();
                ALL_TABS.add(tab);
                BY_ID.put(fullId, tab);
                if (kind == HorizonCreativeTabs.KIND_SEARCH) SEARCH_TAB = tab;
                if ("minecraft:building_blocks".equals(fullId)) DEFAULT_TAB = tab;
                try {
                    BuiltInRegistries.horizon$setCreativeModeTab(fullId, tab);
                } catch (Throwable ignored) {
                    // registry unavailable: tabs still work through allTabs()
                }
            }
            horizon$bootstrapped = true;
        } finally {
            horizon$bootstrapping = false;
        }
    }

    private static Supplier<ItemStack> iconSupplier(String iconItemId) {
        return () -> {
            try {
                Item item = HorizonItems.horizon$find(iconItemId);
                return item == null ? ItemStack.EMPTY : new ItemStack(item, 1);
            } catch (Throwable ignored) {
                return ItemStack.EMPTY;
            }
        };
    }

    /** All 14 registered tabs (including empty/operator-gated ones), in vanilla registration order. */
    public static List<CreativeModeTab> allTabs() {
        horizon$bootstrap();
        if (horizon$lastParameters == null) {
            try {
                tryRebuildTabContents(null, HorizonCreativeTabs.horizon$hasPermissions(), null);
            } catch (Throwable ignored) {
                // callers can still inspect metadata even if content building failed
            }
        }
        return Collections.unmodifiableList(ALL_TABS);
    }

    /** Visible tabs: category tabs with items plus the non-category tabs (op_blocks drops out without permissions). */
    public static List<CreativeModeTab> tabs() {
        horizon$bootstrap();
        List<CreativeModeTab> visible = new ArrayList<>();
        for (CreativeModeTab tab : ALL_TABS) {
            if (tab != null && tab.shouldDisplay()) visible.add(tab);
        }
        return Collections.unmodifiableList(visible);
    }

    public static CreativeModeTab getDefaultTab() {
        horizon$bootstrap();
        return DEFAULT_TAB;
    }

    public static CreativeModeTab searchTab() {
        horizon$bootstrap();
        return SEARCH_TAB;
    }

    public static Map<String, CreativeModeTab> horizon$tabsById() {
        horizon$bootstrap();
        return Collections.unmodifiableMap(BY_ID);
    }

    public static boolean horizon$hasPermissions() {
        return HorizonCreativeTabs.horizon$hasPermissions();
    }

    public static void horizon$setPermissions(boolean value) {
        HorizonCreativeTabs.setPermissions(value);
    }

    public static boolean horizon$hasBuiltContents() {
        return horizon$lastParameters != null;
    }

    public static void horizon$invalidate() {
        horizon$lastParameters = null;
    }

    /** Rebuilds every tab's contents when the feature flags/permissions/holders changed. */
    public static void tryRebuildTabContents(FeatureFlagSet enabledFeatures, boolean hasPermissions,
                                             HolderLookup.Provider holders) {
        horizon$bootstrap();
        if (horizon$lastParameters != null
            && !horizon$lastParameters.needsUpdate(enabledFeatures, hasPermissions, holders)) {
            return;
        }
        buildAllTabContents(new CreativeModeTab.ItemDisplayParameters(enabledFeatures, hasPermissions, holders));
    }

    /** Rebuilds all tab contents with the given parameters; fills the search tab from the other tabs when empty. */
    public static void buildAllTabContents(CreativeModeTab.ItemDisplayParameters parameters) {
        horizon$bootstrap();
        CreativeModeTab.ItemDisplayParameters params = parameters != null ? parameters
            : new CreativeModeTab.ItemDisplayParameters(null, HorizonCreativeTabs.horizon$hasPermissions(), null);
        for (CreativeModeTab tab : ALL_TABS) {
            if (tab != null) tab.buildContents(params);
        }
        if (SEARCH_TAB != null && SEARCH_TAB.getDisplayItems().isEmpty()) {
            for (CreativeModeTab tab : ALL_TABS) {
                if (tab == null || tab == SEARCH_TAB) continue;
                if (tab.getType() == CreativeModeTab.Type.SEARCH) continue;
                SEARCH_TAB.horizon$appendDisplayItems(tab.getSearchTabDisplayItems());
            }
        }
        horizon$lastParameters = params;
    }

    /** Consistency check for the built-in tab set; throws IllegalStateException on a broken setup. */
    public static void validate() {
        horizon$bootstrap();
        if (ALL_TABS.size() != 14) {
            throw new IllegalStateException("creative tabs: expected 14 tabs, got " + ALL_TABS.size());
        }
        List<String> seen = new ArrayList<>();
        for (CreativeModeTab tab : ALL_TABS) {
            if (tab == null) throw new IllegalStateException("creative tabs: null tab");
            if (tab.getDisplayName() == null) throw new IllegalStateException("creative tabs: tab without display name");
            if (tab.getType() == null) throw new IllegalStateException("creative tabs: tab without type");
            String key = BuiltInRegistries.CREATIVE_MODE_TAB.getKey(tab) == null
                ? null : BuiltInRegistries.CREATIVE_MODE_TAB.getKey(tab).toString();
            if (key != null) {
                if (seen.contains(key)) throw new IllegalStateException("creative tabs: duplicate registry key " + key);
                seen.add(key);
            }
        }
        if (DEFAULT_TAB == null) throw new IllegalStateException("creative tabs: no default tab");
        if (SEARCH_TAB == null || SEARCH_TAB.getType() != CreativeModeTab.Type.SEARCH) {
            throw new IllegalStateException("creative tabs: search tab missing or mistyped");
        }
        int registryCount = 0;
        java.util.Iterator<?> iterator = BuiltInRegistries.CREATIVE_MODE_TAB.stream().iterator();
        while (iterator.hasNext()) {
            iterator.next();
            registryCount++;
        }
        if (registryCount < ALL_TABS.size()) {
            throw new IllegalStateException("creative tabs: registry has " + registryCount + " of " + ALL_TABS.size());
        }
    }
}
