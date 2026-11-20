package dev.horizon.host;

import dev.horizon.facade.DrawList;
import dev.horizon.facade.Miss;
import dev.horizon.facade.Outbox;
import java.lang.management.ManagementFactory;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.UUID;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.inventory.InventoryScreen;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.GameType;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.Vec3;

/**
 * The hooks Horizon calls over JNI (crates/horizon-java-host). Horizon boots Fabric Loader (Knot) with the
 * "horizon" GameProvider, whose entrypoint is {@link #main}: it builds the facade game and hands this class to
 * Horizon through {@link dev.horizon.loader.HostHandle}. From then on the game thread calls the static hooks
 * below at the moments vanilla would run the matching code; the mods' mixins run inside them.
 *
 * <p>Data crosses in three direct buffers, little-endian, no JNI per field: {@link #SNAPSHOT} (Horizon writes the
 * player, world and inventory once per tick, read by {@link #tick}), {@link DrawList#BUF} (what the mods drew,
 * filled by {@link #renderHud}) and {@link Outbox#BUF} (clicks, packets and messages for Horizon, drained after
 * every hook). The layouts are in crates/horizon-java-host/src/wire.rs; keep the two in step.
 *
 * <p>A hook never lets a mod's exception reach Horizon: it is logged (each distinct one once) and the hook
 * returns as if nothing happened, so one broken feature does not stop the others.
 */
public final class Bridge {
    public static final ByteBuffer SNAPSHOT = ByteBuffer.allocateDirect(4096).order(ByteOrder.LITTLE_ENDIAN);
    /** Snapshot offsets (wire.rs `snap`). */
    static final int S_FLAGS = 4, S_POS = 8, S_OLD = 32, S_ROT = 56, S_VEL = 64, S_TIME = 88, S_MODE = 104, S_SELECTED = 108,
        S_CONTAINER = 112, S_STATE = 116, S_CARRIED = 120, S_HIT = 136, S_ENTITIES = 156, S_HIT_AT = 160, S_SLOTS = 184;
    static final int F_GROUND = 1, F_CROUCH = 2, F_SPRINT = 4;

    public static String playerName = "Player";
    public static UUID playerUuid = UUID.nameUUIDFromBytes("OfflinePlayer:Player".getBytes());
    static Minecraft mc;
    static Item[] items = new Item[0];
    static long bootMs;
    private static final java.util.Set<String> LOGGED = new java.util.HashSet<>();

    /** Fabric's entrypoint (the boot thread): mod initialization runs in the facade Minecraft's constructor. */
    public static void main(String[] args) {
        try {
            mc = new Minecraft(null);
            bootMs = System.currentTimeMillis() - ManagementFactory.getRuntimeMXBean().getStartTime();
            log("facade game ready " + bootMs + " ms after JVM start");
            dev.horizon.loader.HostHandle.bridge = Bridge.class;
        } catch (Throwable t) {
            t.printStackTrace();
            dev.horizon.loader.HostHandle.error = String.valueOf(t);
        }
    }

    static void log(String s) { System.out.println("[horizon-java-host] " + s); }
    static void fail(String hook, Throwable t) {
        String key = hook + ": " + t;
        if (LOGGED.size() < 200 && LOGGED.add(key)) { log("hook " + hook + " threw (logged once): " + t); t.printStackTrace(System.out); }
    }

    // ---- setup (game thread) ----

    /** The game thread calls this once before any other hook. */
    public static void attach() {
        Thread.currentThread().setContextClassLoader(Bridge.class.getClassLoader());
        mc.horizon$setGameThread(Thread.currentThread());
    }
    public static ByteBuffer snapshotBuffer() { return SNAPSHOT; }
    public static ByteBuffer drawBuffer() { return DrawList.BUF; }
    public static ByteBuffer outboxBuffer() { return Outbox.BUF; }
    public static long bootMillis() { return bootMs; }

    /** Horizon's items, by its index (the registry order), with their max stack sizes. */
    public static void setItems(String[] ids, int[] maxStack) {
        Item[] a = new Item[ids.length];
        for (int i = 0; i < ids.length; i++) a[i] = new Item(ids[i], maxStack[i], i);
        items = a;
    }
    /** Horizon's glyph advances (index = char). */
    public static void setFont(float[] advances) { DrawList.setAdvances(advances); }
    public static String pipelineName(int id) { return DrawList.pipelineName(id); }
    public static String missReport() { return Miss.report(); }

    // ---- world ----

    /** Joined a world (ClientPacketListener.handleLogin): the level, the player and its game mode. */
    public static void joinWorld(String dimension, String name, String uuid) {
        try {
            playerName = name;
            playerUuid = UUID.fromString(uuid);
            ClientPacketListener conn = new ClientPacketListener(mc, new net.minecraft.network.Connection(net.minecraft.network.protocol.PacketFlow.CLIENTBOUND), null);
            ClientLevel level = newLevel(conn, dimension);
            LocalPlayer player = new LocalPlayer(mc, level, conn, null, null, false, false);
            mc.player = player;
            mc.gameMode = new MultiPlayerGameMode(mc, conn);
            mc.setLevel(level, null);
        } catch (Throwable t) { fail("joinWorld", t); }
    }
    /** Respawned into another dimension (Minecraft.setLevel). */
    public static void setLevel(String dimension) {
        try {
            if (mc.player == null) return;
            ClientLevel level = newLevel(mc.player.connection, dimension);
            mc.player.horizon$setLevel(level);
            mc.setLevel(level, null);
        } catch (Throwable t) { fail("setLevel", t); }
    }
    public static void disconnect() {
        try {
            if (mc.screen != null) mc.setScreen(null);
            mc.disconnect(null, false);
        } catch (Throwable t) { fail("disconnect", t); }
    }
    static ClientLevel newLevel(ClientPacketListener conn, String dimension) {
        ResourceKey<Level> key = ResourceKey.create(Registries.DIMENSION, ResourceLocation.parse(dimension));
        return new ClientLevel(conn, null, key, null, 12, 12, null, false, 0L, 63);
    }

    // ---- per tick / per frame ----

    /** Minecraft.tick, after the snapshot Horizon just wrote is applied to the facade objects. */
    public static void tick() {
        try { applySnapshot(); } catch (Throwable t) { fail("snapshot", t); }
        try { mc.tick(); } catch (Throwable t) { fail("tick", t); }
    }

    static ItemStack stack(ByteBuffer b, int off) {
        int item = b.getInt(off), count = b.getInt(off + 4);
        if (item < 0 || item >= items.length || count <= 0) return ItemStack.EMPTY;
        ItemStack s = new ItemStack(items[item], count);
        s.horizonMaxStack = b.getInt(off + 8);
        s.horizonComponents = b.getInt(off + 12);
        return s;
    }

    static void applySnapshot() {
        LocalPlayer p = mc.player;
        if (p == null) return;
        ByteBuffer b = SNAPSHOT;
        int flags = b.getInt(S_FLAGS);
        p.xo = p.xOld = b.getDouble(S_OLD); p.yo = p.yOld = b.getDouble(S_OLD + 8); p.zo = p.zOld = b.getDouble(S_OLD + 16);
        p.setPos(b.getDouble(S_POS), b.getDouble(S_POS + 8), b.getDouble(S_POS + 16));
        p.setYRot(b.getFloat(S_ROT)); p.setXRot(b.getFloat(S_ROT + 4));
        p.setDeltaMovement(new Vec3(b.getDouble(S_VEL), b.getDouble(S_VEL + 8), b.getDouble(S_VEL + 16)));
        p.setOnGround((flags & F_GROUND) != 0);
        p.setShiftKeyDown((flags & F_CROUCH) != 0);
        p.setSprinting((flags & F_SPRINT) != 0);
        if (mc.level != null) {
            mc.level.horizonGameTime = b.getLong(S_TIME); mc.level.horizonDayTime = b.getLong(S_TIME + 8);
            mc.level.horizonEntityCount = b.getInt(S_ENTITIES);
        }
        p.horizonGameMode = GameType.byId(b.getInt(S_MODE));
        Inventory inv = p.getInventory();
        inv.setSelectedSlot(b.getInt(S_SELECTED));
        int n = Math.min(b.getInt(S_SLOTS), inv.getContainerSize());
        for (int i = 0; i < n; i++) inv.setItem(i, stack(b, S_SLOTS + 4 + i * 16));
        var menu = p.containerMenu;
        if (menu != null) {
            menu.horizon$setStateId(b.getInt(S_STATE));
            menu.setCarried(stack(b, S_CARRIED));
        }
        int hit = b.getInt(S_HIT);
        Vec3 at = new Vec3(b.getDouble(S_HIT_AT), b.getDouble(S_HIT_AT + 8), b.getDouble(S_HIT_AT + 16));
        BlockPos pos = new BlockPos(b.getInt(S_HIT + 4), b.getInt(S_HIT + 8), b.getInt(S_HIT + 12));
        Direction face = Direction.from3DDataValue(b.getInt(S_HIT + 16));
        mc.hitResult = hit == 1 ? new BlockHitResult(at, face, pos, false) : BlockHitResult.miss(at, face, pos);
    }

    /**
     * One frame: Gui.render (the mods' HUD, drawn by Horizon after its own) unless a screen is open, then the open
     * facade screen's render (which also finds the hovered slot). Fills {@link DrawList#BUF}.
     */
    public static void renderHud(float partialTick, int guiWidth, int guiHeight, double guiScale, int width, int height, int fps) {
        DrawList.clear();
        try {
            var w = mc.getWindow();
            w.horizonWidth = width; w.horizonHeight = height; w.horizonGuiScale = guiScale;
            w.horizonGuiWidth = guiWidth; w.horizonGuiHeight = guiHeight;
            mc.horizonFps = fps;
            mc.horizonDeltaTracker().partialTick = partialTick;
            GuiGraphics g = new GuiGraphics(mc, null);
            if (mc.screen == null) {
                if (mc.player != null) mc.gui.render(g, mc.getDeltaTracker());
            } else {
                double mx = mc.mouseHandler.getScaledXPos(w), my = mc.mouseHandler.getScaledYPos(w);
                mc.screen.render(g, (int) mx, (int) my, partialTick);
            }
        } catch (Throwable t) { fail("renderHud", t); }
    }

    // ---- input: true = a mod consumed the event, Horizon skips its own handling ----

    static void modifiers(int mods) { Screen.horizonShift = (mods & 1) != 0; Screen.horizonCtrl = (mods & 2) != 0; Screen.horizonAlt = (mods & 4) != 0; }

    public static boolean key(int key, int scancode, int action, int mods) {
        try {
            modifiers(mods);
            mc.keyboardHandler.horizonReached = false;
            mc.keyboardHandler.keyPress(mc.getWindow().getWindow(), key, scancode, action, mods);
            return !mc.keyboardHandler.horizonReached;
        } catch (Throwable t) { fail("key", t); return false; }
    }
    public static boolean charTyped(int codepoint, int mods) {
        try { mc.keyboardHandler.charTyped(mc.getWindow().getWindow(), codepoint, mods); } catch (Throwable t) { fail("charTyped", t); }
        return false;
    }
    public static boolean mouseButton(int button, int action, int mods) {
        try {
            modifiers(mods);
            mc.mouseHandler.horizonReached = false;
            mc.mouseHandler.onPress(mc.getWindow().getWindow(), button, action, mods);
            return !mc.mouseHandler.horizonReached;
        } catch (Throwable t) { fail("mouseButton", t); return false; }
    }
    public static void mouseMove(double x, double y) {
        try { mc.mouseHandler.onMove(mc.getWindow().getWindow(), x, y); } catch (Throwable t) { fail("mouseMove", t); }
    }
    public static boolean scroll(double dx, double dy) {
        try {
            mc.mouseHandler.horizonReached = false;
            mc.mouseHandler.onScroll(mc.getWindow().getWindow(), dx, dy);
            return !mc.mouseHandler.horizonReached;
        } catch (Throwable t) { fail("scroll", t); return false; }
    }

    // ---- screens ----

    /** Horizon opened a screen: 1 = the player's inventory. Others close the facade screen for now. */
    public static void openScreen(int kind) {
        try {
            if (mc.player == null) return;
            mc.player.containerMenu = mc.player.inventoryMenu;
            mc.setScreen(kind == 1 ? new InventoryScreen(mc.player) : null);
        } catch (Throwable t) { fail("openScreen", t); }
    }
    public static void closeScreen() {
        try {
            if (mc.screen != null) mc.setScreen(null);
            if (mc.player != null) mc.player.containerMenu = mc.player.inventoryMenu;
        } catch (Throwable t) { fail("closeScreen", t); }
    }

    /** A custom payload from the server (ClientCommonPacketListenerImpl.handleCustomPayload): not routed yet. */
    public static void customPayload(String channel, byte[] data) { Miss.hit("customPayload " + channel); }

    /** Heap and class numbers for Horizon's log. */
    public static String stats() {
        var mem = ManagementFactory.getMemoryMXBean();
        return String.format("heap %.1f MB, non-heap %.1f MB, %d classes",
            mem.getHeapMemoryUsage().getUsed() / 1048576.0, mem.getNonHeapMemoryUsage().getUsed() / 1048576.0,
            ManagementFactory.getClassLoadingMXBean().getLoadedClassCount());
    }
}
