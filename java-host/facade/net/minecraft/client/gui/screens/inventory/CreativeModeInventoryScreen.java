package net.minecraft.client.gui.screens.inventory;

import dev.horizon.facade.HorizonCreativeTabs;
import dev.horizon.facade.HorizonItems;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Locale;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.core.NonNullList;
import net.minecraft.network.chat.Component;
import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.CreativeModeTab;
import net.minecraft.world.item.CreativeModeTabs;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;

/**
 * FACADE CreativeModeInventoryScreen: Horizon draws its own creative inventory UI, so this screen is
 * the hook target for mods. It now uses the real {@link CreativeModeTabs}/{@link CreativeModeTab}
 * model (when {@link HorizonCreativeTabs#isFed()} or the synthetic fallback applies) while keeping the
 * old heuristic 5-tab picker when no creative feed has been loaded, so the existing probe and
 * search/select helpers stay stable. refreshSearchResults keeps the ItemPickerMenu.scrollTo call site
 * (Tweakeroo) and renderBg keeps the renderEntityInInventoryFollowsMouse call site (TweakerMore's
 * disableInventoryScreenPlayerModelRendering).
 */
public class CreativeModeInventoryScreen extends AbstractContainerScreen<CreativeModeInventoryScreen.ItemPickerMenu> {
    /** Tab labels shown by the legacy fallback picker (when no creative tab feed is loaded). */
    public static final String[] TABS = {"All", "Blocks", "Items", "Tools", "Food"};
    private static final int HORIZON_PANEL_WIDTH = 195;
    private static final int HORIZON_PANEL_HEIGHT = 166;
    private static final int HORIZON_TAB_MARGIN = 4;
    private static final int HORIZON_TAB_WIDTH = 36;
    private static final int HORIZON_TAB_HEIGHT = 14;
    private static final int HORIZON_TAB_STRIDE = 38;
    private static final int HORIZON_REAL_TAB_WIDTH = 18;
    private static final int HORIZON_REAL_TAB_HEIGHT = 11;
    private static final int HORIZON_REAL_TAB_STRIDE = 20;

    private static final String[] HORIZON_BLOCK_WORDS = {
        "planks", "log", "wood", "stone", "cobble", "ore", "glass", "wool", "concrete", "terracotta", "brick",
        "dirt", "sand", "gravel", "leaves", "slab", "stairs", "wall", "fence", "door", "trapdoor", "deepslate",
        "netherrack", "end_stone", "prismarine", "sandstone", "copper", "gold", "iron", "diamond", "emerald",
        "quartz"
    };
    private static final String[] HORIZON_ITEM_WORDS = {
        "ingot", "nugget", "gem", "dust", "stick", "apple", "bread", "coal", "charcoal", "book", "paper",
        "leather", "string", "feather", "bone", "gunpowder", "redstone", "glowstone", "blaze_rod", "ender_pearl",
        "diamond", "emerald", "quartz", "amethyst", "echo_shard"
    };
    private static final String[] HORIZON_TOOL_WORDS = {
        "sword", "pickaxe", "axe", "shovel", "hoe", "shears", "fishing_rod", "flint_and_steel", "bow",
        "crossbow", "arrow", "trident", "mace", "shield"
    };
    private static final String[] HORIZON_FOOD_WORDS = {
        "bread", "apple", "beef", "porkchop", "chicken", "mutton", "cod", "salmon", "potato", "carrot",
        "beetroot", "melon", "berry", "cookie", "cake", "stew", "soup", "pie", "rabbit", "kelp", "dried_kelp",
        "honey_bottle", "milk_bucket"
    };

    private int selectedTab;
    private String search = "";
    private float scroll;
    private List<ItemStack> allStacks = new ArrayList<>();

    public CreativeModeInventoryScreen(Player player) {
        super(new ItemPickerMenu(player), player != null ? player.getInventory() : null,
            Component.translatable("container.crafting"));
        this.imageWidth = HORIZON_PANEL_WIDTH;
        this.imageHeight = HORIZON_PANEL_HEIGHT;
        if (this.menu != null) this.allStacks = this.menu.allStacks;
        try {
            CreativeModeTabs.tryRebuildTabContents(null, HorizonCreativeTabs.horizon$hasPermissions(), null);
        } catch (Throwable ignored) {
            // creative tabs unavailable: fall back to the legacy picker
        }
        if (HorizonCreativeTabs.isFed()) {
            int inventory = this.horizon$indexOfType(CreativeModeTab.Type.INVENTORY);
            this.selectedTab = inventory >= 0 ? inventory : 0;
        } else {
            this.selectedTab = 0;
        }
        this.refreshSearchResults();
    }

    @Override protected void init() {
        super.init();
        try {
            CreativeModeTabs.tryRebuildTabContents(null, HorizonCreativeTabs.horizon$hasPermissions(), null);
        } catch (Throwable ignored) {
            // keep whatever contents are loaded
        }
        if (HorizonCreativeTabs.isFed()) {
            int inventory = this.horizon$indexOfType(CreativeModeTab.Type.INVENTORY);
            if (inventory >= 0) this.selectedTab = inventory;
        }
        int count = this.horizon$tabCount();
        if (count > 0 && this.selectedTab >= count) this.selectedTab = count - 1;
        if (this.selectedTab < 0) this.selectedTab = 0;
    }

    /** Minimal safe widget rebuild (vanilla Screen.rebuildWidgets target). */
    public void rebuildWidgets() {
        this.init();
    }

    @Override public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        this.renderBg(g, partialTick, mouseX, mouseY);
        super.render(g, mouseX, mouseY, partialTick);
    }

    /** Visible tabs from CreativeModeTabs when a creative feed is loaded, else null (legacy fallback). */
    private List<CreativeModeTab> horizon$visibleTabs() {
        if (!HorizonCreativeTabs.isFed()) return null;
        try {
            return CreativeModeTabs.tabs();
        } catch (Throwable ignored) {
            return List.of();
        }
    }

    private int horizon$indexOfType(CreativeModeTab.Type type) {
        List<CreativeModeTab> tabs = this.horizon$visibleTabs();
        if (tabs == null || type == null) return -1;
        for (int i = 0; i < tabs.size(); i++) {
            CreativeModeTab tab = tabs.get(i);
            if (tab != null && tab.getType() == type) return i;
        }
        return -1;
    }

    /** True when the selected tab is the real INVENTORY tab (needed by ItemScroller/Tweakeroo/TweakerMore). */
    public boolean isInventoryOpen() {
        List<CreativeModeTab> tabs = this.horizon$visibleTabs();
        if (tabs == null) return false;
        if (this.selectedTab < 0 || this.selectedTab >= tabs.size()) return false;
        CreativeModeTab tab = tabs.get(this.selectedTab);
        return tab != null && tab.getType() == CreativeModeTab.Type.INVENTORY;
    }

    /** Rebuilds menu.items from the selected tab and search text, then resets the scroll. */
    public void refreshSearchResults() {
        if (this.menu == null) return;
        this.menu.items.clear();
        String query = this.search == null ? "" : this.search.trim().toLowerCase(Locale.ROOT);
        if (HorizonCreativeTabs.isFed()) {
            try {
                CreativeModeTabs.tryRebuildTabContents(null, HorizonCreativeTabs.horizon$hasPermissions(), null);
            } catch (Throwable ignored) {
                // keep the previously built tab contents
            }
            List<CreativeModeTab> tabs = this.horizon$visibleTabs();
            if (tabs == null || tabs.isEmpty()) {
                this.allStacks = new ArrayList<>();
                this.menu.scrollTo(0.0F);
                this.scroll = 0.0F;
                return;
            }
            if (this.selectedTab < 0) this.selectedTab = 0;
            if (this.selectedTab >= tabs.size()) this.selectedTab = tabs.size() - 1;
            CreativeModeTab tab = tabs.get(this.selectedTab);
            Collection<ItemStack> source = tab != null ? tab.getDisplayItems() : null;
            if ((source == null || source.isEmpty()) && tab != null
                && tab.getType() == CreativeModeTab.Type.SEARCH) {
                source = tab.getSearchTabDisplayItems();
            }
            List<ItemStack> sourceList = new ArrayList<>();
            if (source != null) {
                for (ItemStack stack : source) {
                    if (stack == null || stack.isEmpty()) continue;
                    sourceList.add(stack);
                }
            }
            this.allStacks = sourceList;
            for (ItemStack stack : sourceList) {
                if (!this.horizon$matchesSearch(stack, query)) continue;
                this.menu.items.add(stack);
            }
        } else {
            List<ItemStack> source = this.menu.allStacks != null && !this.menu.allStacks.isEmpty()
                ? this.menu.allStacks : this.allStacks;
            this.allStacks = source;
            if (source != null) {
                for (ItemStack stack : source) {
                    if (stack == null || stack.isEmpty()) continue;
                    if (!this.horizon$matchesTab(stack, this.selectedTab)) continue;
                    if (!this.horizon$matchesSearch(stack, query)) continue;
                    this.menu.items.add(stack);
                }
            }
        }
        this.menu.scrollTo(0.0F);
        this.scroll = 0.0F;
    }

    /** Alias of {@link #refreshSearchResults()} kept for mods that call filter(). */
    public void filter() {
        this.refreshSearchResults();
    }

    private static String horizon$idOf(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return "";
        Item item = stack.getItem();
        if (item == null) return "";
        String id = item.horizonId;
        if (id == null) id = item.toString();
        return id == null ? "" : id.toLowerCase(Locale.ROOT);
    }

    private static String horizon$path(String id) {
        if (id == null) return "";
        int colon = id.indexOf(':');
        return colon >= 0 ? id.substring(colon + 1) : id;
    }

    private static boolean horizon$containsAny(String s, String[] words) {
        if (s == null || words == null) return false;
        for (String word : words) {
            if (word != null && !word.isEmpty() && s.contains(word)) return true;
        }
        return false;
    }

    private boolean horizon$matchesTab(ItemStack stack, int tab) {
        String id = horizon$idOf(stack);
        String path = horizon$path(id);
        switch (tab) {
            case 1:
                return horizon$containsAny(path, HORIZON_BLOCK_WORDS);
            case 2:
                return horizon$containsAny(path, HORIZON_ITEM_WORDS)
                    || (!horizon$containsAny(path, HORIZON_BLOCK_WORDS)
                        && !horizon$containsAny(path, HORIZON_TOOL_WORDS)
                        && !horizon$containsAny(path, HORIZON_FOOD_WORDS));
            case 3:
                return horizon$containsAny(path, HORIZON_TOOL_WORDS);
            case 4:
                return horizon$containsAny(path, HORIZON_FOOD_WORDS);
            case 0:
            default:
                return true;
        }
    }

    private boolean horizon$matchesSearch(ItemStack stack, String query) {
        if (query == null || query.isEmpty()) return true;
        String id = horizon$idOf(stack);
        if (id.contains(query)) return true;
        try {
            Component name = stack.getHoverName();
            if (name != null) {
                String text = name.getString();
                if (text != null && text.toLowerCase(Locale.ROOT).contains(query)) return true;
            }
        } catch (Throwable ignored) {
            // id match already checked
        }
        return false;
    }

    private int horizon$tabLeft(int index) {
        return this.leftPos + HORIZON_TAB_MARGIN + index * HORIZON_TAB_STRIDE;
    }

    private int horizon$tabTop() {
        return this.topPos + HORIZON_TAB_MARGIN;
    }

    private int horizon$realTabX(CreativeModeTab tab) {
        return this.leftPos + HORIZON_TAB_MARGIN + (Math.max(0, tab.column()) % 9) * HORIZON_REAL_TAB_STRIDE;
    }

    private int horizon$realTabY(CreativeModeTab tab) {
        return this.topPos + 2 + (tab.row() == 0 ? 0 : HORIZON_REAL_TAB_HEIGHT + 1);
    }

    @Override public void renderBg(GuiGraphics g, float partialTick, int mouseX, int mouseY) {
        if (g == null) return;
        try {
            int left = this.leftPos;
            int top = this.topPos;
            g.fill(left, top, left + HORIZON_PANEL_WIDTH, top + HORIZON_PANEL_HEIGHT, 0xFFC6C6C6);
            g.renderOutline(left, top, HORIZON_PANEL_WIDTH, HORIZON_PANEL_HEIGHT, 0xFF373737);
            List<CreativeModeTab> tabs = this.horizon$visibleTabs();
            if (tabs == null) {
                int tabTop = this.horizon$tabTop();
                for (int i = 0; i < TABS.length; i++) {
                    int tabX = this.horizon$tabLeft(i);
                    boolean selected = i == this.selectedTab;
                    g.fill(tabX, tabTop, tabX + HORIZON_TAB_WIDTH, tabTop + HORIZON_TAB_HEIGHT,
                        selected ? 0xFF9C9C9C : 0xFFB0B0B0);
                    g.fill(tabX, tabTop, tabX + HORIZON_TAB_WIDTH, tabTop + 1, selected ? 0xFFFFFFFF : 0xFF6E6E6E);
                    if (this.font != null) {
                        g.drawString(this.font, TABS[i], tabX + 2, tabTop + 3, selected ? 0xFFFFFF : 0x555555);
                    }
                }
            } else {
                for (int i = 0; i < tabs.size(); i++) {
                    CreativeModeTab tab = tabs.get(i);
                    if (tab == null) continue;
                    int tabX = this.horizon$realTabX(tab);
                    int tabY = this.horizon$realTabY(tab);
                    boolean selected = i == this.selectedTab;
                    g.fill(tabX, tabY, tabX + HORIZON_REAL_TAB_WIDTH, tabY + HORIZON_REAL_TAB_HEIGHT,
                        selected ? 0xFF9C9C9C : 0xFFB0B0B0);
                    g.fill(tabX, tabY, tabX + HORIZON_REAL_TAB_WIDTH, tabY + 1, selected ? 0xFFFFFFFF : 0xFF6E6E6E);
                    if (this.font != null) {
                        String label = tab.getDisplayName() == null ? "" : tab.getDisplayName().getString();
                        if (label == null) label = "";
                        if (label.length() > 2) label = label.substring(0, 2);
                        g.drawString(this.font, label, tabX + 2, tabY + 2, selected ? 0xFFFFFF : 0x555555);
                    }
                }
                CreativeModeTab selectedTab = this.selectedTab >= 0 && this.selectedTab < tabs.size()
                    ? tabs.get(this.selectedTab) : null;
                if (selectedTab != null && selectedTab.showTitle() && this.font != null) {
                    String title = selectedTab.getDisplayName() == null ? "" : selectedTab.getDisplayName().getString();
                    g.drawString(this.font, title == null ? "" : title, left + 8, top + 26, 0x404040);
                }
            }
            if (this.menu != null && this.menu.canScroll()) {
                int rows = Math.max(1, (this.menu.items.size() + 8) / 9);
                int barX = left + HORIZON_PANEL_WIDTH - 14;
                int barY = top + 36;
                int barHeight = 90;
                g.fill(barX, barY, barX + 6, barY + barHeight, 0xFF8B8B8B);
                int thumbHeight = Math.max(12, barHeight * 5 / Math.max(rows, 5));
                float maxScroll = Math.max(1.0F, (float) (rows - 5));
                int thumbY = barY + (int) ((barHeight - thumbHeight) * (this.menu.horizon$scroll() / maxScroll));
                g.fill(barX, thumbY, barX + 6, thumbY + thumbHeight, 0xFF3A3A3A);
            }
            int searchX = left + 8;
            int searchY = top + HORIZON_PANEL_HEIGHT - 14;
            g.fill(searchX, searchY, left + HORIZON_PANEL_WIDTH - 8, searchY + 12, 0xFF000000);
            if (this.font != null) {
                g.drawString(this.font, this.search == null ? "" : this.search, searchX + 2, searchY + 2, 0xFFFFFF);
            }
        } catch (Throwable ignored) {
            // never let the facade screen crash a mod's render hook
        }
        if (this.minecraft != null && this.minecraft.player != null) {
            // TweakerMore's disableInventoryScreenPlayerModelRendering wraps this call (INVOKE).
            InventoryScreen.renderEntityInInventoryFollowsMouse(g, this.leftPos + 88, this.topPos + 45,
                this.leftPos + 118, this.topPos + 75, 20, 0.0625F, mouseX, mouseY, this.minecraft.player);
        }
    }

    @Override public boolean mouseClicked(double mouseX, double mouseY, int button) {
        if (button == 0) {
            List<CreativeModeTab> tabs = this.horizon$visibleTabs();
            if (tabs != null) {
                for (int i = 0; i < tabs.size(); i++) {
                    CreativeModeTab tab = tabs.get(i);
                    if (tab == null) continue;
                    int tabX = this.horizon$realTabX(tab);
                    int tabY = this.horizon$realTabY(tab);
                    if (mouseX >= tabX && mouseX < tabX + HORIZON_REAL_TAB_WIDTH
                        && mouseY >= tabY && mouseY < tabY + HORIZON_REAL_TAB_HEIGHT) {
                        this.horizon$selectTab(i);
                        return true;
                    }
                }
            } else {
                int tabTop = this.horizon$tabTop();
                for (int i = 0; i < TABS.length; i++) {
                    int tabX = this.horizon$tabLeft(i);
                    if (mouseX >= tabX && mouseX < tabX + HORIZON_TAB_WIDTH
                        && mouseY >= tabTop && mouseY < tabTop + HORIZON_TAB_HEIGHT) {
                        this.horizon$selectTab(i);
                        return true;
                    }
                }
            }
        }
        return super.mouseClicked(mouseX, mouseY, button);
    }

    @Override public boolean mouseScrolled(double mouseX, double mouseY, double scrollX, double scrollY) {
        if (this.menu == null) return false;
        float delta = scrollY > 0.0D ? -1.0F : (scrollY < 0.0D ? 1.0F : 0.0F);
        if (delta != 0.0F) {
            this.menu.scrollTo(this.menu.horizon$scroll() + delta);
            this.scroll = this.menu.horizon$scroll();
        }
        return true;
    }

    @Override public boolean charTyped(char c, int modifiers) {
        if (c >= 32 && c != 127) {
            this.search = (this.search == null ? "" : this.search) + c;
            this.refreshSearchResults();
            return true;
        }
        return super.charTyped(c, modifiers);
    }

    @Override public boolean keyPressed(int keyCode, int scanCode, int modifiers) {
        if (keyCode == 259) { // backspace
            if (this.search != null && !this.search.isEmpty()) {
                this.search = this.search.substring(0, this.search.length() - 1);
                this.refreshSearchResults();
            }
            return true;
        }
        return super.keyPressed(keyCode, scanCode, modifiers);
    }

    /** Probe helper: sets the search text and refreshes the visible items. */
    public void horizon$setSearch(String s) {
        this.search = s == null ? "" : s;
        this.refreshSearchResults();
    }

    /** Probe helper: selects a tab (clamped to the visible tab range) and refreshes the visible items. */
    public void horizon$selectTab(int tab) {
        int count = this.horizon$tabCount();
        if (count <= 0) {
            this.selectedTab = 0;
        } else {
            if (tab < 0) tab = 0;
            if (tab >= count) tab = count - 1;
            this.selectedTab = tab;
        }
        this.refreshSearchResults();
    }

    /** Probe helper: number of items currently visible for the selected tab and search. */
    public int horizon$visibleCount() {
        return this.menu != null ? this.menu.items.size() : 0;
    }

    /** Probe helper: number of visible tabs (real tabs when fed, legacy 5-tab picker otherwise). */
    public int horizon$tabCount() {
        List<CreativeModeTab> tabs = this.horizon$visibleTabs();
        if (tabs != null) return tabs.size();
        return TABS.length;
    }

    /** Probe helper: tab label at index, or "" when out of range. */
    public String horizon$tabName(int index) {
        List<CreativeModeTab> tabs = this.horizon$visibleTabs();
        if (tabs != null) {
            if (index < 0 || index >= tabs.size()) return "";
            CreativeModeTab tab = tabs.get(index);
            if (tab == null || tab.getDisplayName() == null) return "";
            String name = tab.getDisplayName().getString();
            return name == null ? "" : name;
        }
        return index >= 0 && index < TABS.length ? TABS[index] : "";
    }

    /**
     * FACADE ItemPickerMenu: the members the mods reference (items, scrollTo) plus real slots: 45
     * display slots backed by the filtered item list and 9 hotbar slots backed by the player's
     * inventory. The display slots are read-only clones (creative picking does not consume items).
     */
    public static class ItemPickerMenu extends AbstractContainerMenu {
        public final NonNullList<ItemStack> items = NonNullList.create();
        /** Unfiltered registry stacks (legacy fallback), in Horizon's item order. */
        public final List<ItemStack> allStacks = new ArrayList<>();
        private final Inventory playerInventory;
        private final Container displayContainer;
        private float horizon$scrollOff;

        public ItemPickerMenu(Player player) {
            super(null, 0);
            this.playerInventory = player != null ? player.getInventory() : null;
            this.displayContainer = new HorizonDisplayContainer(this);
            for (int row = 0; row < 5; row++) {
                for (int col = 0; col < 9; col++) {
                    int index = row * 9 + col;
                    this.addSlot(new HorizonDisplaySlot(this, this.displayContainer, index, 8 + col * 18, 36 + row * 18));
                }
            }
            if (this.playerInventory != null) {
                for (int i = 0; i < 9; i++) {
                    this.addSlot(new Slot(this.playerInventory, i, 8 + i * 18, 128));
                }
            }
            Item[] registry = HorizonItems.horizon$all();
            if (registry != null) {
                for (Item item : registry) {
                    if (item == null) continue;
                    String id = item.horizonId;
                    if (id == null || id.isEmpty() || id.equals("minecraft:air") || id.equals("air")) continue;
                    ItemStack stack = new ItemStack(item, 1);
                    if (stack.isEmpty()) continue;
                    this.allStacks.add(stack);
                    this.items.add(stack);
                }
            }
        }

        public NonNullList<ItemStack> getItems() {
            return this.items;
        }

        /** The stack shown in display slot {@code slot} (0..44) at the current scroll row, or EMPTY. */
        public ItemStack horizon$displayStack(int slot) {
            if (slot < 0 || slot >= 45) return ItemStack.EMPTY;
            int start = ((int) this.horizon$scroll()) * 9;
            int index = start + slot;
            if (index < 0 || index >= this.items.size()) return ItemStack.EMPTY;
            ItemStack stack = this.items.get(index);
            return stack == null ? ItemStack.EMPTY : stack;
        }

        public void scrollTo(float scrollOff) {
            float max = this.horizon$maxScroll();
            float value = scrollOff;
            if (Float.isNaN(value) || value < 0.0F) value = 0.0F;
            if (value > max) value = max;
            this.horizon$scrollOff = value;
        }

        public boolean canScroll() {
            return this.items.size() > 45;
        }

        /** Current scroll row, clamped to 0..max(0, itemCount/9 - 5). */
        public float horizon$scroll() {
            float max = this.horizon$maxScroll();
            float value = this.horizon$scrollOff;
            if (Float.isNaN(value) || value < 0.0F) return 0.0F;
            return value > max ? max : value;
        }

        private float horizon$maxScroll() {
            return (float) Math.max(0, this.items.size() / 9 - 5);
        }

        @Override public void slotsChanged(Container container) {
            // the creative item list is refreshed by the screen; inventory slot changes need no rebuild
        }

        @Override public ItemStack quickMoveStack(Player player, int slot) {
            return ItemStack.EMPTY;
        }

        /** Read-only view of the display grid for the 45 HorizonDisplaySlot instances. */
        public static final class HorizonDisplayContainer implements Container {
            private final ItemPickerMenu menu;

            public HorizonDisplayContainer(ItemPickerMenu menu) {
                this.menu = menu;
            }

            @Override public int getContainerSize() {
                return 45;
            }

            @Override public boolean isEmpty() {
                return this.menu.items.isEmpty();
            }

            @Override public ItemStack getItem(int slot) {
                return this.menu.horizon$displayStack(slot);
            }

            @Override public ItemStack removeItem(int slot, int amount) {
                ItemStack stack = this.getItem(slot);
                if (stack == null || stack.isEmpty() || amount <= 0) return ItemStack.EMPTY;
                return stack.copyWithCount(Math.min(amount, stack.getCount()));
            }

            @Override public ItemStack removeItemNoUpdate(int slot) {
                ItemStack stack = this.getItem(slot);
                return stack == null || stack.isEmpty() ? ItemStack.EMPTY : stack.copy();
            }

            @Override public void setItem(int slot, ItemStack stack) {
            }

            @Override public void setChanged() {
            }

            @Override public boolean stillValid(Player player) {
                return true;
            }

            @Override public void clearContent() {
            }
        }

        /** Read-only creative display slot: picking clones the stack without consuming the list entry. */
        public static final class HorizonDisplaySlot extends Slot {
            private final ItemPickerMenu menu;
            private final int horizonIndex;

            public HorizonDisplaySlot(ItemPickerMenu menu, Container container, int index, int x, int y) {
                super(container, index, x, y);
                this.menu = menu;
                this.horizonIndex = index;
            }

            @Override public ItemStack getItem() {
                return this.menu.horizon$displayStack(this.horizonIndex);
            }

            @Override public boolean hasItem() {
                return !this.getItem().isEmpty();
            }

            @Override public void set(ItemStack stack) {
            }

            @Override public void setByPlayer(ItemStack stack) {
            }

            @Override public void setChanged() {
            }

            @Override public ItemStack remove(int amount) {
                ItemStack stack = this.getItem();
                if (stack == null || stack.isEmpty() || amount <= 0) return ItemStack.EMPTY;
                return stack.copyWithCount(Math.min(amount, stack.getCount()));
            }

            @Override public boolean mayPlace(ItemStack stack) {
                return false;
            }

            @Override public boolean mayPickup(Player player) {
                return true;
            }

            @Override public int getMaxStackSize() {
                return 64;
            }

            @Override public int getMaxStackSize(ItemStack stack) {
                return 64;
            }

            @Override public int getContainerSlot() {
                return this.horizonIndex;
            }
        }
    }
}
