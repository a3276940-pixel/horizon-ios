package dev.horizon.host;

import dev.horizon.facade.HorizonCreativeTabs;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import net.minecraft.client.gui.screens.inventory.CreativeModeInventoryScreen;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentContents;
import net.minecraft.network.chat.contents.TranslatableContents;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.CreativeModeTab;
import net.minecraft.world.item.CreativeModeTabs;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;

/**
 * Smoke-test / diagnostics probes for the creative tab model. Every method returns a single line;
 * failures are caught and reported as {@code ok=false ...} / {@code error: ...}.
 */
public final class HorizonCreativeProbe {
    private HorizonCreativeProbe() {}

    private static String horizon$titleKey(Component name) {
        if (name == null) return "";
        try {
            ComponentContents contents = name.getContents();
            if (contents instanceof TranslatableContents translatable) {
                String key = translatable.getKey();
                return key == null ? "" : key;
            }
            String text = name.getString();
            return text == null ? "" : text;
        } catch (Throwable ignored) {
            return "";
        }
    }

    private static String horizon$idOf(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return "";
        Item item = stack.getItem();
        if (item == null) return "";
        return item.horizonId == null ? "" : item.horizonId.toLowerCase(java.util.Locale.ROOT);
    }

    /**
     * Creative tab model probe: synthetic 14-tab fixture, op_blocks gating by permissions, the
     * registry + ItemScroller-style stream/buildContents path, the search tab, and the creative
     * screen helpers (isInventoryOpen, tab count, search filtering). Restores the previous feed.
     */
    public static String probeCreativeTabs() {
        List<HorizonCreativeTabs.TabDef> savedDefs = HorizonCreativeTabs.horizon$currentDefs();
        boolean savedPerms = HorizonCreativeTabs.horizon$hasPermissions();
        try {
            HorizonCreativeTabs.horizon$defineDefaultTabs();
            int allTabs = CreativeModeTabs.allTabs().size();
            boolean tabsCountOk = allTabs == 14;
            CreativeModeTabs.validate();

            CreativeModeTab opTab = null;
            CreativeModeTab searchTab = null;
            for (CreativeModeTab tab : CreativeModeTabs.allTabs()) {
                if (tab == null) continue;
                String key = horizon$titleKey(tab.getDisplayName());
                if ("itemGroup.op".equals(key)) opTab = tab;
                if (tab.getType() == CreativeModeTab.Type.SEARCH) searchTab = tab;
            }
            boolean opFound = opTab != null;

            // permissions off: op_blocks is built empty and excluded from tabs()
            List<CreativeModeTab> visibleFalse = CreativeModeTabs.tabs();
            boolean opHidden = opTab != null && !visibleFalse.contains(opTab) && !opTab.hasAnyItems();

            // registry + ItemScroller-style sorting-category build (stream over the registry)
            int registryCount = 0;
            boolean registryKeysOk = true;
            boolean sawOpKey = false;
            CreativeModeTab.ItemDisplayParameters paramsFalse =
                new CreativeModeTab.ItemDisplayParameters(null, false, null);
            int categoryTabs = 0;
            int categoryWithItems = 0;
            int sortingItems = 0;
            java.util.Iterator<?> registryIterator = BuiltInRegistries.CREATIVE_MODE_TAB.stream().iterator();
            while (registryIterator.hasNext()) {
                Object value = registryIterator.next();
                if (!(value instanceof CreativeModeTab tab)) {
                    registryKeysOk = false;
                    continue;
                }
                registryCount++;
                ResourceLocation key = BuiltInRegistries.CREATIVE_MODE_TAB.getKey(tab);
                String keyString = key == null ? "" : key.toString();
                if (!keyString.startsWith("minecraft:")) registryKeysOk = false;
                if ("minecraft:op_blocks".equals(keyString)) sawOpKey = true;
                if (tab.getType() == CreativeModeTab.Type.CATEGORY) {
                    categoryTabs++;
                    tab.buildContents(paramsFalse);
                    Collection<ItemStack> items = tab.hasAnyItems()
                        ? tab.getDisplayItems() : tab.getSearchTabDisplayItems();
                    if (items != null && !items.isEmpty()) categoryWithItems++;
                    sortingItems += items == null ? 0 : items.size();
                }
            }
            boolean registryOk = registryCount == 14 && registryKeysOk && sawOpKey;
            boolean sortingOk = categoryTabs == 11 && categoryWithItems == 10 && sortingItems > 0;

            // permissions on: op_blocks fills and enters tabs()
            HorizonCreativeTabs.setPermissions(true);
            List<CreativeModeTab> visibleTrue = CreativeModeTabs.tabs();
            boolean opVisible = opTab != null && visibleTrue.contains(opTab) && opTab.hasAnyItems();
            boolean visibleGrew = visibleTrue.size() == visibleFalse.size() + 1;
            boolean registryStillOk = true;
            int registryAfter = 0;
            java.util.Iterator<?> afterIterator = BuiltInRegistries.CREATIVE_MODE_TAB.stream().iterator();
            while (afterIterator.hasNext()) {
                afterIterator.next();
                registryAfter++;
            }
            if (registryAfter != 14) registryStillOk = false;

            // back off: op_blocks hidden again
            HorizonCreativeTabs.setPermissions(false);
            boolean opHiddenAgain = opTab != null
                && !CreativeModeTabs.tabs().contains(opTab) && !opTab.hasAnyItems();

            boolean searchOk = searchTab != null
                && searchTab == CreativeModeTabs.searchTab()
                && searchTab.getType() == CreativeModeTab.Type.SEARCH
                && searchTab.hasAnyItems()
                && searchTab.getDisplayItems() != null && !searchTab.getDisplayItems().isEmpty()
                && searchTab.getSearchTabDisplayItems() != null && !searchTab.getSearchTabDisplayItems().isEmpty();

            // screen probes against the fed model
            Player player = Bridge.mc != null ? Bridge.mc.player : null;
            CreativeModeInventoryScreen screen = new CreativeModeInventoryScreen(player);
            int screenTabCount = screen.horizon$tabCount();
            boolean screenTabsOk = screenTabCount == visibleFalse.size() && screenTabCount > 0
                && screen.horizon$tabName(0) != null && !screen.horizon$tabName(0).isEmpty();
            boolean invOpen = screen.isInventoryOpen();
            screen.horizon$selectTab(0);
            boolean invAfterOther = screen.isInventoryOpen();
            int inventoryIndex = -1;
            int searchIndex = -1;
            for (int i = 0; i < visibleFalse.size(); i++) {
                CreativeModeTab tab = visibleFalse.get(i);
                if (tab == null) continue;
                if (tab.getType() == CreativeModeTab.Type.INVENTORY) inventoryIndex = i;
                if (tab.getType() == CreativeModeTab.Type.SEARCH) searchIndex = i;
            }
            boolean invToggleOk = false;
            if (inventoryIndex >= 0) {
                screen.horizon$selectTab(inventoryIndex);
                invToggleOk = screen.isInventoryOpen();
            }
            boolean searchFilterOk = false;
            int beforeSearch = 0;
            int afterSearch = 0;
            int allSearch = 0;
            int diamondCount = 0;
            if (searchIndex >= 0) {
                screen.horizon$selectTab(searchIndex);
                allSearch = screen.horizon$visibleCount();
                screen.horizon$setSearch("diamond");
                diamondCount = screen.horizon$visibleCount();
                boolean idsOk = true;
                CreativeModeInventoryScreen.ItemPickerMenu menu = screen.getMenu();
                if (menu != null && menu.items != null) {
                    for (int i = 0; i < menu.items.size(); i++) {
                        ItemStack stack = menu.items.get(i);
                        if (!horizon$idOf(stack).contains("diamond")) {
                            idsOk = false;
                            break;
                        }
                    }
                } else {
                    idsOk = false;
                }
                screen.horizon$setSearch("");
                int restored = screen.horizon$visibleCount();
                searchFilterOk = allSearch > 0 && diamondCount > 0 && diamondCount <= allSearch
                    && idsOk && restored == allSearch;
            }
            screen.horizon$selectTab(0);
            beforeSearch = screen.horizon$visibleCount();
            screen.horizon$setSearch("cobble");
            afterSearch = screen.horizon$visibleCount();
            boolean buildingFilterOk = beforeSearch > 0 && afterSearch == 1;
            boolean slotsOk = screen.getMenu() != null && screen.getMenu().slots != null
                && screen.getMenu().slots.size() == (player != null ? 54 : 45);
            boolean screenOk = invOpen && !invAfterOther && invToggleOk && screenTabsOk
                && buildingFilterOk && searchFilterOk && slotsOk;

            boolean ok = tabsCountOk && opFound && opHidden && opVisible && visibleGrew
                && opHiddenAgain && registryOk && registryStillOk && sortingOk
                && searchOk && screenOk;
            return (ok ? "ok=true" : "ok=false")
                + " tabs=" + allTabs
                + " opHidden=" + opHidden
                + " opVisible=" + opVisible
                + " registry=" + registryOk
                + " search=" + searchOk
                + " invOpen=" + invOpen
                + " visible=" + visibleFalse.size() + "/" + visibleTrue.size()
                + " sorting=" + sortingOk
                + " screen=" + screenOk
                + " slotList=" + (screen.getMenu() == null || screen.getMenu().slots == null
                    ? -1 : screen.getMenu().slots.size())
                + " building=" + beforeSearch + "/" + afterSearch
                + " searchItems=" + allSearch + "/" + diamondCount;
        } catch (Throwable t) {
            return "ok=false error=" + t;
        } finally {
            try {
                HorizonCreativeTabs.horizon$restore(savedDefs, savedPerms);
            } catch (Throwable ignored) {
                // best-effort restore
            }
        }
    }

    /** Registry/lookup probe: keys, getOptional lookup, default/search tab metadata. */
    public static String probeCreativeTabRegistry() {
        try {
            CreativeModeTabs.horizon$bootstrap();
            List<CreativeModeTab> all = CreativeModeTabs.allTabs();
            int registryCount = 0;
            boolean keysOk = true;
            java.util.Iterator<?> iterator = BuiltInRegistries.CREATIVE_MODE_TAB.stream().iterator();
            while (iterator.hasNext()) {
                Object value = iterator.next();
                if (!(value instanceof CreativeModeTab tab)) {
                    keysOk = false;
                    continue;
                }
                registryCount++;
                ResourceLocation key = BuiltInRegistries.CREATIVE_MODE_TAB.getKey(tab);
                if (key == null || !"minecraft".equals(key.getNamespace())) keysOk = false;
            }
            ResourceLocation buildingId = ResourceLocation.tryParse("minecraft:building_blocks");
            @SuppressWarnings("rawtypes")
            java.util.Optional optional = BuiltInRegistries.CREATIVE_MODE_TAB.getOptional(buildingId);
            Object found = optional == null ? null : optional.orElse(null);
            boolean lookupOk = found != null && found == all.get(0);
            ResourceLocation key0 = BuiltInRegistries.CREATIVE_MODE_TAB.getKey(all.get(0));
            boolean key0Ok = key0 != null && "minecraft:building_blocks".equals(key0.toString());
            boolean metadataOk = all.size() == 14
                && "itemGroup.buildingBlocks".equals(horizon$titleKey(all.get(0).getDisplayName()))
                && all.get(0).row() == 0 && all.get(0).column() == 0
                && all.get(6).getType() == CreativeModeTab.Type.SEARCH
                && all.get(13).getType() == CreativeModeTab.Type.INVENTORY
                && CreativeModeTabs.searchTab() == all.get(6)
                && CreativeModeTabs.getDefaultTab() == all.get(0);
            boolean ok = registryCount == 14 && keysOk && lookupOk && key0Ok && metadataOk;
            return (ok ? "ok=true" : "ok=false")
                + " count=" + registryCount
                + " keys=" + keysOk
                + " lookup=" + lookupOk
                + " key0=" + key0
                + " metadata=" + metadataOk;
        } catch (Throwable t) {
            return "ok=false error=" + t;
        }
    }

    /**
     * Optional Tweakeroo probe: calls CreativeExtraItems.setCreativeExtraItems(List<String>) with the
     * op tab's item ids when the mod's class is present, checking that it can iterate our
     * CreativeModeTabs.allTabs() and match the itemGroup.op display name. Restores the feed.
     */
    public static String probeCreativeExtraItems() {
        List<HorizonCreativeTabs.TabDef> savedDefs = HorizonCreativeTabs.horizon$currentDefs();
        boolean savedPerms = HorizonCreativeTabs.horizon$hasPermissions();
        boolean available = false;
        boolean called = false;
        boolean opFound = false;
        try {
            HorizonCreativeTabs.horizon$defineDefaultTabs();
            HorizonCreativeTabs.setPermissions(true);
            CreativeModeTab opTab = null;
            for (CreativeModeTab tab : CreativeModeTabs.allTabs()) {
                if (tab != null && "itemGroup.op".equals(horizon$titleKey(tab.getDisplayName()))) opTab = tab;
            }
            opFound = opTab != null;
            Class<?> extraItems = null;
            try {
                extraItems = Class.forName("fi.dy.masa.tweakeroo.util.CreativeExtraItems");
            } catch (Throwable ignored) {
                extraItems = null;
            }
            if (extraItems != null) {
                available = true;
                List<String> opItemIds = new ArrayList<>();
                if (opTab != null && opTab.getDisplayItems() != null) {
                    for (ItemStack stack : opTab.getDisplayItems()) {
                        String id = horizon$idOf(stack);
                        if (!id.isEmpty()) opItemIds.add(id);
                    }
                }
                for (Method method : extraItems.getDeclaredMethods()) {
                    if (!"setCreativeExtraItems".equals(method.getName()) || method.getParameterCount() != 1) continue;
                    if (!List.class.isAssignableFrom(method.getParameterTypes()[0])) continue;
                    if (!Modifier.isStatic(method.getModifiers())) continue;
                    method.setAccessible(true);
                    method.invoke(null, opItemIds);
                    called = true;
                    break;
                }
            }
            boolean ok = opFound && (!available || called);
            return (ok ? "ok=true" : "ok=false")
                + " tweakeroo=" + available
                + " called=" + called
                + " opTab=" + opFound
                + " opItems=" + (opTab == null || opTab.getDisplayItems() == null ? 0 : opTab.getDisplayItems().size());
        } catch (Throwable t) {
            return "ok=false error=" + t;
        } finally {
            try {
                HorizonCreativeTabs.horizon$restore(savedDefs, savedPerms);
            } catch (Throwable ignored) {
                // best-effort restore
            }
        }
    }
}
