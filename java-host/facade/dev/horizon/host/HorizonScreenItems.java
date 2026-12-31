package dev.horizon.host;

import dev.horizon.facade.HorizonItems;
import dev.horizon.facade.HorizonNbt;
import java.io.ByteArrayOutputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.inventory.CreativeModeInventoryScreen;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.network.chat.Component;
import net.minecraft.network.protocol.game.ClientboundContainerClosePacket;
import net.minecraft.network.protocol.game.ClientboundContainerSetContentPacket;
import net.minecraft.network.protocol.game.ClientboundContainerSetDataPacket;
import net.minecraft.network.protocol.game.ClientboundContainerSetSlotPacket;
import net.minecraft.network.protocol.game.ClientboundSetCursorItemPacket;
import net.minecraft.network.protocol.game.ClientboundSetPlayerInventoryPacket;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.CraftingMenu;
import net.minecraft.world.inventory.InventoryMenu;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;

/**
 * Applies Horizon's screen-items blob (container contents, slot updates, cursor, player inventory,
 * container data) to the facade player's menus. The wire layout is the little-endian sequence of ops
 * in {@code wire.rs} (screen_items): each item uses the same layout as {@code WorldItemStack}.
 *
 * <p>{@code apply(byte[])} never throws: a malformed op stops the rest of the blob and is recorded in
 * the counters exposed for {@link #probeScreenItems()}.
 */
public final class HorizonScreenItems {
    private static final int MAX_SLOTS = 4096;
    private static final int MAX_ITEM_NBT = 32_768;

    private static final int OP_CONTENT = 1;
    private static final int OP_SLOT = 2;
    private static final int OP_CURSOR = 3;
    private static final int OP_INVENTORY = 4;
    private static final int OP_DATA = 5;
    private static final int OP_CLOSE = 6;

    private static volatile int applied;
    private static volatile int errors;
    private static volatile String lastError = "";
    private static volatile int contentCount;
    private static volatile int slotCount;
    private static volatile int cursorCount;
    private static volatile int inventoryCount;
    private static volatile int dataCount;
    private static volatile int closeCount;

    private HorizonScreenItems() {}

    /** Number of ops applied by the last {@link #apply(byte[])} call. */
    public static int appliedCount() { return applied; }
    /** Number of errors (malformed/truncated blob or no player) in the last apply call. */
    public static int errorCount() { return errors; }
    /** Last error message from the last apply call, or "". */
    public static String lastError() { return lastError; }
    public static int contentCount() { return contentCount; }
    public static int slotCount() { return slotCount; }
    public static int cursorCount() { return cursorCount; }
    public static int inventoryCount() { return inventoryCount; }
    public static int dataCount() { return dataCount; }
    public static int closeCount() { return closeCount; }

    /** Parses and applies one screen-items blob to the local player's menus. Never throws. */
    public static void apply(byte[] data) {
        applied = 0;
        errors = 0;
        lastError = "";
        contentCount = 0;
        slotCount = 0;
        cursorCount = 0;
        inventoryCount = 0;
        dataCount = 0;
        closeCount = 0;
        try {
            if (data == null) throw new IllegalArgumentException("screen items blob is null");
            Minecraft mc = Minecraft.getInstance();
            if (mc == null || mc.player == null) {
                errors++;
                lastError = "no local player";
                return;
            }
            ByteBuffer buf = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN);
            while (buf.hasRemaining()) {
                int op = buf.get() & 0xff;
                switch (op) {
                    case OP_CONTENT -> applyContent(mc, buf);
                    case OP_SLOT -> applySlot(mc, buf);
                    case OP_CURSOR -> applyCursor(mc, buf);
                    case OP_INVENTORY -> applyInventory(mc, buf);
                    case OP_DATA -> applyData(mc, buf);
                    case OP_CLOSE -> applyClose(mc, buf);
                    default -> throw new IllegalArgumentException("unknown screen-items op " + op);
                }
                applied++;
            }
        } catch (Throwable t) {
            errors++;
            String message = t.getMessage();
            lastError = t.getClass().getSimpleName() + (message != null && !message.isEmpty() ? ": " + message : "");
        }
    }

    // ---- ops ----

    private static void applyContent(Minecraft mc, ByteBuffer buf) {
        int containerId = buf.getInt();
        int stateId = buf.getInt();
        int slots = buf.getShort() & 0xffff;
        if (slots > MAX_SLOTS) throw new IllegalArgumentException("container slot count " + slots + " exceeds " + MAX_SLOTS);
        List<ItemStack> items = new ArrayList<>(slots);
        for (int i = 0; i < slots; i++) {
            int present = readPresence(buf);
            items.add(present == 1 ? readItem(buf) : ItemStack.EMPTY);
        }
        int carriedPresent = readPresence(buf);
        ItemStack carried = carriedPresent == 1 ? readItem(buf) : ItemStack.EMPTY;
        ClientPacketListener connection = mc.getConnection();
        if (connection != null) {
            connection.handleContainerContent(new ClientboundContainerSetContentPacket(containerId, stateId, items, carried));
        } else {
            directContent(mc, containerId, stateId, items, carried);
        }
        contentCount++;
    }

    private static void applySlot(Minecraft mc, ByteBuffer buf) {
        int containerId = buf.getInt();
        int stateId = buf.getInt();
        int slot = buf.getInt();
        int present = readPresence(buf);
        ItemStack stack = present == 1 ? readItem(buf) : ItemStack.EMPTY;
        ClientPacketListener connection = mc.getConnection();
        if (connection != null) {
            connection.handleContainerSetSlot(new ClientboundContainerSetSlotPacket(containerId, stateId, slot, stack));
        } else {
            directSlot(mc, containerId, stateId, slot, stack);
        }
        slotCount++;
    }

    private static void applyCursor(Minecraft mc, ByteBuffer buf) {
        int present = readPresence(buf);
        ItemStack stack = present == 1 ? readItem(buf) : ItemStack.EMPTY;
        ClientPacketListener connection = mc.getConnection();
        if (connection != null) {
            connection.handleSetCursorItem(new ClientboundSetCursorItemPacket(stack));
        } else {
            directCursor(mc, stack);
        }
        cursorCount++;
    }

    private static void applyInventory(Minecraft mc, ByteBuffer buf) {
        int slot = buf.getInt();
        int present = readPresence(buf);
        ItemStack stack = present == 1 ? readItem(buf) : ItemStack.EMPTY;
        ClientPacketListener connection = mc.getConnection();
        if (connection != null) {
            connection.handleSetPlayerInventory(new ClientboundSetPlayerInventoryPacket(slot, stack));
        } else {
            directInventory(mc, slot, stack);
        }
        inventoryCount++;
    }

    private static void applyData(Minecraft mc, ByteBuffer buf) {
        int containerId = buf.getInt();
        int dataId = buf.getInt();
        int value = buf.getInt();
        ClientPacketListener connection = mc.getConnection();
        if (connection != null) {
            connection.handleContainerSetData(new ClientboundContainerSetDataPacket(containerId, dataId, value));
        } else {
            directData(mc, containerId, dataId, value);
        }
        dataCount++;
    }

    private static void applyClose(Minecraft mc, ByteBuffer buf) {
        int containerId = buf.getInt();
        ClientPacketListener connection = mc.getConnection();
        if (connection != null) {
            connection.handleContainerClose(new ClientboundContainerClosePacket(containerId));
        } else {
            directClose(mc, containerId);
        }
        closeCount++;
    }

    // ---- direct fallbacks (no connection, same dispatch rules as ClientPacketListener) ----

    private static void directContent(Minecraft mc, int containerId, int stateId, List<ItemStack> items, ItemStack carried) {
        LocalPlayer player = mc.player;
        if (player == null) return;
        if (containerId == 0) {
            player.inventoryMenu.initializeContents(stateId, items, carried);
        } else if (player.containerMenu != null && containerId == player.containerMenu.containerId) {
            player.containerMenu.initializeContents(stateId, items, carried);
        }
    }

    private static void directSlot(Minecraft mc, int containerId, int stateId, int slot, ItemStack stack) {
        LocalPlayer player = mc.player;
        if (player == null) return;
        boolean creativeScreen = mc.screen instanceof CreativeModeInventoryScreen;
        if (containerId == 0) {
            player.inventoryMenu.setItem(slot, stateId, stack);
        } else if (player.containerMenu != null && containerId == player.containerMenu.containerId) {
            if (!creativeScreen || player.containerMenu != player.inventoryMenu) {
                player.containerMenu.setItem(slot, stateId, stack);
            }
        }
    }

    private static void directCursor(Minecraft mc, ItemStack stack) {
        LocalPlayer player = mc.player;
        if (player == null) return;
        if (mc.screen instanceof CreativeModeInventoryScreen) return;
        if (player.containerMenu != null) player.containerMenu.setCarried(stack);
    }

    private static void directInventory(Minecraft mc, int slot, ItemStack stack) {
        LocalPlayer player = mc.player;
        if (player == null) return;
        if (slot < 0 || slot > 40) return;
        Inventory inventory = player.getInventory();
        if (inventory != null) inventory.setItem(slot, stack != null ? stack : ItemStack.EMPTY);
    }

    private static void directData(Minecraft mc, int containerId, int dataId, int value) {
        LocalPlayer player = mc.player;
        if (player == null) return;
        if (player.containerMenu != null && containerId == player.containerMenu.containerId) {
            player.containerMenu.setData(dataId, value);
        }
        if (containerId == 0) player.inventoryMenu.setData(dataId, value);
    }

    private static void directClose(Minecraft mc, int containerId) {
        LocalPlayer player = mc.player;
        if (player == null) return;
        if (containerId != 0 && player.containerMenu != null && containerId == player.containerMenu.containerId) {
            player.containerMenu = player.inventoryMenu;
        }
    }

    // ---- wire decoding ----

    private static int readPresence(ByteBuffer buf) {
        int value = buf.get() & 0xff;
        if (value != 0 && value != 1) throw new IllegalArgumentException("invalid present flag " + value);
        return value;
    }

    /**
     * Decodes one WorldItemStack: id (u16 LE + UTF-8), count, components, damage, max_damage (i32 LE),
     * nbt_len (u16 LE) + network NBT bytes. Empty/zero-count entries decode to EMPTY. Parsed NBT stacks
     * backfill missing wire fields the same way {@code HorizonWorld.readPayloadItem} does.
     */
    private static ItemStack readItem(ByteBuffer buf) {
        int idLen = buf.getShort() & 0xffff;
        if (idLen > buf.remaining()) throw new IllegalArgumentException("truncated item id");
        byte[] idBytes = new byte[idLen];
        buf.get(idBytes);
        String id = new String(idBytes, StandardCharsets.UTF_8);
        int count = buf.getInt();
        int components = buf.getInt();
        int damage = buf.getInt();
        int maxDamage = buf.getInt();
        int nbtLen = buf.getShort() & 0xffff;
        if (nbtLen > MAX_ITEM_NBT) throw new IllegalArgumentException("item NBT length " + nbtLen + " out of range");
        if (nbtLen > buf.remaining()) throw new IllegalArgumentException("truncated item NBT");
        byte[] nbt = null;
        if (nbtLen > 0) {
            nbt = new byte[nbtLen];
            buf.get(nbt);
        }
        if (id.isEmpty() || count <= 0) return ItemStack.EMPTY;
        if (nbt == null) return HorizonItems.stack(id, count, components, damage, maxDamage);
        try {
            CompoundTag tag = HorizonNbt.readNetworkNbt(nbt);
            ItemStack parsed = ItemStack.parse(null, tag).orElse(ItemStack.EMPTY);
            if (!parsed.isEmpty()) {
                if (damage > 0 && parsed.getDamageValue() == 0) parsed.setDamageValue(damage);
                if (maxDamage > 0 && parsed.getMaxDamage() == 0) parsed.horizonMaxDamage = maxDamage;
                if (components != 0 && parsed.horizonComponents == 0) parsed.horizonComponents = components;
                return parsed;
            }
        } catch (Throwable ignored) {
            // malformed item NBT falls back to the wire fields
        }
        return HorizonItems.stack(id, count, components, damage, maxDamage);
    }

    // ---- probe ----

    /**
     * Self-contained probe for the screen-items path: opens a temporary container-4 CraftingMenu on the
     * local player, feeds a synthetic blob (CONTENT for 4 and 0, SLOT, DATA, CURSOR, INVENTORY), checks
     * each menu's state/slots/carried/data, checks malformed-blob error tracking, then restores the
     * previous menu and the inventory menu's contents/state/carried.
     */
    public static String probeScreenItems() {
        Minecraft mc = Minecraft.getInstance();
        if (mc == null || mc.player == null) return "ok=false error=no local player";
        LocalPlayer player = mc.player;
        AbstractContainerMenu savedMenu = player.containerMenu;
        Screen savedScreen = mc.screen;
        InventoryMenu invMenu = player.inventoryMenu;
        int savedInvState = invMenu.getStateId();
        ItemStack savedInvCarried = invMenu.getCarried();
        int invSize = invMenu.slots.size();
        ItemStack[] savedInvSlots = new ItemStack[invSize];
        for (int i = 0; i < invSize; i++) {
            ItemStack stack = invMenu.slots.get(i).getItem();
            savedInvSlots[i] = stack != null ? stack : ItemStack.EMPTY;
        }
        // Suppress ItemScroller's client crafting-grid fix during the probe: the isolated CraftingMenu
        // below is not tied to a real player session, and the mixin's slot-change hook crashes on null
        // player state when ItemScroller is installed (all reflection is best-effort, mod optional).
        Object itemScrollerFix = horizon$itemScrollerConfig("CLIENT_CRAFTING_FIX");
        if (itemScrollerFix == null) itemScrollerFix = horizon$itemScrollerConfig("MOD_MAIN_TOGGLE");
        boolean savedItemScrollerFix = horizon$configBoolGet(itemScrollerFix);
        if (itemScrollerFix != null) horizon$configBoolSet(itemScrollerFix, false);
        try {
            mc.screen = null;
            // Ensure the sword exists in the facade item registry so the NBT stack parses.
            HorizonItems.item("minecraft:diamond_sword");
            CraftingMenu menu = new CraftingMenu(4, new Inventory(player, null));
            player.containerMenu = menu;

            byte[] nbt = bladeNbt();
            Blob blob = new Blob();
            // CONTENT(container=4, state=7, 46 slots: slot0 stick x2, slot1 oak_planks x4,
            // slot3 diamond_sword with blade NBT/damage; carried diamond_sword x1)
            blob.u8(OP_CONTENT);
            blob.i32(4);
            blob.i32(7);
            blob.u16(46);
            for (int i = 0; i < 46; i++) {
                if (i == 0) {
                    blob.u8(1);
                    blob.item("minecraft:stick", 2, 0, 0, 0, null);
                } else if (i == 1) {
                    blob.u8(1);
                    blob.item("minecraft:oak_planks", 4, 0, 0, 0, null);
                } else if (i == 3) {
                    blob.u8(1);
                    blob.item("minecraft:diamond_sword", 1, 0, 3, 1561, nbt);
                } else {
                    blob.u8(0);
                }
            }
            blob.u8(1);
            blob.item("minecraft:diamond_sword", 1, 0, 0, 0, null);

            // SLOT(container=4, state=8, slot=2, cobblestone x5)
            blob.u8(OP_SLOT);
            blob.i32(4);
            blob.i32(8);
            blob.i32(2);
            blob.u8(1);
            blob.item("minecraft:cobblestone", 5, 0, 0, 0, null);

            // DATA(container=4, dataId=0, value=123)
            blob.u8(OP_DATA);
            blob.i32(4);
            blob.i32(0);
            blob.i32(123);

            // CONTENT(container=0, state=9): inventoryMenu slot 1 = dirt x6, distinct from menu 4's slot 1.
            blob.u8(OP_CONTENT);
            blob.i32(0);
            blob.i32(9);
            blob.u16(46);
            for (int i = 0; i < 46; i++) {
                if (i == 1) {
                    blob.u8(1);
                    blob.item("minecraft:dirt", 6, 0, 0, 0, null);
                } else {
                    blob.u8(0);
                }
            }
            blob.u8(0);

            // CURSOR(apple x3)
            blob.u8(OP_CURSOR);
            blob.u8(1);
            blob.item("minecraft:apple", 3, 0, 0, 0, null);

            // INVENTORY(slot=5, stone x7) — last so the container-0 clear above does not wipe it.
            blob.u8(OP_INVENTORY);
            blob.i32(5);
            blob.u8(1);
            blob.item("minecraft:stone", 7, 0, 0, 0, null);

            apply(blob.toByteArray());
            int mainApplied = appliedCount();
            int mainErrors = errorCount();
            int contentOps = contentCount();
            int slotOps = slotCount();
            int cursorOps = cursorCount();
            int inventoryOps = inventoryCount();
            int dataOps = dataCount();

            ItemStack slot0 = menu.getSlot(0).getItem();
            ItemStack slot1 = menu.getSlot(1).getItem();
            ItemStack slot2 = menu.getSlot(2).getItem();
            ItemStack slot3 = menu.getSlot(3).getItem();
            ItemStack emptySlot = menu.getSlot(10).getItem();
            ItemStack carried = player.containerMenu.getCarried();
            ItemStack invSlot = invMenu.getSlot(1).getItem();
            ItemStack invDirect = player.getInventory().getItem(5);
            String custom = "";
            if (slot3 != null && !slot3.isEmpty()) {
                try {
                    Component name = slot3.getHoverName();
                    if (name != null) custom = name.getString();
                } catch (Throwable ignored) {
                    custom = "";
                }
            }
            int state = menu.getStateId();
            int invState = invMenu.getStateId();
            int data = menu.getData(0, -1);
            boolean ok = mainErrors == 0
                && menu.containerId == 4
                && player.containerMenu == menu
                && state == 8
                && "minecraft:stick".equals(idOf(slot0)) && countOf(slot0) == 2
                && "minecraft:oak_planks".equals(idOf(slot1)) && countOf(slot1) == 4
                && "minecraft:cobblestone".equals(idOf(slot2)) && countOf(slot2) == 5
                && "minecraft:diamond_sword".equals(idOf(slot3)) && countOf(slot3) == 1
                && slot3.getDamageValue() == 3 && slot3.getMaxDamage() == 1561
                && "Blade".equals(custom)
                && (emptySlot == null || emptySlot.isEmpty())
                && "minecraft:apple".equals(idOf(carried)) && countOf(carried) == 3
                && invState == 9
                && "minecraft:dirt".equals(idOf(invSlot)) && countOf(invSlot) == 6
                && "minecraft:stone".equals(idOf(invDirect)) && countOf(invDirect) == 7
                && data == 123
                && mainApplied == 6 && contentOps == 2 && slotOps == 1 && cursorOps == 1
                && inventoryOps == 1 && dataOps == 1;

            // Malformed blob: unknown op must stop cleanly and be counted.
            apply(new byte[]{99});
            boolean errorOk = errorCount() == 1 && appliedCount() == 0 && !lastError().isEmpty();

            boolean allOk = ok && errorOk;
            return (allOk ? "ok=true" : "ok=false")
                + " container=" + menu.containerId
                + " state=" + state
                + " slot0=" + describe(slot0)
                + " slot1=" + describe(slot1)
                + " slot2=" + describe(slot2)
                + " slot3=" + describe(slot3)
                + " custom=" + custom
                + " carried=" + describe(carried)
                + " invSlot=" + describe(invSlot)
                + " invState=" + invState
                + " invDirect=" + describe(invDirect)
                + " data=" + data
                + " applied=" + mainApplied
                + " errors=" + mainErrors
                + " errorTracked=" + errorOk
                + " contentOps=" + contentOps
                + " slotOps=" + slotOps
                + " cursorOps=" + cursorOps
                + " inventoryOps=" + inventoryOps
                + " dataOps=" + dataOps;
        } catch (Throwable t) {
            return "ok=false error=" + t;
        } finally {
            if (itemScrollerFix != null) horizon$configBoolSet(itemScrollerFix, savedItemScrollerFix);
            try {
                player.containerMenu = savedMenu;
                for (int i = 0; i < invSize; i++) invMenu.setItem(i, savedInvState, savedInvSlots[i]);
                invMenu.horizon$setStateId(savedInvState);
                invMenu.setCarried(savedInvCarried);
            } catch (Throwable ignored) {
                // best-effort restore
            }
            try {
                mc.screen = savedScreen;
            } catch (Throwable ignored) {
                // best-effort restore
            }
        }
    }

    // ---- optional ItemScroller integration (reflection only; never fails when the mod is absent) ----

    private static Object horizon$itemScrollerConfig(String field) {
        try {
            Class<?> clazz = Class.forName("fi.dy.masa.itemscroller.config.Configs$Generic");
            return clazz.getField(field).get(null);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static boolean horizon$configBoolGet(Object option) {
        if (option == null) return false;
        try {
            Object value = option.getClass().getMethod("getBooleanValue").invoke(option);
            return Boolean.TRUE.equals(value);
        } catch (Throwable ignored) {
            return false;
        }
    }

    private static void horizon$configBoolSet(Object option, boolean value) {
        if (option == null) return;
        try {
            option.getClass().getMethod("setBooleanValue", boolean.class).invoke(option, Boolean.valueOf(value));
        } catch (Throwable ignored) {
            // best-effort: mod classes are optional
        }
    }

    private static String idOf(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return "";
        Item item = stack.getItem();
        if (item == null || item.horizonId == null) return "";
        return item.horizonId;
    }

    private static int countOf(ItemStack stack) {
        return stack == null || stack.isEmpty() ? 0 : stack.getCount();
    }

    private static String describe(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return "empty";
        return idOf(stack) + "*" + stack.getCount();
    }

    // ---- synthetic blob writers (probe only) ----

    /** Little-endian screen-items blob writer matching {@code apply(byte[])}. */
    private static final class Blob {
        private final ByteArrayOutputStream out = new ByteArrayOutputStream();

        void u8(int v) { this.out.write(v & 0xff); }
        void u16(int v) { this.u8(v); this.u8(v >>> 8); }
        void i32(int v) { this.u8(v); this.u8(v >>> 8); this.u8(v >>> 16); this.u8(v >>> 24); }

        void str(String s) {
            byte[] bytes = (s == null ? "" : s).getBytes(StandardCharsets.UTF_8);
            this.u16(bytes.length);
            this.out.write(bytes, 0, bytes.length);
        }

        void item(String id, int count, int components, int damage, int maxDamage, byte[] nbt) {
            this.str(id);
            this.i32(count);
            this.i32(components);
            this.i32(damage);
            this.i32(maxDamage);
            byte[] bytes = nbt != null ? nbt : new byte[0];
            this.u16(bytes.length);
            this.out.write(bytes, 0, bytes.length);
        }

        byte[] toByteArray() { return this.out.toByteArray(); }
    }

    /**
     * Network NBT for a renamed diamond sword: root compound (id, count, components{custom_name=Blade}),
     * big-endian tag names/strings and no root name (matching {@link HorizonNbt#readNetworkNbt}).
     */
    private static byte[] bladeNbt() {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        out.write(10); // root compound
        out.write(8); // TAG_String
        writeNbtString(out, "id");
        writeNbtString(out, "minecraft:diamond_sword");
        out.write(3); // TAG_Int
        writeNbtString(out, "count");
        writeNbtInt(out, 1);
        out.write(10); // TAG_Compound components
        writeNbtString(out, "components");
        out.write(8); // TAG_String custom_name
        writeNbtString(out, "minecraft:custom_name");
        writeNbtString(out, "Blade");
        out.write(0); // end components
        out.write(0); // end root
        return out.toByteArray();
    }

    private static void writeNbtString(ByteArrayOutputStream out, String value) {
        byte[] bytes = value.getBytes(StandardCharsets.UTF_8);
        out.write((bytes.length >>> 8) & 0xff);
        out.write(bytes.length & 0xff);
        out.write(bytes, 0, bytes.length);
    }

    private static void writeNbtInt(ByteArrayOutputStream out, int value) {
        out.write((value >>> 24) & 0xff);
        out.write((value >>> 16) & 0xff);
        out.write((value >>> 8) & 0xff);
        out.write(value & 0xff);
    }
}
