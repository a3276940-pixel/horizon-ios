package dev.horizon.facade;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CharsetDecoder;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.function.Supplier;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.item.CreativeModeTab;
import net.minecraft.world.item.CreativeModeTabs;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;

/**
 * Horizon's creative-tab data: the 14 vanilla tab definitions (order, ids, title keys, icons, rows,
 * columns, kinds) plus the item lists fed by Horizon (or the synthetic fallback built from the
 * facade item registry) and the global "operator permissions" flag that gates the op_blocks tab.
 *
 * <p>The Rust host can replace the synthetic definitions with {@link #parse(byte[])} or
 * {@link #setTabs(List)}; tab objects in {@link CreativeModeTabs} stay the same, their metadata and
 * contents are refreshed in place. {@link #setPermissions(boolean)} toggles the op tab.
 */
public final class HorizonCreativeTabs {
    public static final int KIND_CATEGORY = 0;
    public static final int KIND_INVENTORY = 1;
    public static final int KIND_HOTBAR = 2;
    public static final int KIND_SEARCH = 3;

    /** TabDef flags. */
    public static final int FLAG_OPERATOR_GATED = 1;
    public static final int FLAG_HIDE_TITLE = 2;
    public static final int FLAG_NO_SCROLL = 4;
    public static final int FLAG_ALIGNED_RIGHT = 8;

    /** The 14 vanilla tabs in registration order. */
    public static final String[] TAB_IDS = {
        "minecraft:building_blocks",
        "minecraft:colored_blocks",
        "minecraft:natural_blocks",
        "minecraft:functional_blocks",
        "minecraft:redstone_blocks",
        "minecraft:hotbar",
        "minecraft:search",
        "minecraft:tools_and_utilities",
        "minecraft:combat",
        "minecraft:food_and_drinks",
        "minecraft:ingredients",
        "minecraft:spawn_eggs",
        "minecraft:op_blocks",
        "minecraft:inventory"
    };
    public static final String[] TAB_PATHS = {
        "building_blocks", "colored_blocks", "natural_blocks", "functional_blocks",
        "redstone_blocks", "hotbar", "search", "tools_and_utilities", "combat",
        "food_and_drinks", "ingredients", "spawn_eggs", "op_blocks", "inventory"
    };
    public static final String[] TAB_TITLES = {
        "itemGroup.buildingBlocks", "itemGroup.coloredBlocks", "itemGroup.natural",
        "itemGroup.functional", "itemGroup.redstone", "itemGroup.hotbar", "itemGroup.search",
        "itemGroup.tools", "itemGroup.combat", "itemGroup.foodAndDrink",
        "itemGroup.ingredients", "itemGroup.spawnEggs", "itemGroup.op", "itemGroup.inventory"
    };
    public static final String[] TAB_ICONS = {
        "minecraft:bricks", "minecraft:cyan_wool", "minecraft:grass_block",
        "minecraft:oak_sign", "minecraft:redstone", "minecraft:bookshelf",
        "minecraft:compass", "minecraft:diamond_pickaxe", "minecraft:netherite_sword",
        "minecraft:golden_apple", "minecraft:iron_ingot", "minecraft:creeper_spawn_egg",
        "minecraft:command_block", "minecraft:chest"
    };
    public static final int[] TAB_ROWS = {0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1};
    public static final int[] TAB_COLUMNS = {0, 1, 2, 3, 4, 5, 6, 0, 1, 2, 3, 4, 5, 6};
    public static final int[] TAB_KINDS = {
        KIND_CATEGORY, KIND_CATEGORY, KIND_CATEGORY, KIND_CATEGORY, KIND_CATEGORY,
        KIND_HOTBAR, KIND_SEARCH, KIND_CATEGORY, KIND_CATEGORY, KIND_CATEGORY,
        KIND_CATEGORY, KIND_CATEGORY, KIND_CATEGORY, KIND_INVENTORY
    };
    public static final int[] TAB_FLAGS = {
        0, 0, 0, 0, 0, 0, FLAG_HIDE_TITLE, 0, 0, 0, 0, 0, FLAG_OPERATOR_GATED, 0
    };

    private static volatile boolean fed;
    private static volatile boolean permissions;
    private static volatile List<TabDef> defs = List.of();
    private static volatile Map<String, ResolvedTab> resolvedCache = new HashMap<>();

    private HorizonCreativeTabs() {}

    // ---- data model ----

    /** One item stack of a fed tab: item id plus the facade's stack fields. */
    public static final class TabItem {
        public final String itemId;
        public final int count;
        public final int components;
        public final int damage;
        public final int maxDamage;

        public TabItem(String itemId, int count, int components, int damage, int maxDamage) {
            this.itemId = itemId == null ? "" : itemId;
            this.count = count;
            this.components = components;
            this.damage = Math.max(0, damage);
            this.maxDamage = Math.max(0, maxDamage);
        }

        public TabItem(String itemId, int count) {
            this(itemId, count, 0, 0, 0);
        }
    }

    /** A creative tab definition: identity/metadata plus its item stacks. */
    public static final class TabDef {
        public final String id;
        public final String titleKey;
        public final String titleFallback;
        public final String iconItemId;
        public final int row;
        public final int column;
        public final int kind;
        public final int flags;
        public final List<TabItem> items;

        public TabDef(String id, String titleKey, String titleFallback, String iconItemId,
                      int row, int column, int kind, int flags, List<TabItem> items) {
            this.id = horizon$normalizeId(id);
            this.titleKey = titleKey == null ? "" : titleKey;
            this.titleFallback = titleFallback == null ? "" : titleFallback;
            this.iconItemId = iconItemId == null ? "" : iconItemId;
            this.row = row == 0 ? 0 : 1;
            this.column = Math.max(0, Math.min(8, column));
            this.kind = kind < 0 || kind > 3 ? KIND_CATEGORY : kind;
            this.flags = flags & 0xF;
            List<TabItem> copy = new ArrayList<>();
            if (items != null) {
                for (TabItem item : items) if (item != null) copy.add(item);
            }
            this.items = Collections.unmodifiableList(copy);
        }

        public TabDef(String id, String titleKey, String iconItemId, int row, int column,
                      int kind, int flags, List<TabItem> items) {
            this(id, titleKey, "", iconItemId, row, column, kind, flags, items);
        }

        public boolean operatorGated() {
            return (this.flags & FLAG_OPERATOR_GATED) != 0;
        }
    }

    private static final class ResolvedTab {
        final TabDef def;
        final List<ItemStack> stacks;

        ResolvedTab(TabDef def, List<ItemStack> stacks) {
            this.def = def;
            this.stacks = stacks;
        }
    }

    // ---- state ----

    public static boolean isFed() {
        return fed;
    }

    public static boolean horizon$hasPermissions() {
        return permissions;
    }

    /** Public view of the current fed definitions (a copy), or null when the synthetic fallback is active. */
    public static List<TabDef> horizon$currentDefs() {
        if (!fed) return null;
        return new ArrayList<>(defs);
    }

    public static int horizon$tabDefCount() {
        return fed ? defs.size() : 0;
    }

    public static void setPermissions(boolean value) {
        boolean changed = permissions != value;
        permissions = value;
        CreativeModeTabs.horizon$bootstrap();
        if (!changed && CreativeModeTabs.horizon$hasBuiltContents()) return;
        CreativeModeTabs.horizon$invalidate();
        CreativeModeTabs.tryRebuildTabContents(null, value, null);
    }

    /** Rebuilds all tab contents from the current definitions and permission flag. */
    public static void refresh() {
        CreativeModeTabs.horizon$bootstrap();
        horizon$applyMetadata();
        CreativeModeTabs.horizon$invalidate();
        CreativeModeTabs.tryRebuildTabContents(null, permissions, null);
    }

    /** Replaces the fed definitions (null clears the feed and returns to the synthetic fallback). */
    public static void setTabs(List<TabDef> tabDefs) {
        if (tabDefs == null) {
            apply(null, false, permissions);
        } else {
            apply(tabDefs, true, permissions);
        }
    }

    /** Clears the fed definitions; the synthetic fallback is used until the next setTabs/parse. */
    public static void clearFeed() {
        apply(null, false, false);
    }

    /** Test helper: restore a previously captured state (defs == null means un-fed). */
    public static void horizon$restore(List<TabDef> restoredDefs, boolean restoredPermissions) {
        apply(restoredDefs, restoredDefs != null, restoredPermissions);
    }

    private static void apply(List<TabDef> newDefs, boolean newFed, boolean newPermissions) {
        List<TabDef> copy = new ArrayList<>();
        if (newDefs != null) {
            for (TabDef def : newDefs) {
                if (def != null && def.id != null && !def.id.isEmpty()) copy.add(def);
            }
        }
        defs = Collections.unmodifiableList(copy);
        resolvedCache = new HashMap<>();
        fed = newFed && !copy.isEmpty();
        permissions = newPermissions;
        refresh();
    }

    // ---- synthetic fixture ----

    /**
     * Defines 14 synthetic tabs built from the facade item registry (the smoke test's tiny list
     * when Horizon has not fed creative tabs yet) with permissions off. Used by the creative probe.
     */
    public static void horizon$defineDefaultTabs() {
        apply(syntheticDefs(), true, false);
    }

    private static List<TabDef> syntheticDefs() {
        List<String> available = new ArrayList<>();
        Item[] all = HorizonItems.horizon$all();
        if (all != null) {
            for (Item item : all) {
                if (item == null || item.horizonId == null) continue;
                String id = item.horizonId;
                if (id.isEmpty() || id.equals("minecraft:air") || id.equals("air")) continue;
                if (!available.contains(id)) available.add(id);
                if (available.size() >= 64) break;
            }
        }
        String cobble = pick(available, "cobblestone", "stone", "dirt");
        String dirt = pick(available, "dirt", "cobblestone", "stone");
        String stick = pick(available, "stick", "cobblestone", "dirt");
        String sword = pick(available, "diamond_sword", "stick", "cobblestone");
        if (cobble == null) cobble = "minecraft:cobblestone";
        if (dirt == null) dirt = cobble;
        if (stick == null) stick = cobble;
        if (sword == null) sword = cobble;
        if (available.isEmpty()) {
            available.add(cobble);
            available.add(dirt);
            available.add(stick);
            available.add(sword);
        }
        List<TabItem> allItems = new ArrayList<>();
        for (String id : available) allItems.add(new TabItem(id, 1));
        TabItem cobbleItem = new TabItem(cobble, 1);
        TabItem dirtItem = new TabItem(dirt, 1);
        TabItem stickItem = new TabItem(stick, 1);
        TabItem swordItem = new TabItem(sword, 1);
        List<TabDef> out = new ArrayList<>();
        for (int i = 0; i < TAB_IDS.length; i++) {
            List<TabItem> items;
            switch (i) {
                case 0 -> items = List.of(cobbleItem, dirtItem);
                case 1 -> items = List.of(cobbleItem);
                case 2 -> items = List.of(dirtItem);
                case 3 -> items = List.of(stickItem);
                case 4 -> items = List.of(stickItem);
                case 5 -> items = new ArrayList<>(allItems);
                case 6 -> items = new ArrayList<>(allItems);
                case 7 -> items = List.of(swordItem);
                case 8 -> items = List.of(swordItem);
                case 9 -> items = List.of(dirtItem);
                case 10 -> items = List.of(stickItem);
                case 11 -> items = List.of(dirtItem, stickItem);
                case 12 -> items = new ArrayList<>(allItems);
                case 13 -> items = new ArrayList<>(allItems);
                default -> items = List.of(cobbleItem);
            }
            String icon = TAB_ICONS[i];
            if (!available.contains(icon)) icon = cobble;
            out.add(new TabDef(TAB_IDS[i], TAB_TITLES[i], "", icon,
                TAB_ROWS[i], TAB_COLUMNS[i], TAB_KINDS[i], TAB_FLAGS[i], items));
        }
        return out;
    }

    private static String pick(List<String> available, String... names) {
        for (String name : names) {
            for (String id : available) {
                if (horizon$path(id).equals(name)) return id;
            }
        }
        return available.isEmpty() ? null : available.get(0);
    }

    private static String horizon$path(String id) {
        if (id == null) return "";
        int colon = id.indexOf(':');
        return colon >= 0 ? id.substring(colon + 1) : id;
    }

    // ---- contents ----

    /** Fills one tab's output from the current feed (or the synthetic fallback), respecting permissions. */
    public static void horizon$fillTab(String tabId, CreativeModeTab.ItemDisplayParameters parameters,
                                       CreativeModeTab.Output output) {
        if (output == null) return;
        String id = horizon$normalizeId(tabId);
        try {
            TabDef def;
            List<ItemStack> stacks;
            if (fed) {
                def = null;
                for (TabDef candidate : defs) {
                    if (candidate.id.equals(id)) {
                        def = candidate;
                        break;
                    }
                }
                if (def == null) return;
                ResolvedTab resolved = resolvedCache.get(id);
                if (resolved == null) {
                    resolved = new ResolvedTab(def, resolveStacks(def));
                    resolvedCache.put(id, resolved);
                }
                def = resolved.def;
                stacks = resolved.stacks;
            } else {
                def = syntheticDef(id);
                if (def == null) return;
                stacks = resolveStacks(def);
            }
            if (def.operatorGated() && (parameters == null || !parameters.hasPermissions())) return;
            for (ItemStack stack : stacks) {
                if (stack == null || stack.isEmpty()) continue;
                output.accept(stack, CreativeModeTab.TabVisibility.PARENT_AND_SEARCH_TABS);
            }
        } catch (Throwable ignored) {
            // never let a creative feed break a mod's buildContents
        }
    }

    private static TabDef syntheticDef(String id) {
        for (TabDef def : syntheticDefs()) {
            if (def.id.equals(id)) return def;
        }
        return null;
    }

    private static List<ItemStack> resolveStacks(TabDef def) {
        List<ItemStack> stacks = new ArrayList<>();
        if (def == null || def.items == null) return stacks;
        for (TabItem item : def.items) {
            if (item == null || item.itemId == null || item.itemId.isEmpty() || item.count <= 0) continue;
            try {
                ItemStack stack = HorizonItems.stack(item.itemId, item.count, item.components,
                    item.damage, item.maxDamage);
                if (stack != null && !stack.isEmpty()) stacks.add(stack);
            } catch (Throwable ignored) {
                // skip items the facade cannot resolve
            }
        }
        return stacks;
    }

    // ---- metadata helpers ----

    private static void horizon$applyMetadata() {
        if (!fed) return;
        Map<String, CreativeModeTab> tabs = CreativeModeTabs.horizon$tabsById();
        for (TabDef def : defs) {
            CreativeModeTab tab = tabs.get(def.id);
            if (tab == null) continue;
            tab.horizon$setDisplayName(horizon$titleComponent(def));
            tab.horizon$setIcon(horizon$iconSupplier(def.iconItemId));
            tab.horizon$setRow(def.row);
            tab.horizon$setColumn(def.column);
            tab.horizon$setType(horizon$typeOf(def.kind));
            tab.horizon$setAlignedRight((def.flags & FLAG_ALIGNED_RIGHT) != 0);
            tab.horizon$setShowTitle((def.flags & FLAG_HIDE_TITLE) == 0);
            tab.horizon$setCanScroll((def.flags & FLAG_NO_SCROLL) == 0);
        }
    }

    public static Component horizon$titleComponent(TabDef def) {
        if (def == null) return Component.empty();
        String key = def.titleKey == null ? "" : def.titleKey;
        String fallback = def.titleFallback == null ? "" : def.titleFallback;
        if (!key.isEmpty()) {
            return fallback.isEmpty() ? Component.translatable(key)
                : Component.translatableWithFallback(key, fallback);
        }
        return Component.literal(fallback.isEmpty() ? def.id : fallback);
    }

    public static Supplier<ItemStack> horizon$iconSupplier(String itemId) {
        return () -> horizon$iconStack(itemId);
    }

    public static ItemStack horizon$iconStack(String itemId) {
        try {
            Item item = HorizonItems.horizon$find(itemId);
            return item == null ? ItemStack.EMPTY : new ItemStack(item, 1);
        } catch (Throwable ignored) {
            return ItemStack.EMPTY;
        }
    }

    public static CreativeModeTab.Type horizon$typeOf(int kind) {
        switch (kind) {
            case KIND_INVENTORY: return CreativeModeTab.Type.INVENTORY;
            case KIND_HOTBAR: return CreativeModeTab.Type.HOTBAR;
            case KIND_SEARCH: return CreativeModeTab.Type.SEARCH;
            case KIND_CATEGORY:
            default: return CreativeModeTab.Type.CATEGORY;
        }
    }

    public static String horizon$normalizeId(String id) {
        if (id == null) return "";
        String s = id.trim();
        if (s.isEmpty()) return "";
        if (s.indexOf(':') < 0) s = "minecraft:" + s;
        ResourceLocation rl = ResourceLocation.tryParse(s);
        return rl != null ? rl.toString() : s.toLowerCase(Locale.ROOT);
    }

    // ---- binary feed ----

    /**
     * Decodes the creative-tabs feed blob and applies it (see {@link #decode(byte[])} for the layout).
     * Malformed input throws and keeps the previous tabs.
     */
    public static void parse(byte[] data) throws Exception {
        Parsed parsed = decodeInternal(data);
        apply(parsed.defs, true, parsed.hasPermissions);
    }

    /** Decodes the creative-tabs feed blob without applying it (strict parser, trailing bytes rejected). */
    public static List<TabDef> decode(byte[] data) throws Exception {
        return decodeInternal(data).defs;
    }

    private static final class Parsed {
        final List<TabDef> defs;
        final boolean hasPermissions;

        Parsed(List<TabDef> defs, boolean hasPermissions) {
            this.defs = defs;
            this.hasPermissions = hasPermissions;
        }
    }

    /**
     * Binary layout (little-endian):
     * <pre>
     *   i32 version (1)
     *   u8  has_permissions (0/1)
     *   i32 tab_count (0..128)
     *   per tab:
     *     str id             (u16 byte length + UTF-8, e.g. "minecraft:building_blocks")
     *     str title_key      (e.g. "itemGroup.buildingBlocks")
     *     str title_fallback (may be "")
     *     str icon_item_id
     *     u8  row            (0 = TOP, 1 = BOTTOM)
     *     u8  column         (0..8)
     *     u8  kind           (0 CATEGORY, 1 INVENTORY, 2 HOTBAR, 3 SEARCH)
     *     u8  flags          (bit0 operator gated, bit1 hide title, bit2 no scroll, bit3 aligned right)
     *     i32 item_count
     *     per item:
     *       str item_id
     *       i32 count
     *       i32 components
     *       i32 damage
     *       i32 max_damage
     * </pre>
     */
    private static Parsed decodeInternal(byte[] data) throws Exception {
        if (data == null) throw new IllegalArgumentException("creative tabs: null");
        ByteBuffer buf = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN);
        if (buf.remaining() < 4) throw new IllegalArgumentException("creative tabs: truncated version");
        int version = buf.getInt();
        if (version != 1) throw new IllegalArgumentException("creative tabs: unsupported version " + version);
        if (buf.remaining() < 1) throw new IllegalArgumentException("creative tabs: truncated permissions");
        int permByte = buf.get() & 0xff;
        if (permByte != 0 && permByte != 1) throw new IllegalArgumentException("creative tabs: bad has_permissions " + permByte);
        boolean hasPermissions = permByte == 1;
        if (buf.remaining() < 4) throw new IllegalArgumentException("creative tabs: truncated tab count");
        int tabCount = buf.getInt();
        if (tabCount < 0 || tabCount > 128) throw new IllegalArgumentException("creative tabs: bad tab count " + tabCount);
        if (tabCount > buf.remaining() / 16) throw new IllegalArgumentException("creative tabs: tab count exceeds buffer");
        List<TabDef> out = new ArrayList<>(tabCount);
        for (int t = 0; t < tabCount; t++) {
            String id = readString(buf);
            String titleKey = readString(buf);
            String titleFallback = readString(buf);
            String iconItemId = readString(buf);
            if (id.isEmpty()) throw new IllegalArgumentException("creative tabs: empty tab id");
            if (titleKey.isEmpty() && titleFallback.isEmpty()) throw new IllegalArgumentException("creative tabs: empty tab title");
            if (buf.remaining() < 8) throw new IllegalArgumentException("creative tabs: truncated tab header");
            int row = buf.get() & 0xff;
            int column = buf.get() & 0xff;
            int kind = buf.get() & 0xff;
            int flags = buf.get() & 0xff;
            if (row > 1) throw new IllegalArgumentException("creative tabs: bad row " + row);
            if (column > 8) throw new IllegalArgumentException("creative tabs: bad column " + column);
            if (kind > 3) throw new IllegalArgumentException("creative tabs: bad kind " + kind);
            if ((flags & ~0xF) != 0) throw new IllegalArgumentException("creative tabs: bad flags " + flags);
            int itemCount = buf.getInt();
            if (itemCount < 0 || itemCount > 1_000_000) throw new IllegalArgumentException("creative tabs: bad item count " + itemCount);
            if (itemCount > buf.remaining() / 18) throw new IllegalArgumentException("creative tabs: item count exceeds buffer");
            List<TabItem> items = new ArrayList<>(itemCount);
            for (int i = 0; i < itemCount; i++) {
                String itemId = readString(buf);
                if (itemId.isEmpty()) throw new IllegalArgumentException("creative tabs: empty item id");
                if (buf.remaining() < 16) throw new IllegalArgumentException("creative tabs: truncated item fields");
                int count = buf.getInt();
                int components = buf.getInt();
                int damage = buf.getInt();
                int maxDamage = buf.getInt();
                if (count <= 0) throw new IllegalArgumentException("creative tabs: bad item count " + count);
                items.add(new TabItem(itemId, count, components, Math.max(0, damage), Math.max(0, maxDamage)));
            }
            out.add(new TabDef(id, titleKey, titleFallback, iconItemId, row, column, kind, flags, items));
        }
        if (buf.hasRemaining()) throw new IllegalArgumentException("creative tabs: trailing bytes");
        return new Parsed(Collections.unmodifiableList(out), hasPermissions);
    }

    private static String readString(ByteBuffer buf) throws CharacterCodingException {
        if (buf.remaining() < 2) throw new IllegalArgumentException("creative tabs: truncated string length");
        int len = buf.getShort() & 0xffff;
        if (len > buf.remaining()) throw new IllegalArgumentException("creative tabs: truncated string");
        byte[] bytes = new byte[len];
        buf.get(bytes);
        if (len == 0) return "";
        CharsetDecoder decoder = StandardCharsets.UTF_8.newDecoder()
            .onMalformedInput(CodingErrorAction.REPORT)
            .onUnmappableCharacter(CodingErrorAction.REPORT);
        return decoder.decode(ByteBuffer.wrap(bytes)).toString();
    }
}
