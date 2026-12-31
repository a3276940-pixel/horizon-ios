package dev.horizon.host;

import com.mojang.authlib.GameProfile;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import dev.horizon.facade.DrawList;
import dev.horizon.facade.FixedDeltaTracker;
import dev.horizon.facade.HorizonBiomes;
import dev.horizon.facade.HorizonBlockEntities;
import dev.horizon.facade.HorizonCreativeTabs;
import dev.horizon.facade.HorizonItems;
import dev.horizon.facade.HorizonModels;
import dev.horizon.facade.HorizonNbt;
import dev.horizon.facade.HorizonRecipes;
import dev.horizon.facade.Miss;
import dev.horizon.facade.Outbox;
import dev.horizon.facade.WorldDrawList;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import java.lang.management.ManagementFactory;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.EnumSet;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.UUID;
import net.minecraft.client.Camera;
import net.minecraft.client.ClientRecipeBook;
import net.minecraft.client.GuiMessage;
import net.minecraft.client.GuiMessageTag;
import net.minecraft.client.Minecraft;
import net.minecraft.client.color.block.BlockColors;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.inventory.AbstractRecipeBookScreen;
import net.minecraft.client.gui.screens.inventory.CraftingScreen;
import net.minecraft.client.gui.screens.inventory.CreativeModeInventoryScreen;
import net.minecraft.client.gui.screens.inventory.InventoryScreen;
import net.minecraft.client.gui.screens.inventory.MerchantScreen;
import net.minecraft.client.gui.screens.recipebook.RecipeBookComponent;
import net.minecraft.client.multiplayer.ClientConfigurationPacketListenerImpl;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.renderer.GameRenderer;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.RenderType;
import net.minecraft.client.renderer.block.BlockRenderDispatcher;
import net.minecraft.client.renderer.block.model.BakedQuad;
import net.minecraft.client.renderer.block.model.BlockModelPart;
import net.minecraft.client.renderer.block.model.BlockStateModel;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.component.DataComponentPatch;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.component.TypedDataComponent;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.network.Connection;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.Style;
import net.minecraft.network.chat.TextColor;
import net.minecraft.network.protocol.common.ClientboundCustomPayloadPacket;
import net.minecraft.network.protocol.configuration.ClientboundFinishConfigurationPacket;
import net.minecraft.network.protocol.game.ClientboundLoginPacket;
import net.minecraft.network.protocol.game.ClientboundPlaceGhostRecipePacket;
import net.minecraft.network.protocol.game.ClientboundPlayerInfoRemovePacket;
import net.minecraft.network.protocol.game.ClientboundPlayerInfoUpdatePacket;
import net.minecraft.network.protocol.game.ClientboundRecipeBookSettingsPacket;
import net.minecraft.network.protocol.game.ClientboundSetDefaultSpawnPositionPacket;
import net.minecraft.network.protocol.game.ClientboundSetTimePacket;
import net.minecraft.network.protocol.game.ClientboundSystemChatPacket;
import net.minecraft.network.protocol.game.ClientboundTabListPacket;
import net.minecraft.network.protocol.game.CommonPlayerSpawnInfo;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.stats.RecipeBookSettings;
import net.minecraft.util.FormattedCharSequence;
import net.minecraft.util.RandomSource;
import net.minecraft.world.Container;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.CraftingMenu;
import net.minecraft.world.inventory.MerchantMenu;
import net.minecraft.world.inventory.RecipeBookType;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.CreativeModeTab;
import net.minecraft.world.item.CreativeModeTabs;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemCooldowns;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.component.CustomData;
import net.minecraft.world.item.crafting.Ingredient;
import net.minecraft.world.item.crafting.RecipeBookCategory;
import net.minecraft.world.item.crafting.display.RecipeDisplayEntry;
import net.minecraft.world.item.crafting.display.RecipeDisplayId;
import net.minecraft.world.item.crafting.display.ShapedCraftingRecipeDisplay;
import net.minecraft.world.item.crafting.display.SlotDisplayContext;
import net.minecraft.world.item.trading.ItemCost;
import net.minecraft.world.item.trading.Merchant;
import net.minecraft.world.item.trading.MerchantOffer;
import net.minecraft.world.item.trading.MerchantOffers;
import net.minecraft.world.level.GameType;
import net.minecraft.world.level.BlockAndTintGetter;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.BlockEntityType;
import net.minecraft.world.level.block.entity.SignBlockEntity;
import net.minecraft.world.level.block.entity.SignText;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.Vec3;
import org.joml.Matrix4f;
import org.joml.Vector3f;

/**
 * The hooks Horizon calls over JNI (crates/horizon-java-host). Horizon boots Fabric Loader (Knot) with the
 * "horizon" GameProvider, whose entrypoint is {@link #main}: it builds the facade game and hands this class to
 * Horizon through {@link dev.horizon.loader.HostHandle}. From then on the game thread calls the static hooks
 * below at the moments vanilla would run the matching code; the mods' mixins run inside them.
 *
 * <p>Data crosses in direct buffers, little-endian, no JNI per field: {@link #SNAPSHOT} (Horizon writes the
 * player, world and inventory once per tick, read by {@link #tick}), {@link #WORLD} (the world snapshot),
 * {@link DrawList#BUF} (what the mods drew in the HUD, filled by {@link #renderHud}),
 * {@link WorldDrawList#BUF} / {@link #WORLD_DRAW} (world-space draws, filled by {@link #renderWorld}) and
 * {@link Outbox#BUF} (clicks, packets and messages for Horizon, drained after every hook). The layouts are in
 * crates/horizon-java-host/src/wire.rs; keep the two in step.
 *
 * <p>A hook never lets a mod's exception reach Horizon: it is logged (each distinct one once) and the hook
 * returns as if nothing happened, so one broken feature does not stop the others.
 */
public final class Bridge {
    /** Snapshot buffer (2 MiB; wire.rs `snap`, including optional stack raw-NBT tail). */
    public static final ByteBuffer SNAPSHOT = ByteBuffer.allocateDirect(2 << 20).order(ByteOrder.LITTLE_ENDIAN);
    /** World block/fluid snapshot (16 MiB; wire.rs `world::BUFFER_LEN`). */
    public static final ByteBuffer WORLD = ByteBuffer.allocateDirect(16 << 20).order(ByteOrder.LITTLE_ENDIAN);
    /** World-space draw list (4 MiB, same buffer as {@link WorldDrawList#BUF}). */
    public static final ByteBuffer WORLD_DRAW = WorldDrawList.BUF;
    /** True only while {@link #renderWorld} runs the mods' world render hooks. */
    public static volatile boolean worldRenderActive;
    /** True only while {@link #renderHud} runs the mods' HUD hooks and flushes their buffers. */
    public static volatile boolean hudRenderActive;
    /** Snapshot offsets (wire.rs `snap`). */
    static final int S_VERSION = 0, S_FLAGS = 4, S_POS = 8, S_OLD = 32, S_ROT = 56, S_VEL = 64, S_TIME = 88, S_MODE = 104, S_SELECTED = 108,
        S_CONTAINER = 112, S_STATE = 116, S_CARRIED = 120, S_HIT = 144, S_ENTITIES = 164, S_HIT_AT = 168, S_SLOTS = 192;
    /** Bytes per stack in the snapshot: item, count, max stack, components, damage, max damage. */
    static final int S_STACK = 24;
    static final int S_MAX_STACK_NBT = 32768;
    static final int F_GROUND = 1, F_CROUCH = 2, F_SPRINT = 4, F_STACK_NBT = 8;

    public static String playerName = "Player";
    public static UUID playerUuid = UUID.nameUUIDFromBytes("OfflinePlayer:Player".getBytes());
    static Minecraft mc;
    static ClientConfigurationPacketListenerImpl configConnection;
    static ClientPacketListener pendingPlayConnection;
    static Item[] items = new Item[0];
    static long bootMs;
    /** Latest parsed villager offers fed by Horizon; null until setMerchantOffers runs. */
    private static volatile MerchantOffers horizonOffers;
    /** Latest parsed recipe-book entries fed by Horizon; applied on setRecipes and again after joinWorld. */
    private static volatile List<RecipeDisplayEntry> horizonRecipes = List.of();
    /** Pending biome zoom seed / blend radius from Horizon, applied when a level and options exist. */
    private static long horizon$pendingBiomeZoomSeed;
    private static boolean horizon$hasPendingBiomeZoomSeed;
    private static int horizon$pendingBiomeBlend = Integer.MIN_VALUE;
    /** UUIDs sent by the last setPlayerList feed (for removals when the list shrinks or changes). */
    private static final Set<UUID> horizon$playerListUuids = new HashSet<>();
    private static final java.util.Set<String> LOGGED = new java.util.HashSet<>();

    /** Fabric's entrypoint (the boot thread): mod initialization runs in the facade Minecraft's constructor. */
    public static void main(String[] args) {
        try {
            loadInitialItems();
            initBlocks();
            dev.horizon.facade.HorizonEntities.init();
            dev.horizon.facade.HorizonBlockEntities.init();
            mc = new Minecraft(null);
            bootMs = System.currentTimeMillis() - ManagementFactory.getRuntimeMXBean().getStartTime();
            log("facade game ready " + bootMs + " ms after JVM start");
            dev.horizon.loader.HostHandle.bridge = Bridge.class;
        } catch (Throwable t) {
            t.printStackTrace();
            dev.horizon.loader.HostHandle.error = String.valueOf(t);
        }
    }

    /** Block, fluid and property registries plus the Blocks.* / Fluids.* constants mods read directly. */
    static void initBlocks() {
        dev.horizon.facade.HorizonBlocks.init();
    }

    /** Horizon writes its item registry to itemsFile before boot; load it before mod initializers resolve items. */
    static void loadInitialItems() {
        String path = System.getProperty("horizon.itemsFile");
        if (path == null || path.isEmpty()) return;
        try {
            var lines = java.nio.file.Files.readAllLines(java.nio.file.Path.of(path), java.nio.charset.StandardCharsets.UTF_8);
            java.util.List<String> ids = new java.util.ArrayList<>();
            java.util.List<Integer> max = new java.util.ArrayList<>();
            for (String line : lines) {
                if (line.isEmpty()) continue;
                int tab = line.indexOf('\t');
                if (tab < 0) continue;
                max.add(Integer.parseInt(line.substring(0, tab).trim()));
                ids.add(line.substring(tab + 1));
            }
            if (!ids.isEmpty()) {
                int[] maxArr = new int[max.size()];
                for (int i = 0; i < maxArr.length; i++) maxArr[i] = max.get(i);
                setItems(ids.toArray(new String[0]), maxArr);
            }
        } catch (Throwable t) { log("could not load initial items file: " + t); }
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
    public static ByteBuffer worldBuffer() { return WORLD; }
    public static ByteBuffer drawBuffer() { return DrawList.BUF; }
    public static ByteBuffer worldDrawBuffer() { return WORLD_DRAW; }
    public static ByteBuffer outboxBuffer() { return Outbox.BUF; }
    public static long bootMillis() { return bootMs; }

    /** Horizon's items, by its index (the registry order), with their max stack sizes. */
    public static void setItems(String[] ids, int[] maxStack) {
        Item[] old = items;
        Item[] a = new Item[ids.length];
        net.minecraft.core.registries.BuiltInRegistries.horizon$clearItems();
        for (int i = 0; i < ids.length; i++) {
            Item keep = null;
            for (Item it : old) {
                if (it != null && it.horizonId.equals(ids[i]) && it.horizonIndex == i && it.horizonMaxStack == maxStack[i]) { keep = it; break; }
            }
            a[i] = keep != null ? keep : new Item(ids[i], maxStack[i], i);
            net.minecraft.core.registries.BuiltInRegistries.horizon$setItem(ids[i], a[i]);
        }
        items = a;
        try { HorizonItems.horizon$setRegistry(a); } catch (Throwable t) { fail("setItems", t); }
        // Initialize the vanilla Items.* constants mods read directly (Items.STICK, Items.AIR, ...).
        try {
            for (var f : net.minecraft.world.item.Items.class.getDeclaredFields()) {
                if (!java.lang.reflect.Modifier.isStatic(f.getModifiers()) || java.lang.reflect.Modifier.isFinal(f.getModifiers())) continue;
                if (f.getType() != Item.class) continue;
                String id = "minecraft:" + dev.horizon.facade.HorizonBlocks.namedField(f.getName()).toLowerCase(java.util.Locale.ROOT);
                net.minecraft.resources.ResourceLocation rl = net.minecraft.resources.ResourceLocation.tryParse(id);
                Object h = net.minecraft.core.registries.BuiltInRegistries.ITEM.getOptional(rl).orElse(null);
                if (h != null) { f.setAccessible(true); f.set(null, h); }
            }
        } catch (Throwable t) { log("could not fill Items constants: " + t); }
    }
    /** Horizon's glyph advances (index = char). */
    public static void setFont(float[] advances) { DrawList.setAdvances(advances); }
    /** Horizon's shared-atlas sprites: ids[i] has 6 floats in rects (u0, v0, u1, v1, pixel width, pixel height). */
    public static void setSprites(String[] ids, float[] rects) {
        try { dev.horizon.facade.HorizonSprites.set(ids, rects); } catch (Throwable t) { fail("setSprites", t); }
    }
    public static String pipelineName(int id) { return DrawList.pipelineName(id); }
    public static String missReport() { return Miss.report(); }

    // ---- data feeds (game thread) ----

    /** Baked block models (`wire.rs::encode_block_models`); malformed blobs keep the previous table. */
    public static void setBlockModels(byte[] data) {
        try { HorizonModels.set(data); } catch (Throwable t) { fail("setBlockModels", t); }
    }

    /** Biome colours: seven packed 0xRRGGBB values (grass, foliage, dry foliage, water, sky, fog, water fog) per biome id. */
    public static void setBiomeColors(String[] ids, int[] colors) {
        try { HorizonBiomes.setColors(ids, colors); } catch (Throwable t) { fail("setBiomeColors", t); }
    }

    /** The vanilla biome zoom seed (already obfuscated): applied to the level now or on the next join. */
    public static void setBiomeZoomSeed(long seed) {
        try {
            horizon$pendingBiomeZoomSeed = seed;
            horizon$hasPendingBiomeZoomSeed = true;
            if (mc != null && mc.level != null) mc.level.horizon$setBiomeZoomSeed(seed);
        } catch (Throwable t) { fail("setBiomeZoomSeed", t); }
    }

    /** The biome blend radius (clamped 0..7; 0 disables blending): applied to options and tint caches. */
    public static void setBiomeBlend(int radius) {
        try {
            int clamped = Math.max(0, Math.min(7, radius));
            horizon$pendingBiomeBlend = clamped;
            if (mc != null && mc.options != null) mc.options.horizon$setBiomeBlendRadius(clamped);
            if (mc != null && mc.level instanceof ClientLevel clientLevel) clientLevel.clearTintCaches();
        } catch (Throwable t) { fail("setBiomeBlend", t); }
    }

    /** Applies the pending biome feeds to a freshly created level and the facade options. */
    private static void horizon$applyBiomeSettings(ClientLevel level) {
        try {
            if (mc != null && mc.options != null && horizon$pendingBiomeBlend != Integer.MIN_VALUE) {
                mc.options.horizon$setBiomeBlendRadius(horizon$pendingBiomeBlend);
            }
        } catch (Throwable t) { fail("setBiomeBlend", t); }
        try {
            if (level != null && horizon$hasPendingBiomeZoomSeed) {
                level.horizon$setBiomeZoomSeed(horizon$pendingBiomeZoomSeed);
            }
        } catch (Throwable t) { fail("setBiomeZoomSeed", t); }
    }

    /** Crafting recipes (`wire.rs::encode_recipes`); applied immediately when a player is joined. */
    public static void setRecipes(byte[] data) {
        try {
            List<RecipeDisplayEntry> entries = HorizonRecipes.parseRecipes(data);
            horizonRecipes = entries;
            applyRecipes();
        } catch (Throwable t) { fail("setRecipes", t); }
    }

    /** Creative tabs (`wire.rs::encode_creative_tabs`); malformed blobs keep the previous tabs. */
    public static void setCreativeTabs(byte[] data) {
        try {
            HorizonCreativeTabs.parse(data);
        } catch (Throwable t) { fail("setCreativeTabs", t); }
    }

    /** Pushes the latest fed recipes into the joined player's ClientRecipeBook. */
    private static void applyRecipes() {
        Minecraft m = mc;
        if (m == null || m.player == null) return;
        ClientRecipeBook book = m.player.getRecipeBook();
        if (book == null) return;
        List<RecipeDisplayEntry> entries = horizonRecipes;
        book.clear();
        for (RecipeDisplayEntry entry : entries) {
            if (entry != null) book.add(entry);
        }
    }

    /** Villager trade offers (`wire.rs::encode_merchant_offers`); updates an open merchant menu too. */
    public static void setMerchantOffers(byte[] data) {
        try {
            MerchantOffers offers = HorizonRecipes.parseOffers(data);
            horizonOffers = offers;
            Minecraft m = mc;
            if (m != null && m.player != null && m.player.containerMenu instanceof MerchantMenu menu) {
                menu.setOffers(offers);
            }
        } catch (Throwable t) { fail("setMerchantOffers", t); }
    }

    /** Screen items: containers, slots, cursor, player inventory and data (`wire.rs::encode_screen_ops`). */
    public static void setScreenItems(byte[] data) {
        try { HorizonScreenItems.apply(data); } catch (Throwable t) { fail("setScreenItems", t); }
    }

    // ---- world ----

    /** Joined a world (ClientPacketListener.handleLogin): the level, the player and its game mode. */
    public static void joinWorld(String dimension, String name, String uuid) {
        try {
            dev.horizon.facade.HorizonWorld.clear(WORLD);
            playerName = name;
            playerUuid = UUID.fromString(uuid);
            ClientPacketListener conn = pendingPlayConnection;
            pendingPlayConnection = null;
            if (conn == null) conn = new ClientPacketListener(mc, new Connection(net.minecraft.network.protocol.PacketFlow.CLIENTBOUND), null);
            conn.horizon$setProfile(name, uuid);
            ClientLevel level = newLevel(conn, dimension);
            LocalPlayer player = new LocalPlayer(mc, level, conn, null, new ClientRecipeBook(), false, false);
            mc.player = player;
            mc.gameMode = new MultiPlayerGameMode(mc, conn);
            mc.setLevel(level, null);
            try { applyRecipes(); } catch (Throwable t) { fail("recipes", t); }
            // Fabric networking: register the Servux channels and answer Carpet's hello before handleLogin's
            // JOIN hook runs, so Mods' canSend() gates pass on their first metadata request.
            customPayload("minecraft:register", "servux:tweaks\0servux:litematics\0servux:structures\0servux:entity_data\0servux:hud_metadata\0servux:debug_service".getBytes(StandardCharsets.US_ASCII));
            customPayload("carpet:hello", new byte[0]);
            CommonPlayerSpawnInfo spawn = new CommonPlayerSpawnInfo(
                level.dimensionTypeRegistration(), level.dimension(), 0L, GameType.SURVIVAL, GameType.SURVIVAL,
                false, false, java.util.Optional.empty(), 0, 63);
            conn.handleLogin(new ClientboundLoginPacket(player.getId(), false, java.util.Set.of(level.dimension()), 20, 12, 12,
                false, true, false, spawn, false));
        } catch (Throwable t) { fail("joinWorld", t); }
    }
    /** Respawned into another dimension (Minecraft.setLevel). */
    public static void setLevel(String dimension) {
        try {
            dev.horizon.facade.HorizonWorld.clear(WORLD);
            if (mc.player == null) return;
            ClientLevel level = newLevel(mc.player.connection, dimension);
            mc.player.horizon$setLevel(level);
            mc.setLevel(level, null);
        } catch (Throwable t) { fail("setLevel", t); }
    }
    public static void disconnect() {
        try {
            ClientConfigurationPacketListenerImpl config = configConnection;
            configConnection = null;
            pendingPlayConnection = null;
            horizon$playerListUuids.clear();
            Outbox.configuring = false;
            if (config != null) {
                try { config.horizon$disconnect(); } catch (Throwable t) { fail("disconnect", t); }
            }
            dev.horizon.facade.HorizonWorld.clear(WORLD);
            if (mc.screen != null) mc.setScreen(null);
            mc.disconnect(null, false);
        } catch (Throwable t) { fail("disconnect", t); }
    }
    static ClientLevel newLevel(ClientPacketListener conn, String dimension) {
        ResourceKey<Level> key = ResourceKey.create(Registries.DIMENSION, ResourceLocation.parse(dimension));
        ClientLevel level = new ClientLevel(conn, null, key, null, 12, 12, null, false, 0L, 63);
        horizon$applyBiomeSettings(level);
        return level;
    }

    // ---- per tick / per frame ----

    /** Minecraft.tick, after the snapshots Horizon just wrote are applied to the facade objects. */
    public static void tick() {
        try { applySnapshot(); } catch (Throwable t) { fail("snapshot", t); }
        try { dev.horizon.facade.HorizonWorld.apply(WORLD, mc.level, mc.player); } catch (Throwable t) { fail("world", t); }
        if (mc.level != null) mc.level.horizonEntityCount = dev.horizon.facade.HorizonWorld.entityCount();
        try { mc.tick(); } catch (Throwable t) { fail("tick", t); }
    }

    static ItemStack stack(ByteBuffer b, int off) {
        return stack(b, off, null);
    }

    static ItemStack stack(ByteBuffer b, int off, byte[] nbt) {
        int item = b.getInt(off), count = b.getInt(off + 4);
        if (item < 0 || item >= items.length || count <= 0) return ItemStack.EMPTY;
        ItemStack base = new ItemStack(items[item], count);
        base.horizonMaxStack = b.getInt(off + 8);
        base.horizonComponents = b.getInt(off + 12);
        base.horizonDamage = b.getInt(off + 16);
        base.horizonMaxDamage = b.getInt(off + 20);
        if (nbt == null || nbt.length == 0) return base;
        try {
            CompoundTag tag = HorizonNbt.readNetworkNbt(nbt);
            ItemStack parsed = ItemStack.parse(null, tag).orElse(ItemStack.EMPTY);
            if (!parsed.isEmpty()) {
                if (base.horizonDamage > 0 && parsed.getDamageValue() == 0) parsed.setDamageValue(base.horizonDamage);
                if (base.horizonMaxDamage > 0 && parsed.getMaxDamage() == 0) parsed.horizonMaxDamage = base.horizonMaxDamage;
                if (base.horizonMaxStack > 0 && parsed.horizonMaxStack == 0) parsed.horizonMaxStack = base.horizonMaxStack;
                if (base.horizonComponents != 0 && parsed.horizonComponents == 0) parsed.horizonComponents = base.horizonComponents;
                return parsed;
            }
        } catch (Throwable ignored) {
            // malformed NBT falls back to the wire fields
        }
        return base;
    }

    static void applySnapshot() {
        LocalPlayer p = mc.player;
        if (p == null) return;
        ByteBuffer b = SNAPSHOT;
        int version = b.getInt(S_VERSION);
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
        int slotCount = b.getInt(S_SLOTS);
        int wireSlots = Math.max(slotCount, 0);
        int n = Math.min(wireSlots, inv.getContainerSize());
        ItemStack carried = stack(b, S_CARRIED);
        ItemStack[] slotStacks = new ItemStack[n];
        for (int i = 0; i < n; i++) {
            slotStacks[i] = stack(b, S_SLOTS + 4 + i * S_STACK);
        }
        // Item cooldowns follow the slots: i32 tick, i32 count, then (i16 group_len, group bytes, i32 start, i32 end)*.
        int tailPos = -1;
        long cdPos = (long) S_SLOTS + 4L + (long) wireSlots * S_STACK;
        if (cdPos >= 0L && cdPos + 8L <= b.capacity()) {
            int at = (int) cdPos;
            int tick = b.getInt(at);
            int cdCount = b.getInt(at + 4);
            var cooldowns = p.getCooldowns();
            if (cooldowns != null) cooldowns.horizon$reset(tick);
            int off = at + 8;
            boolean ok = cdCount >= 0;
            for (int i = 0; ok && i < cdCount; i++) {
                if (off < 0 || off + 2 > b.capacity()) { ok = false; break; }
                int len = b.getShort(off);
                if (len < 0) { ok = false; break; }
                off += 2;
                if (len > b.capacity() - off - 8) { ok = false; break; }
                int start = b.getInt(off + len);
                int end = b.getInt(off + len + 4);
                if (cooldowns != null && len > 0) {
                    byte[] groupBytes = new byte[len];
                    for (int k = 0; k < len; k++) groupBytes[k] = b.get(off + k);
                    ResourceLocation group = ResourceLocation.tryParse(new String(groupBytes, StandardCharsets.UTF_8));
                    if (group != null) cooldowns.horizon$add(group, start, end);
                }
                off += len + 8;
            }
            if (ok) tailPos = off;
        }
        // Version 2 sparse stack raw-NBT tail: i32 count, then (u16 index, u16 len, bytes)* with
        // index 0 = carried and 1+i = slot i. The whole tail is validated before any entry is
        // applied, so a malformed or truncated tail keeps the base stacks.
        if (tailPos >= 0 && version >= 2 && (flags & F_STACK_NBT) != 0 && tailPos + 4 <= b.capacity()) {
            int cnt = b.getInt(tailPos);
            int off = tailPos + 4;
            boolean ok = cnt >= 0 && (long) cnt <= (long) wireSlots + 1L;
            int lastIndex = -1;
            ItemStack tailCarried = carried;
            ItemStack[] tailSlots = slotStacks.clone();
            for (int i = 0; ok && i < cnt; i++) {
                if (off < 0 || off + 4 > b.capacity()) { ok = false; break; }
                int index = b.getShort(off) & 0xffff;
                int len = b.getShort(off + 2) & 0xffff;
                off += 4;
                if (index <= lastIndex || index > wireSlots || len < 1 || len > S_MAX_STACK_NBT
                        || len > b.capacity() - off) {
                    ok = false;
                    break;
                }
                lastIndex = index;
                byte[] nbt = new byte[len];
                for (int k = 0; k < len; k++) nbt[k] = b.get(off + k);
                int baseOffset = index == 0 ? S_CARRIED : S_SLOTS + 4 + (index - 1) * S_STACK;
                if (baseOffset < 0 || baseOffset + S_STACK > b.capacity()) { ok = false; break; }
                ItemStack parsed = stack(b, baseOffset, nbt);
                if (index == 0) tailCarried = parsed;
                else if (index - 1 < n) tailSlots[index - 1] = parsed;
                off += len;
            }
            if (ok) {
                carried = tailCarried;
                slotStacks = tailSlots;
            }
        }
        for (int i = 0; i < n; i++) inv.setItem(i, slotStacks[i] != null ? slotStacks[i] : ItemStack.EMPTY);
        var menu = p.containerMenu;
        if (menu != null) {
            menu.horizon$setStateId(b.getInt(S_STATE));
            menu.setCarried(carried);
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
            MultiBufferSource.BufferSource bs = MultiBufferSource.immediate(null);
            GuiGraphics g = new GuiGraphics(mc, bs);
            hudRenderActive = true;
            try {
                if (mc.screen == null) {
                    if (mc.player != null) mc.gui.render(g, mc.getDeltaTracker());
                } else {
                    double mx = mc.mouseHandler.getScaledXPos(w), my = mc.mouseHandler.getScaledYPos(w);
                    mc.screen.renderWithTooltip(g, (int) mx, (int) my, partialTick);
                }
            } finally {
                try {
                    g.flush();
                    bs.endBatch();
                } catch (Throwable t) {
                    fail("renderHud", t);
                } finally {
                    hudRenderActive = false;
                }
            }
        } catch (Throwable t) { fail("renderHud", t); }
    }

    /**
     * One world frame: runs the mods' world-space render hooks through {@code LevelRenderer.renderLevel}
     * (MaLiLib's pre-weather and world-last passes, Litematica's schematic/overlay renderers, DebugRenderer
     * hooks) and fills {@link WorldDrawList#BUF} (the {@link #WORLD_DRAW} direct buffer), which Horizon reads
     * after this returns. The buffer is reset before the hooks run and kept afterwards.
     *
     * @param partialTick frame partial tick (0..1)
     * @param camX camera eye X in world coordinates
     * @param camY camera eye Y in world coordinates
     * @param camZ camera eye Z in world coordinates
     * @param yRot camera yaw in degrees (0 = south, 90 = west)
     * @param xRot camera pitch in degrees (positive = looking down)
     * @param fov vertical field of view in degrees
     * @param width framebuffer width in pixels (updates the window size when > 0)
     * @param height framebuffer height in pixels (updates the window size when > 0)
     * @param depthFar far depth (the near plane of Horizon's reversed zero-to-one projection)
     */
    public static void renderWorld(float partialTick, double camX, double camY, double camZ, float yRot, float xRot, float fov, int width, int height, float depthFar) {
        WorldDrawList.reset();
        if (mc == null || mc.level == null) return;
        Matrix4f currentProjection = RenderSystem.getProjectionMatrix();
        Matrix4f oldProjection = currentProjection != null ? new Matrix4f(currentProjection) : new Matrix4f();
        float[] oldColor = RenderSystem.getShaderColor().clone();
        float oldLineWidth = RenderSystem.getShaderLineWidth();
        Vector3f oldOffset = new Vector3f(RenderSystem.getModelOffset());
        boolean pushed = false;
        try {
            mc.horizonDeltaTracker().partialTick = partialTick;
            var w = mc.getWindow();
            if (w != null) {
                if (width > 0) w.horizonWidth = width;
                if (height > 0) w.horizonHeight = height;
            }
            GameRenderer gameRenderer = mc.gameRenderer;
            Camera camera = gameRenderer.getMainCamera();
            camera.horizon$setEntity(mc.getCameraEntity());
            camera.horizon$setView(camX, camY, camZ, yRot, xRot, partialTick);
            gameRenderer.horizon$setFov(fov);
            gameRenderer.horizon$setDepthFar(depthFar);
            // The world is rendered camera-relative: vertices use world-oriented offsets from the camera,
            // and the model-view / position matrix is the camera's world-to-view rotation.
            Matrix4f viewMatrix = new Matrix4f().rotation(camera.rotation()).invert();
            Matrix4f projectionMatrix = gameRenderer.getProjectionMatrix(partialTick);
            RenderSystem.getModelViewStack().pushMatrix();
            pushed = true;
            RenderSystem.horizon$setModelView(viewMatrix);
            RenderSystem.setProjectionMatrix(projectionMatrix);
            RenderSystem.setShaderColor(1.0F, 1.0F, 1.0F, 1.0F);
            RenderSystem.resetModelOffset();
            RenderSystem.lineWidth(1.0F);
            mc.renderBuffers().bufferSource().endBatch();
            mc.renderBuffers().crumblingBufferSource().endBatch();
            worldRenderActive = true;
            FixedDeltaTracker delta = new FixedDeltaTracker();
            delta.partialTick = partialTick;
            mc.levelRenderer.renderLevel(null, delta, false, camera, gameRenderer, viewMatrix, projectionMatrix);
        } catch (Throwable t) { fail("renderWorld", t); }
        finally {
            worldRenderActive = false;
            if (pushed) RenderSystem.getModelViewStack().popMatrix();
            RenderSystem.setProjectionMatrix(oldProjection);
            RenderSystem.setShaderColor(oldColor[0], oldColor[1], oldColor[2], oldColor[3]);
            RenderSystem.lineWidth(oldLineWidth);
            RenderSystem.setModelOffset(oldOffset.x, oldOffset.y, oldOffset.z);
            try {
                mc.renderBuffers().bufferSource().endBatch();
                mc.renderBuffers().crumblingBufferSource().endBatch();
            } catch (Throwable t) { fail("renderWorld", t); }
        }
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

    /** Horizon opened a screen: 1 = inventory, 2 = merchant, 3 = crafting table, 4 = creative inventory. Others close the facade screen. */
    public static void openScreen(int kind) {
        openScreen(kind, 0, "");
    }

    /**
     * Horizon opened a screen with the server menu's container id and an optional title component
     * JSON (empty for the screen's default): 1 = inventory, 2 = merchant, 3 = crafting table,
     * 4 = creative inventory. Others close the facade screen.
     */
    public static void openScreen(int kind, int containerId, String titleJson) {
        try {
            if (mc.player == null) return;
            Component customTitle = titleJson == null || titleJson.isEmpty()
                ? null : dev.horizon.facade.HorizonComponents.parseJson(titleJson);
            if (kind == 2) {
                MerchantOffers offers = horizonOffers;
                MerchantMenu menu = new MerchantMenu(containerId, mc.player.getInventory(),
                    offers != null ? new HorizonMerchant(offers) : new SampleMerchant());
                mc.player.containerMenu = menu;
                Component title = customTitle != null ? customTitle : Component.translatable("merchant.trades");
                mc.setScreen(new MerchantScreen(menu, mc.player.getInventory(), title));
                return;
            }
            if (kind == 3) {
                CraftingMenu menu = new CraftingMenu(containerId, mc.player.getInventory());
                mc.player.containerMenu = menu;
                Component title = customTitle != null ? customTitle : Component.translatable("container.crafting");
                mc.setScreen(new CraftingScreen(menu, mc.player.getInventory(), title));
                return;
            }
            if (kind == 4) {
                mc.player.containerMenu = mc.player.inventoryMenu;
                mc.setScreen(new CreativeModeInventoryScreen(mc.player));
                return;
            }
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

    /** A custom payload from the server (ClientCommonPacketListenerImpl.handleCustomPayload). */
    public static void customPayload(String channel, byte[] data) {
        try {
            ClientPacketListener conn = mc.getConnection();
            if (conn == null || channel == null) return;
            ResourceLocation id = ResourceLocation.parse(channel);
            ByteBuf raw = Unpooled.buffer();
            try {
                RegistryFriendlyByteBuf buf = new RegistryFriendlyByteBuf(raw, RegistryAccess.EMPTY);
                buf.writeResourceLocation(id);
                if (data != null) buf.writeBytes(data);
                conn.handleCustomPayload(ClientboundCustomPayloadPacket.GAMEPLAY_STREAM_CODEC.decode(buf));
            } finally {
                raw.release();
            }
        } catch (Throwable t) { fail("customPayload", t); }
    }

    // ---- configuration phase ----

    /** Horizon entered the configuration phase: create the configuration listener Fabric's addons attach to. */
    public static void beginConfiguration() {
        try {
            if (configConnection != null) return;
            Outbox.configuring = true;
            Connection connection = new Connection(net.minecraft.network.protocol.PacketFlow.CLIENTBOUND);
            configConnection = new ClientConfigurationPacketListenerImpl(mc, connection, null);
            connection.setupInboundProtocol(null, configConnection);
        } catch (Throwable t) {
            Outbox.configuring = false;
            configConnection = null;
            fail("beginConfiguration", t);
        }
    }

    /** A configuration-phase custom payload from the server (ClientboundCustomPayloadPacket.CONFIG_STREAM_CODEC). */
    public static void configCustomPayload(String channel, byte[] data) {
        try {
            ClientConfigurationPacketListenerImpl conn = configConnection;
            if (conn == null || channel == null) return;
            ResourceLocation id = ResourceLocation.tryParse(channel);
            if (id == null) return;
            ByteBuf raw = Unpooled.buffer();
            try {
                FriendlyByteBuf buf = new FriendlyByteBuf(raw);
                buf.writeResourceLocation(id);
                if (data != null) buf.writeBytes(data);
                conn.handleCustomPayload(ClientboundCustomPayloadPacket.CONFIG_STREAM_CODEC.decode(buf));
            } finally {
                raw.release();
            }
        } catch (Throwable t) { fail("configCustomPayload", t); }
    }

    /** The server finished configuration: build the play listener and switch the connection to it. */
    public static void finishConfiguration() {
        try {
            ClientConfigurationPacketListenerImpl conn = configConnection;
            configConnection = null;
            Outbox.configuring = false;
            if (conn != null) conn.handleConfigurationFinished(ClientboundFinishConfigurationPacket.INSTANCE);
        } catch (Throwable t) { fail("finishConfiguration", t); }
    }

    /** Configuration was aborted: drop the configuration listener and any pending play listener. */
    public static void abortConfiguration() {
        try {
            ClientConfigurationPacketListenerImpl conn = configConnection;
            configConnection = null;
            pendingPlayConnection = null;
            Outbox.configuring = false;
            if (conn != null) conn.horizon$disconnect();
        } catch (Throwable t) { fail("abortConfiguration", t); }
    }

    /** ClientConfigurationPacketListenerImpl.handleConfigurationFinished hands its play listener to joinWorld. */
    public static void horizon$setPendingPlay(ClientPacketListener play) { pendingPlayConnection = play; }

    // ---- play packets MiniHUD's MixinClientPlayNetworkHandler observes ----

    public static void tabList(String header, String footer) {
        try {
            ClientPacketListener conn = mc == null ? null : mc.getConnection();
            if (conn == null) return;
            conn.handleTabListCustomisation(new ClientboundTabListPacket(
                Component.literal(header == null ? "" : header), Component.literal(footer == null ? "" : footer)));
        } catch (Throwable t) { fail("tabList", t); }
    }

    /** The tab list header and footer as JSON text components (`Bridge.tabListJson`). */
    public static void tabListJson(String headerJson, String footerJson) {
        try {
            ClientPacketListener conn = mc == null ? null : mc.getConnection();
            if (conn == null) return;
            Component header = headerJson == null || headerJson.isEmpty()
                ? Component.literal("") : dev.horizon.facade.HorizonComponents.parseJson(headerJson);
            Component footer = footerJson == null || footerJson.isEmpty()
                ? Component.literal("") : dev.horizon.facade.HorizonComponents.parseJson(footerJson);
            conn.handleTabListCustomisation(new ClientboundTabListPacket(header, footer));
        } catch (Throwable t) { fail("tabListJson", t); }
    }

    public static void setTime(long gameTime) {
        try {
            ClientPacketListener conn = mc == null ? null : mc.getConnection();
            if (conn == null) return;
            conn.handleSetTime(new ClientboundSetTimePacket(gameTime, 0L, false));
        } catch (Throwable t) { fail("setTime", t); }
    }

    public static void setSpawn(int x, int y, int z) {
        try {
            ClientPacketListener conn = mc == null ? null : mc.getConnection();
            if (conn == null) return;
            conn.handleSetSpawn(new ClientboundSetDefaultSpawnPositionPacket(new BlockPos(x, y, z), 0.0F));
        } catch (Throwable t) { fail("setSpawn", t); }
    }

    public static void systemChat(String text, boolean overlay) {
        try {
            ClientPacketListener conn = mc == null ? null : mc.getConnection();
            if (conn == null) return;
            conn.handleSystemChat(new ClientboundSystemChatPacket(Component.literal(text == null ? "" : text), overlay));
        } catch (Throwable t) { fail("systemChat", t); }
    }

    /** A system chat line as a JSON text component, and whether it is the action bar. */
    public static void systemChatJson(String json, boolean overlay) {
        try {
            ClientPacketListener conn = mc == null ? null : mc.getConnection();
            if (conn == null) return;
            conn.handleSystemChat(new ClientboundSystemChatPacket(
                dev.horizon.facade.HorizonComponents.parseJson(json), overlay));
        } catch (Throwable t) { fail("systemChatJson", t); }
    }

    /**
     * A player chat line as a JSON text component, its message signature bytes (empty/null for
     * unsigned or disguised chat) and its trust tag: 0 normal, 1 modified, 2 not secure, 3 error.
     */
    public static void playerChatJson(String json, byte[] signature, int tag) {
        try {
            Component content = json == null || json.isEmpty()
                ? Component.empty() : dev.horizon.facade.HorizonComponents.parseJson(json);
            net.minecraft.network.chat.MessageSignature sig = null;
            if (signature != null && signature.length > 0) {
                sig = new net.minecraft.network.chat.MessageSignature(signature);
            }
            GuiMessageTag guiTag = null;
            if (tag == 1) guiTag = GuiMessageTag.chatModified("");
            else if (tag == 2) guiTag = GuiMessageTag.chatNotSecure();
            else if (tag == 3) guiTag = GuiMessageTag.chatError();
            ClientPacketListener conn = mc == null ? null : mc.getConnection();
            if (conn != null) {
                conn.handlePlayerChat(content, sig, guiTag);
            } else if (mc != null && mc.gui != null && mc.gui.getChat() != null) {
                mc.gui.getChat().addMessage(content, sig, guiTag);
            }
        } catch (Throwable t) { fail("playerChatJson", t); }
    }

    /** Diagnostic query: the Bridge player-chat feed adds a tagged line with its signature. */
    public static String probePlayerChatFeed() {
        try {
            if (mc == null || mc.gui == null) return "ok=false no-gui";
            ChatComponent chat = mc.gui.getChat();
            if (chat == null) return "ok=false no-chat";
            int before = chat.horizon$messageCount();
            byte[] signature = new byte[256];
            signature[0] = 1;
            signature[1] = 2;
            signature[2] = 3;
            playerChatJson("{\"text\":\"Player says hi\",\"color\":\"gold\"}", signature, 1);
            int after = chat.horizon$messageCount();
            GuiMessage newest = chat.horizon$lastGuiMessage();
            boolean added = after == before + 1 && newest != null;
            Component content = newest != null ? newest.content() : null;
            boolean contentOk = content != null && "Player says hi".equals(content.getString());
            Style style = content != null ? content.getStyle() : null;
            boolean colorOk = style != null && style.getColor() != null
                && (style.getColor().getValue() & 0xFFFFFF) == 0xFFAA00;
            boolean signatureOk = newest != null && newest.signature() != null
                && newest.signature().bytes() != null && newest.signature().bytes().length == 256;
            GuiMessageTag tag = newest != null ? newest.tag() : null;
            boolean tagOk = tag != null && tag.icon() != null;
            boolean iconOk = newest != null && newest.icon() != null
                && newest.icon().width > 0 && newest.icon().height > 0;
            boolean horizonOk = chat.horizon$messageCount() == after
                && chat.horizon$lastTag() != null;
            boolean ok = added && contentOk && colorOk && signatureOk && tagOk && iconOk
                && horizonOk;
            return (ok ? "ok=true " : "ok=false ")
                + "added=" + added + " content=" + contentOk + " color=" + colorOk
                + " signature=" + signatureOk + " tag=" + tagOk + " icon=" + iconOk
                + " horizon=" + horizonOk + " before=" + before + " after=" + after;
        } catch (Throwable t) {
            return "ok=false error=" + t;
        }
    }

    // ---- player list, recipe book settings, ghost recipe ----

    private static String horizon$readUtf8(ByteBuffer buf, String what) throws java.nio.charset.CharacterCodingException {
        if (buf.remaining() < 2) throw new IllegalArgumentException(what + ": truncated length");
        int len = buf.getShort() & 0xffff;
        if (len > buf.remaining()) throw new IllegalArgumentException(what + ": truncated string");
        if (len == 0) return "";
        byte[] bytes = new byte[len];
        buf.get(bytes);
        java.nio.charset.CharsetDecoder decoder = StandardCharsets.UTF_8.newDecoder()
            .onMalformedInput(java.nio.charset.CodingErrorAction.REPORT)
            .onUnmappableCharacter(java.nio.charset.CodingErrorAction.REPORT);
        return decoder.decode(ByteBuffer.wrap(bytes)).toString();
    }

    /**
     * Player list entries (tab list, wire.rs `encode_player_list`): i32 count (0..1024), then per entry
     * u64 uuidHi, u64 uuidLo, str name, str display_name_json, i32 game_mode, i32 latency, u8 listed,
     * i32 list_order, u8 show_hat. Malformed blobs keep the previous list.
     */
    public static void setPlayerList(byte[] data) {
        try {
            if (data == null) throw new IllegalArgumentException("player list: null");
            ByteBuffer buf = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN);
            if (buf.remaining() < 4) throw new IllegalArgumentException("player list: truncated count");
            int count = buf.getInt();
            if (count < 0 || count > 1024) throw new IllegalArgumentException("player list: bad count " + count);
            List<ClientboundPlayerInfoUpdatePacket.Entry> entries = new ArrayList<>(count);
            Set<UUID> next = new HashSet<>();
            for (int i = 0; i < count; i++) {
                if (buf.remaining() < 16) throw new IllegalArgumentException("player list: truncated uuid");
                long uuidHi = buf.getLong();
                long uuidLo = buf.getLong();
                UUID uuid = new UUID(uuidHi, uuidLo);
                String name = horizon$readUtf8(buf, "player list name");
                if (name.isEmpty()) throw new IllegalArgumentException("player list: empty name");
                String displayJson = horizon$readUtf8(buf, "player list display name");
                Component display = displayJson.isEmpty() ? null
                    : dev.horizon.facade.HorizonComponents.parseJson(displayJson);
                if (buf.remaining() < 14) throw new IllegalArgumentException("player list: truncated entry");
                int gameMode = buf.getInt();
                int latency = buf.getInt();
                int listed = buf.get() & 0xff;
                if (listed != 0 && listed != 1) throw new IllegalArgumentException("player list: bad listed " + listed);
                int listOrder = buf.getInt();
                int showHat = buf.get() & 0xff;
                if (showHat != 0 && showHat != 1) throw new IllegalArgumentException("player list: bad show_hat " + showHat);
                GameType mode = GameType.byId(gameMode);
                if (mode == null) mode = GameType.SURVIVAL;
                GameProfile profile = new GameProfile(uuid, name);
                ClientboundPlayerInfoUpdatePacket.Entry entry = new ClientboundPlayerInfoUpdatePacket.Entry(
                    uuid, profile, listed != 0, latency, mode, display, showHat != 0, listOrder, null);
                entries.add(entry);
                next.add(uuid);
            }
            if (buf.hasRemaining()) throw new IllegalArgumentException("player list: trailing bytes");
            ClientPacketListener conn = mc == null ? null : mc.getConnection();
            if (conn == null) return;
            List<UUID> removed = new ArrayList<>();
            for (UUID id : horizon$playerListUuids) {
                if (!next.contains(id)) removed.add(id);
            }
            if (!removed.isEmpty()) {
                conn.handlePlayerInfoRemove(new ClientboundPlayerInfoRemovePacket(removed));
            }
            conn.handlePlayerInfoUpdate(new ClientboundPlayerInfoUpdatePacket(
                EnumSet.allOf(ClientboundPlayerInfoUpdatePacket.Action.class), entries));
            horizon$playerListUuids.clear();
            horizon$playerListUuids.addAll(next);
        } catch (Throwable t) { fail("setPlayerList", t); }
    }

    /**
     * Recipe book open/filtering flags for the four book types: 8 bytes of 0/1 pairs
     * (open, filtering) in {@link RecipeBookType} ordinal order (CRAFTING, FURNACE, BLAST_FURNACE, SMOKER).
     */
    public static void setRecipeBookSettings(byte[] data) {
        try {
            if (data == null || data.length != 8) throw new IllegalArgumentException("recipe book settings: expected 8 bytes");
            for (byte b : data) {
                if (b != 0 && b != 1) throw new IllegalArgumentException("recipe book settings: bad flag " + b);
            }
            RecipeBookSettings settings = new RecipeBookSettings();
            RecipeBookType[] types = RecipeBookType.values();
            for (int i = 0; i < types.length && i < 4; i++) {
                boolean open = data[i * 2] == 1;
                boolean filtering = data[i * 2 + 1] == 1;
                settings.setOpen(types[i], open);
                settings.setFiltering(types[i], filtering);
            }
            ClientPacketListener conn = mc == null ? null : mc.getConnection();
            if (conn == null) return;
            conn.handleRecipeBookSettings(new ClientboundRecipeBookSettingsPacket(settings));
            if (mc.player != null && mc.player.getRecipeBook() != null) {
                mc.player.getRecipeBook().setBookSettings(settings.copy());
            }
        } catch (Throwable t) { fail("setRecipeBookSettings", t); }
    }

    /** Server-driven ghost recipe overlay (wire.rs `encode_ghost_recipe`): container id + recipe display. */
    public static void setGhostRecipe(byte[] data) {
        try {
            HorizonRecipes.GhostRecipe ghost = HorizonRecipes.parseGhostRecipe(data);
            ClientPacketListener conn = mc == null ? null : mc.getConnection();
            if (conn == null) return;
            conn.handlePlaceRecipe(new ClientboundPlaceGhostRecipePacket(ghost.container(), ghost.display()));
        } catch (Throwable t) { fail("setGhostRecipe", t); }
    }

    /**
     * Diagnostic query for the smoke test: what the facade's Level answers at a block position
     * (block id, properties, air/solid flags, fluid state, heightmaps and build range).
     */
    public static String probeWorld(int x, int y, int z) {
        try {
            if (mc.level == null) return "no-level";
            BlockPos pos = new BlockPos(x, y, z);
            net.minecraft.world.level.block.state.BlockState s = mc.level.getBlockState(pos);
            net.minecraft.world.level.material.FluidState f = mc.level.getFluidState(pos);
            String blockId = String.valueOf(net.minecraft.core.registries.BuiltInRegistries.BLOCK.getKey(s.getBlock()));
            java.util.List<net.minecraft.world.level.block.state.properties.Property<?>> props =
                new java.util.ArrayList<>(s.getProperties());
            props.sort(java.util.Comparator.comparing(net.minecraft.world.level.block.state.properties.Property::getName));
            StringBuilder ps = new StringBuilder();
            for (var prop : props) {
                if (!ps.isEmpty()) ps.append(',');
                Comparable<?> value = s.getValue((net.minecraft.world.level.block.state.properties.Property) prop);
                ps.append(prop.getName()).append('=').append(value == null ? "?"
                    : ((net.minecraft.world.level.block.state.properties.Property) prop).getName((Comparable) value));
            }
            String fluid = f.isEmpty() ? "empty"
                : String.valueOf(net.minecraft.core.registries.BuiltInRegistries.FLUID.getKey(f.getType()))
                    + ":" + f.getAmount() + ":" + (f.isSource() ? "source" : "flow")
                    + (f.horizon$isFalling() ? ":falling" : "");
            return blockId + "[" + ps + "] air=" + s.isAir() + " solid=" + s.isSolid()
                + " fluid=" + fluid
                + " hs=" + mc.level.getHeight(net.minecraft.world.level.levelgen.Heightmap.Types.WORLD_SURFACE, x, z)
                + " hb=" + mc.level.getHeight(net.minecraft.world.level.levelgen.Heightmap.Types.MOTION_BLOCKING, x, z)
                + " minY=" + mc.level.getMinY() + " maxY=" + mc.level.getMaxY()
                + " height=" + mc.level.getHeight();
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: every facade entity, class/spectator filtered queries
     * around a fixed box, and id/UUID lookups against the entity snapshot.
     */
    public static String probeEntities() {
        try {
            if (mc.level == null) return "no-level";
            java.util.List<net.minecraft.world.entity.Entity> all = new java.util.ArrayList<>();
            for (var e : mc.level.getAllEntities()) all.add(e);
            all.sort((a, b) -> Integer.compare(a.getId(), b.getId()));
            StringBuilder sb = new StringBuilder("all=").append(all.size());
            for (var e : all) {
                sb.append(' ').append(e.getId()).append(':')
                    .append(net.minecraft.core.registries.BuiltInRegistries.ENTITY_TYPE.getKey(e.getType()))
                    .append(':').append(String.format(java.util.Locale.ROOT, "%.2f,%.2f,%.2f", e.getX(), e.getY(), e.getZ()))
                    .append(":bb=").append(String.format(java.util.Locale.ROOT, "%.2f,%.2f", e.getBbWidth(), e.getBbHeight()))
                    .append(":yaw=").append(Math.round(e.getYRot()))
                    .append(":alive=").append(e.isAlive())
                    .append(":cls=").append(e instanceof net.minecraft.world.entity.player.Player ? "player"
                        : e instanceof net.minecraft.world.entity.LivingEntity ? "living" : "entity")
                    .append(":self=").append(e == mc.player);
            }
            net.minecraft.world.phys.AABB box = new net.minecraft.world.phys.AABB(100, 60, -205, 110, 70, -195);
            var raw = mc.level.getEntitiesOfClass(net.minecraft.world.entity.Entity.class, box, e -> true);
            var rawPlayers = mc.level.getEntitiesOfClass(net.minecraft.world.entity.player.Player.class, box, e -> true);
            var nonSpec = mc.level.getEntitiesOfClass(net.minecraft.world.entity.Entity.class, box,
                net.minecraft.world.entity.EntitySelector.NO_SPECTATORS);
            var near = mc.level.getEntities(mc.player, box);
            var players = mc.level.players();
            boolean byId = mc.level.getEntity(1001) != null;
            boolean byUuid = mc.level.getEntity(java.util.UUID.fromString("11111111-2222-3333-4444-555555555555")) != null;
            Object pigObject = net.minecraft.core.registries.BuiltInRegistries.ENTITY_TYPE
                .getOptional(net.minecraft.resources.ResourceLocation.tryParse("minecraft:pig")).orElse(null);
            net.minecraft.world.entity.EntityType<?> pigType = pigObject instanceof net.minecraft.world.entity.EntityType<?> t ? t : null;
            String pigInfo = pigType == null ? "null"
                : net.minecraft.core.registries.BuiltInRegistries.ENTITY_TYPE.getKey(pigType)
                    + ":" + String.format(java.util.Locale.ROOT, "%.2f,%.2f", pigType.getWidth(), pigType.getHeight())
                    + ":" + String.format(java.util.Locale.ROOT, "%.2f,%.2f",
                        pigType.getDimensions().width(), pigType.getDimensions().height());
            sb.append(" box=").append(raw.size())
                .append(" boxPlayers=").append(rawPlayers.size())
                .append(" boxNonSpec=").append(nonSpec.size())
                .append(" near=").append(near.size())
                .append(" players=").append(players.size())
                .append(" byId=").append(byId)
                .append(" byUuid=").append(byUuid)
                .append(" pigType=").append(pigInfo);
            return sb.toString();
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: sky/block light, raw and max-local brightness, sky
     * visibility, biome holder/key and the biome registry lookup at a block position.
     */
    public static String probeLightBiomes(int x, int y, int z) {
        try {
            if (mc.level == null) return "no-level";
            BlockPos pos = new BlockPos(x, y, z);
            net.minecraft.world.level.LightLayer skyLayer = net.minecraft.world.level.LightLayer.SKY;
            net.minecraft.world.level.LightLayer blockLayer = net.minecraft.world.level.LightLayer.BLOCK;
            int sky = mc.level.getBrightness(skyLayer, pos);
            int block = mc.level.getBrightness(blockLayer, pos);
            int raw0 = mc.level.getRawBrightness(pos, 0);
            int raw4 = mc.level.getRawBrightness(pos, 4);
            int max = mc.level.getMaxLocalRawBrightness(pos);
            int max4 = mc.level.getMaxLocalRawBrightness(pos, 4);
            boolean seeSky = mc.level.canSeeSky(pos);
            net.minecraft.core.Holder<net.minecraft.world.level.biome.Biome> holder = mc.level.getBiome(pos);
            String biome = holder.unwrapKey().map(k -> k.location().toString()).orElse("-");
            String registered = "-";
            if (!biome.equals("-")) {
                var lookup = mc.level.registryAccess()
                    .lookupOrThrow(net.minecraft.core.registries.Registries.BIOME);
                registered = String.valueOf(lookup.getKey(holder.value()));
            }
            return "sky=" + sky + " block=" + block + " raw0=" + raw0 + " raw4=" + raw4
                + " max=" + max + " max4=" + max4 + " seeSky=" + seeSky
                + " skyDarken=" + mc.level.getSkyDarken() + " biome=" + biome + " reg=" + registered;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: the damageable sword's durability bar and the snapshot's
     * item cooldown state, read through the facade ItemStack/ItemCooldowns APIs.
     */
    public static String probeDurabilityCooldown() {
        try {
            if (mc.player == null) return "no-player";
            ItemStack s = mc.player.getInventory().getItem(10);
            boolean damageable = s.isDamageableItem();
            boolean damaged = s.isDamaged();
            int dmg = s.getDamageValue();
            int max = s.getMaxDamage();
            boolean bar = s.isBarVisible();
            int width = s.getBarWidth();
            boolean colorOk = (s.getBarColor() & 0xFFFFFF) != 0;
            ItemCooldowns cooldowns = mc.player.getCooldowns();
            boolean onCd = cooldowns.isOnCooldown(s);
            float pct = cooldowns.getCooldownPercent(s, 0.0F);
            return String.format(java.util.Locale.ROOT,
                "dmg=%d max=%d damageable=%s damaged=%s bar=%s width=%d colorOk=%s onCd=%s pct=%.3f",
                dmg, max, damageable, damaged, bar, width, colorOk, onCd, pct);
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /** Diagnostic query for the smoke test: the facade GameRenderer FOV/depth far and Window size/aspect. */
    public static String probeRenderView() {
        try {
            var w = mc.getWindow();
            int width = w.getWidth();
            int height = w.getHeight();
            float aspect = height > 0 ? (float) width / (float) height : 0.0F;
            return String.format(java.util.Locale.ROOT, "fov=%.2f far=%.2f w=%d h=%d aspect=%.4f",
                mc.gameRenderer.horizon$fov(), mc.gameRenderer.getDepthFar(), width, height, aspect);
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: item stack component/NBT round-trips (damage, styled custom
     * name, custom data, unknown component/top-level key preservation, BLOCK_ENTITY_DATA), the styled
     * component codec, and a block entity's raw NBT backing with a styled custom name.
     */
    public static String probeComponentsNbt() {
        try {
            ItemStack s = new ItemStack(HorizonItems.item("minecraft:diamond_sword"), 1);
            s.setDamageValue(7);
            Component blade = Component.literal("Blade").withStyle(
                Style.EMPTY.withColor(TextColor.fromRgb(0xFF5555)).withBold(true));
            s.set(DataComponents.CUSTOM_NAME, blade);
            CompoundTag custom = new CompoundTag();
            custom.putString("note", "hi");
            CustomData.set(DataComponents.CUSTOM_DATA, s, custom);
            CompoundTag saved = s.save(null) instanceof CompoundTag ct ? ct : new CompoundTag();
            ItemStack parsed = ItemStack.parse(null, saved).orElse(ItemStack.EMPTY);
            boolean dmgOk = !parsed.isEmpty() && parsed.getCount() == 1 && parsed.getDamageValue() == 7;
            Component name = parsed.get(DataComponents.CUSTOM_NAME);
            boolean nameOk = name != null && "Blade".equals(name.getString())
                && Boolean.TRUE.equals(name.getStyle().isBold())
                && name.getStyle().getColor() != null
                && name.getStyle().getColor().getValue() == 0xFF5555;
            CustomData cd = parsed.get(DataComponents.CUSTOM_DATA);
            boolean customOk = cd != null && "hi".equals(cd.copyTag().getStringOr("note", ""));

            CompoundTag saved2 = saved.copy();
            CompoundTag comps = saved2.getCompoundOrEmpty("components");
            comps.putString("minecraft:test_unknown", "keep");
            saved2.put("components", comps);
            saved2.putString("UnknownTop", "top");
            ItemStack parsed2 = ItemStack.parse(null, saved2).orElse(ItemStack.EMPTY);
            CompoundTag resaved = parsed2.save(null) instanceof CompoundTag ct2 ? ct2 : new CompoundTag();
            CompoundTag resavedComps = resaved.getCompoundOrEmpty("components");
            Component name2 = parsed2.get(DataComponents.CUSTOM_NAME);
            CustomData cd2 = parsed2.get(DataComponents.CUSTOM_DATA);
            boolean unknownOk = "top".equals(resaved.getStringOr("UnknownTop", ""))
                && "keep".equals(resavedComps.getStringOr("minecraft:test_unknown", ""))
                && !parsed2.isEmpty() && parsed2.getCount() == 1 && parsed2.getDamageValue() == 7
                && name2 != null && "Blade".equals(name2.getString())
                && cd2 != null && "hi".equals(cd2.copyTag().getStringOr("note", ""));

            BlockEntityType<?> chestType = HorizonBlockEntities.type("minecraft:chest");
            CompoundTag beTag = new CompoundTag();
            beTag.putString("id", "minecraft:chest");
            beTag.putString("Note", "inside");
            BlockItem.setBlockEntityData(parsed, chestType, beTag);
            CustomData blockData = parsed.get(DataComponents.BLOCK_ENTITY_DATA);
            boolean beIdOk = "minecraft:chest".equals(beTag.getStringOr("id", ""))
                && parsed.has(DataComponents.BLOCK_ENTITY_DATA)
                && blockData != null
                && "inside".equals(blockData.copyTag().getStringOr("Note", ""))
                && "minecraft:chest".equals(blockData.copyTag().getStringOr("id", ""));
            CompoundTag empty = new CompoundTag();
            ItemStack s2 = new ItemStack(HorizonItems.item("minecraft:cobblestone"), 1);
            s2.set(DataComponents.BLOCK_ENTITY_DATA, CustomData.of(beTag));
            BlockItem.setBlockEntityData(s2, chestType, empty);
            beIdOk = beIdOk && !s2.has(DataComponents.BLOCK_ENTITY_DATA);

            Component styled = Component.literal("Hi").withStyle(
                Style.EMPTY.withBold(true).withColor(TextColor.fromRgb(0xFFAA00)).withItalic(true));
            Tag styledTag = HorizonNbt.componentTag(styled);
            Component back = HorizonNbt.parseCustomName(styledTag);
            boolean styledOk = back != null && "Hi".equals(back.getString())
                && Boolean.TRUE.equals(back.getStyle().isBold())
                && Boolean.TRUE.equals(back.getStyle().isItalic())
                && back.getStyle().getColor() != null
                && back.getStyle().getColor().getValue() == 0xFFAA00;

            BlockPos bePos = new BlockPos(106, 70, -208);
            BlockState beState = mc.level != null ? mc.level.getBlockState(bePos) : null;
            BlockEntity be = HorizonNbt.createBlockEntity(chestType, bePos, beState);
            CompoundTag raw = new CompoundTag();
            raw.putString("UnknownBEKey", "preserved");
            HorizonNbt.putComponent(raw, "CustomName", styled);
            CompoundTag out = new CompoundTag();
            if (be != null) {
                be.loadWithComponents(raw, null);
                out = be.saveWithFullMetadata(null);
            }
            Component outName = HorizonNbt.parseCustomName(out.get("CustomName"));
            boolean beNameOk = outName != null && "Hi".equals(outName.getString())
                && Boolean.TRUE.equals(outName.getStyle().isBold())
                && Boolean.TRUE.equals(outName.getStyle().isItalic())
                && outName.getStyle().getColor() != null
                && outName.getStyle().getColor().getValue() == 0xFFAA00;
            boolean beMetaOk = be != null
                && "minecraft:chest".equals(out.getStringOr("id", ""))
                && out.getIntOr("x", Integer.MIN_VALUE) == 106
                && out.getIntOr("y", Integer.MIN_VALUE) == 70
                && out.getIntOr("z", Integer.MIN_VALUE) == -208;
            boolean beRawOk = "preserved".equals(out.getStringOr("UnknownBEKey", ""));
            boolean allOk = dmgOk && nameOk && customOk && unknownOk && beIdOk && styledOk
                && beNameOk && beMetaOk && beRawOk;
            String detail = String.format(java.util.Locale.ROOT,
                "dmg=%d name=%s style=%s custom=%s unknown=%s beId=%s raw=%s beName=%s beMeta=%s",
                parsed.getDamageValue(), nameOk, styledOk, customOk, unknownOk, beIdOk, beRawOk,
                beNameOk, beMetaOk);
            return (allOk ? "ok=true " : "ok=false ") + detail;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: advanced component JSON (click/hover/insertion/font,
     * score/selector/NBT contents), JSON round-trips through HorizonComponents.toJson and the vanilla
     * Component.Serializer, and component round-trips through item stacks and NBT.
     */
    public static String probeAdvancedComponents() {
        try {
            boolean click = false;
            boolean hover = false;
            boolean insertion = false;
            boolean font = false;
            boolean roundtrip = false;
            boolean serializer = false;
            boolean score = false;
            boolean selector = false;
            boolean nbt = false;
            boolean nbtPath = false;
            boolean itemScore = false;
            boolean itemSelector = false;
            boolean itemNbt = false;
            boolean beStyle = false;

            String json = "{\"text\":\"Click\","
                + "\"clickEvent\":{\"action\":\"run_command\",\"value\":\"/say hi\"},"
                + "\"hoverEvent\":{\"action\":\"show_text\",\"contents\":{\"text\":\"Tip\",\"color\":\"red\"}},"
                + "\"insertion\":\"ins\",\"font\":\"minecraft:uniform\"}";
            Component parsed = dev.horizon.facade.HorizonComponents.parseJson(json);
            Style style = parsed != null ? parsed.getStyle() : null;
            if (style != null) {
                click = style.getClickEvent() instanceof net.minecraft.network.chat.ClickEvent.RunCommand rc
                    && "/say hi".equals(rc.command());
                hover = style.getHoverEvent() instanceof net.minecraft.network.chat.HoverEvent.ShowText st
                    && st.value() != null && "Tip".equals(st.value().getString());
                insertion = "ins".equals(style.getInsertion());
                font = style.getFont() != null && "minecraft:uniform".equals(style.getFont().toString());
            }

            try {
                String out = dev.horizon.facade.HorizonComponents.toJson(parsed);
                Component again = dev.horizon.facade.HorizonComponents.parseJson(out);
                Style againStyle = again != null ? again.getStyle() : null;
                if (againStyle != null) {
                    boolean againClick = againStyle.getClickEvent() instanceof net.minecraft.network.chat.ClickEvent.RunCommand rc
                        && "/say hi".equals(rc.command());
                    boolean againHover = againStyle.getHoverEvent() instanceof net.minecraft.network.chat.HoverEvent.ShowText st
                        && st.value() != null && "Tip".equals(st.value().getString());
                    roundtrip = againClick && againHover;
                }
            } catch (Throwable ignored) {
                // leave roundtrip false
            }

            String serDetail = "-";
            try {
                String out = Component.Serializer.toJson(parsed, RegistryAccess.EMPTY);
                boolean outOk = out != null && !out.isEmpty();
                Component back = outOk ? Component.Serializer.fromJson(out, RegistryAccess.EMPTY) : null;
                boolean backClick = back != null && back.getStyle() != null
                    && back.getStyle().getClickEvent() instanceof net.minecraft.network.chat.ClickEvent.RunCommand rc
                    && "/say hi".equals(rc.command());
                serializer = outOk && back != null && backClick;
                if (!serializer) {
                    String truncated = out == null ? "null" : (out.length() > 120 ? out.substring(0, 120) + "..." : out);
                    serDetail = "out=" + truncated + " back=" + (back == null ? "null"
                        : back.getClass().getSimpleName() + ":" + back.getString() + ":click="
                        + (back.getStyle() != null ? String.valueOf(back.getStyle().getClickEvent()) : "nostyle"));
                }
            } catch (Throwable t) {
                serDetail = "err=" + t;
            }
            try {
                Component direct = Component.Serializer.fromJson(json, RegistryAccess.EMPTY);
                if (direct == null) serializer = false;
            } catch (Throwable ignored) {
                // legacy JSON is not required to parse through the 1.21.5 codec
            }

            Component scoreComp = dev.horizon.facade.HorizonComponents.parseJson(
                "{\"score\":{\"name\":\"Steve\",\"objective\":\"kills\"}}");
            Component selectorComp = dev.horizon.facade.HorizonComponents.parseJson(
                "{\"selector\":\"@p\"}");
            Component nbtComp = dev.horizon.facade.HorizonComponents.parseJson(
                "{\"nbt\":\"Health\",\"entity\":\"@s\",\"interpret\":true}");
            score = scoreComp != null
                && scoreComp.getContents() instanceof net.minecraft.network.chat.contents.ScoreContents;
            selector = selectorComp != null
                && selectorComp.getContents() instanceof net.minecraft.network.chat.contents.SelectorContents;
            nbt = nbtComp != null
                && nbtComp.getContents() instanceof net.minecraft.network.chat.contents.NbtContents;
            if (nbt) {
                net.minecraft.network.chat.contents.NbtContents contents =
                    (net.minecraft.network.chat.contents.NbtContents) nbtComp.getContents();
                nbtPath = "Health".equals(contents.getNbtPath()) && contents.isInterpreting();
            }

            java.util.function.Function<Component, Component> roundTripName = c -> {
                if (c == null) return null;
                try {
                    ItemStack stack = new ItemStack(HorizonItems.item("minecraft:diamond_sword"), 1);
                    stack.set(DataComponents.CUSTOM_NAME, c);
                    Tag saved = stack.save(null);
                    ItemStack parsedStack = ItemStack.parse(null, saved).orElse(ItemStack.EMPTY);
                    if (parsedStack.isEmpty()) return null;
                    return parsedStack.get(DataComponents.CUSTOM_NAME);
                } catch (Throwable ignored) {
                    return null;
                }
            };
            Component itemScoreName = roundTripName.apply(scoreComp);
            itemScore = itemScoreName != null
                && itemScoreName.getContents() instanceof net.minecraft.network.chat.contents.ScoreContents
                && scoreComp != null && itemScoreName.getString().equals(scoreComp.getString());
            Component itemSelectorName = roundTripName.apply(selectorComp);
            itemSelector = itemSelectorName != null
                && itemSelectorName.getContents() instanceof net.minecraft.network.chat.contents.SelectorContents
                && selectorComp != null && itemSelectorName.getString().equals(selectorComp.getString());
            Component itemNbtName = roundTripName.apply(nbtComp);
            itemNbt = itemNbtName != null
                && itemNbtName.getContents() instanceof net.minecraft.network.chat.contents.NbtContents
                && nbtComp != null && itemNbtName.getString().equals(nbtComp.getString());

            try {
                Tag nameTag = HorizonNbt.componentTag(parsed);
                Component nameBack = HorizonNbt.parseCustomName(nameTag);
                Style backStyle = nameBack != null ? nameBack.getStyle() : null;
                beStyle = backStyle != null
                    && backStyle.getClickEvent() instanceof net.minecraft.network.chat.ClickEvent.RunCommand rc
                    && "/say hi".equals(rc.command())
                    && backStyle.getHoverEvent() instanceof net.minecraft.network.chat.HoverEvent.ShowText st
                    && st.value() != null && "Tip".equals(st.value().getString());
            } catch (Throwable ignored) {
                // leave beStyle false
            }

            boolean allOk = click && hover && insertion && font && roundtrip && serializer && score
                && selector && nbt && nbtPath && itemScore && itemSelector && itemNbt && beStyle;
            return (allOk ? "ok=true " : "ok=false ")
                + "click=" + click
                + " hover=" + hover
                + " insertion=" + insertion
                + " font=" + font
                + " roundtrip=" + roundtrip
                + " serializer=" + serializer
                + " score=" + score
                + " selector=" + selector
                + " nbt=" + nbt
                + " nbtPath=" + nbtPath
                + " itemScore=" + itemScore
                + " itemSelector=" + itemSelector
                + " itemNbt=" + itemNbt
                + " beStyle=" + beStyle
                + " serDetail=" + serDetail;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /** Diagnostic query for the smoke test: block model quads, liquid box, batched and special block drawing. */
    public static String probeBlockRender() {
        try {
            if (mc.level == null) return "no-level";
            BlockPos stonePos = new BlockPos(104, 70, -208);
            BlockPos logPos = new BlockPos(104, 70, -207);
            BlockPos waterPos = new BlockPos(105, 70, -208);
            BlockPos chestPos = new BlockPos(106, 70, -208);
            BlockState stone = mc.level.getBlockState(stonePos);
            BlockState log = mc.level.getBlockState(logPos);
            BlockState water = mc.level.getBlockState(waterPos);
            BlockState chest = mc.level.getBlockState(chestPos);
            BlockRenderDispatcher rd = mc.getBlockRenderer();

            int[] dirCounts = new int[Direction.values().length];
            int nullCount = 0;
            BlockStateModel stoneModel = rd.getBlockModel(stone);
            List<BlockModelPart> stoneParts = stoneModel != null
                ? stoneModel.collectParts(RandomSource.create(42L)) : null;
            if (stoneParts != null) {
                for (BlockModelPart part : stoneParts) {
                    if (part == null) continue;
                    for (Direction d : Direction.values()) {
                        List<BakedQuad> quads = part.getQuads(d);
                        if (quads != null) dirCounts[d.ordinal()] += quads.size();
                    }
                    List<BakedQuad> unculled = part.getQuads(null);
                    if (unculled != null) nullCount += unculled.size();
                }
            }
            int stoneTotal = nullCount;
            for (int count : dirCounts) stoneTotal += count;
            boolean stoneDirsOk = nullCount == 0;
            for (Direction d : Direction.values()) {
                if (dirCounts[d.ordinal()] != 1) stoneDirsOk = false;
            }
            boolean stoneOk = stoneTotal == 6 && stoneDirsOk;

            BlockStateModel logModel = rd.getBlockModel(log);
            List<BlockModelPart> logParts = logModel != null
                ? logModel.collectParts(RandomSource.create(42L)) : null;
            String logUp = firstSpriteId(logParts, Direction.UP);
            String logWest = firstSpriteId(logParts, Direction.WEST);
            boolean logOk = "minecraft:block/oak_log".equals(logUp)
                && "minecraft:block/oak_log_top".equals(logWest);

            CountingVertexConsumer batch = new CountingVertexConsumer();
            rd.renderBatched(stone, stonePos, (BlockAndTintGetter) mc.level, new PoseStack(), batch, false, null);
            int batchVerts = batch.vertices;
            boolean batchOk = batchVerts == 24;

            CountingVertexConsumer liquid = new CountingVertexConsumer();
            FluidState waterFluid = mc.level.getFluidState(waterPos);
            rd.renderLiquid(waterPos, (BlockAndTintGetter) mc.level, liquid, water, waterFluid);
            int liquidVerts = liquid.vertices;
            // Top + bottom + the two open sides (west is stone, east is the solid chest): 4 quads.
            boolean liquidOk = liquidVerts >= 16 && liquidVerts % 4 == 0;

            CountingVertexConsumer special = new CountingVertexConsumer();
            MultiBufferSource mbs = new SingleConsumerBufferSource(special);
            rd.renderSingleBlock(chest, new PoseStack(), mbs, 0, 0);
            int specialVerts = special.vertices;
            boolean specialOk = specialVerts > 0;

            boolean allOk = stoneOk && logOk && batchOk && liquidOk && specialOk;
            String detail = String.format(java.util.Locale.ROOT,
                "stone=%d stoneDirs=%s logUp=%s logWest=%s batchVerts=%d liquidVerts=%d specialVerts=%d",
                stoneTotal, stoneDirsOk, logUp, logWest, batchVerts, liquidVerts, specialVerts);
            return (allOk ? "ok=true " : "ok=false ") + detail;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    private static String firstSpriteId(List<BlockModelPart> parts, Direction face) {
        if (parts == null) return "none";
        for (BlockModelPart part : parts) {
            if (part == null) continue;
            List<BakedQuad> quads = part.getQuads(face);
            if (quads == null) continue;
            for (BakedQuad quad : quads) {
                if (quad == null || quad.sprite() == null) continue;
                var contents = quad.sprite().contents();
                if (contents == null || contents.name() == null) continue;
                return contents.name().toString();
            }
        }
        return "none";
    }

    /**
     * Diagnostic query for the smoke test: the fed baked models for the stone and oak_log states
     * at the smoke world's known positions (stone quad total and per-direction cull counts, log
     * quad total and the UP/WEST sprites).
     */
    public static String probeBlockModels() {
        try {
            if (mc.level == null) return "no-level";
            BlockPos stonePos = new BlockPos(104, 70, -208);
            BlockPos logPos = new BlockPos(104, 70, -207);
            BlockRenderDispatcher rd = mc.getBlockRenderer();
            BlockState stone = mc.level.getBlockState(stonePos);
            BlockState log = mc.level.getBlockState(logPos);

            List<BlockModelPart> stoneParts = null;
            try {
                BlockStateModel stoneModel = rd.getBlockModel(stone);
                stoneParts = stoneModel != null ? stoneModel.collectParts(RandomSource.create(42L)) : null;
            } catch (Throwable ignored) {}
            int[] dirCounts = new int[Direction.values().length];
            int nullCount = 0;
            if (stoneParts != null) {
                for (BlockModelPart part : stoneParts) {
                    if (part == null) continue;
                    for (Direction d : Direction.values()) {
                        List<BakedQuad> quads = part.getQuads(d);
                        if (quads != null) dirCounts[d.ordinal()] += quads.size();
                    }
                    List<BakedQuad> unculled = part.getQuads(null);
                    if (unculled != null) nullCount += unculled.size();
                }
            }
            int stoneTotal = nullCount;
            for (int count : dirCounts) stoneTotal += count;
            boolean stoneDirs = nullCount == 0;
            for (Direction d : Direction.values()) {
                if (dirCounts[d.ordinal()] != 1) stoneDirs = false;
            }

            List<BlockModelPart> logParts = null;
            try {
                BlockStateModel logModel = rd.getBlockModel(log);
                logParts = logModel != null ? logModel.collectParts(RandomSource.create(42L)) : null;
            } catch (Throwable ignored) {}
            int logQuads = 0;
            if (logParts != null) {
                for (BlockModelPart part : logParts) {
                    if (part == null) continue;
                    for (Direction d : Direction.values()) {
                        List<BakedQuad> quads = part.getQuads(d);
                        if (quads != null) logQuads += quads.size();
                    }
                    List<BakedQuad> unculled = part.getQuads(null);
                    if (unculled != null) logQuads += unculled.size();
                }
            }
            String logUp = firstSpriteId(logParts, Direction.UP);
            String logWest = firstSpriteId(logParts, Direction.WEST);
            boolean logOk = horizon$spriteIs(logUp, "minecraft:block/oak_log")
                && horizon$spriteIs(logWest, "minecraft:block/oak_log_top");
            boolean ok = HorizonModels.version() > 0 && stoneTotal == 6 && stoneDirs && logOk;
            String detail = String.format(java.util.Locale.ROOT,
                "stoneQuads=%d stoneDirs=%s logQuads=%d logUp=%s logWest=%s",
                stoneTotal, stoneDirs, logQuads, logUp, logWest);
            return (ok ? "ok=true " : "ok=false ") + detail;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    private static boolean horizon$spriteIs(String actual, String expected) {
        if (actual == null || expected == null) return false;
        if (actual.equals(expected)) return true;
        int colon = expected.indexOf(':');
        String path = colon >= 0 ? expected.substring(colon + 1) : expected;
        return actual.endsWith(":" + path);
    }

    /**
     * Diagnostic query for the smoke test: biome grass/water colours at the smoke world's desert
     * and plains positions and the BlockColors tint of the water block beside stone.
     */
    public static String probeBlockColors() {
        try {
            if (mc.level == null) return "no-level";
            BlockPos desertPos = new BlockPos(104, 70, -208);
            BlockPos plainsPos = new BlockPos(98, 64, -206);
            BlockPos waterPos = new BlockPos(105, 70, -208);
            net.minecraft.world.level.biome.Biome desert = horizon$biomeAt(desertPos);
            net.minecraft.world.level.biome.Biome plains = horizon$biomeAt(plainsPos);
            int desertGrass = desert != null ? desert.getGrassColor(desertPos.getX(), desertPos.getZ()) : -1;
            int desertWater = desert != null ? desert.getWaterColor() : -1;
            int plainsGrass = plains != null ? plains.getGrassColor(plainsPos.getX(), plainsPos.getZ()) : -1;
            int waterBlock = -1;
            try {
                BlockState waterState = mc.level.getBlockState(waterPos);
                waterBlock = new BlockColors().getColor(waterState, (BlockAndTintGetter) mc.level, waterPos, 0);
            } catch (Throwable ignored) {}
            boolean ok = desertGrass >= 0 && desertWater >= 0 && plainsGrass >= 0
                && desertGrass != plainsGrass && waterBlock == desertWater;
            String detail = String.format(java.util.Locale.ROOT,
                "desertGrass=%06X desertWater=%06X plainsGrass=%06X waterBlock=%06X",
                desertGrass & 0xFFFFFF, desertWater & 0xFFFFFF, plainsGrass & 0xFFFFFF, waterBlock & 0xFFFFFF);
            return (ok ? "ok=true " : "ok=false ") + detail;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    private static net.minecraft.world.level.biome.Biome horizon$biomeAt(BlockPos pos) {
        if (pos == null) return null;
        try {
            if (mc != null && mc.level != null) {
                net.minecraft.core.Holder<net.minecraft.world.level.biome.Biome> holder = mc.level.getBiome(pos);
                if (holder != null && holder.value() != null) return holder.value();
            }
        } catch (Throwable ignored) {}
        try {
            net.minecraft.core.Holder<net.minecraft.world.level.biome.Biome> holder = dev.horizon.facade.HorizonWorld.getBiome(pos);
            if (holder != null) return holder.value();
        } catch (Throwable ignored) {}
        return null;
    }

    /** Diagnostic query for the smoke test: the sprite-region draw op and the styled world text op. */
    public static String probeDrawOps() {
        boolean prevWorld = worldRenderActive;
        try {
            DrawList.clear();
            GuiGraphics g = new GuiGraphics(mc, null);
            String spriteId = "minecraft:textures/gui/container/inventory.png";
            g.blitSprite(null, ResourceLocation.parse(spriteId), 256, 256, 8, 8, 10, 20, 16, 16);
            ByteBuffer sb = DrawList.BUF.duplicate().order(ByteOrder.LITTLE_ENDIAN);
            int sUsed = sb.getInt(0);
            int op9 = sb.get(4) & 0xff;
            float sx = sb.getFloat(5), sy = sb.getFloat(9), sw = sb.getFloat(13), sh = sb.getFloat(17);
            float su = sb.getFloat(21), sv = sb.getFloat(25), sSrcW = sb.getFloat(29), sSrcH = sb.getFloat(33);
            float sTexW = sb.getFloat(37), sTexH = sb.getFloat(41);
            int sArgb = sb.getInt(45);
            int sLen = sb.getShort(49) & 0xffff;
            byte[] sNameBytes = new byte[sLen];
            for (int i = 0; i < sLen; i++) sNameBytes[i] = sb.get(51 + i);
            String sprite = new String(sNameBytes, StandardCharsets.UTF_8);
            boolean spriteOk = op9 == 9 && sx == 10.0F && sy == 20.0F && sw == 16.0F && sh == 16.0F
                && su == 8.0F && sv == 8.0F && sSrcW == 16.0F && sSrcH == 16.0F
                && sTexW == 256.0F && sTexH == 256.0F && sArgb == -1
                && sprite.equals(spriteId) && sUsed == 4 + 47 + sLen;

            DrawList.clear();
            WorldDrawList.reset();
            worldRenderActive = true;
            FormattedCharSequence seq = FormattedCharSequence.forward("Hi",
                Style.EMPTY.withBold(true).withColor(TextColor.fromRgb(0xFF5555)));
            mc.font.drawInBatch(seq, 1.0F, 2.0F, 0xFFFFFFFF, true, new Matrix4f(), null,
                Font.DisplayMode.SEE_THROUGH, 0x80000000, 0);
            worldRenderActive = prevWorld;
            ByteBuffer wb = WorldDrawList.BUF.duplicate().order(ByteOrder.LITTLE_ENDIAN);
            int wUsed = wb.getInt(0);
            int op4 = wb.get(4) & 0xff;
            float tx = wb.getFloat(5), ty = wb.getFloat(9), tz = wb.getFloat(13), tUnit = wb.getFloat(17);
            int tArgb = wb.getInt(21), tBg = wb.getInt(25);
            int tFlags = wb.get(29) & 0xff;
            int runCount = wb.getShort(30) & 0xffff;
            int styleFlags = wb.get(32) & 0xff;
            int runRgb = wb.getInt(33);
            int runShadow = wb.getInt(37);
            int textLen = wb.getShort(41) & 0xffff;
            byte[] textBytes = new byte[textLen];
            for (int i = 0; i < textLen; i++) textBytes[i] = wb.get(43 + i);
            String text = new String(textBytes, StandardCharsets.UTF_8);
            boolean styledOk = op4 == 4 && tx == 1.0F && ty == 2.0F && tz == 0.0F && tUnit == 1.0F
                && tArgb == 0xFFFFFFFF && tBg == 0x80000000 && tFlags == 7 && runCount == 1
                && styleFlags == 33 && runRgb == 0x00FF5555 && runShadow == 0
                && "Hi".equals(text) && wUsed == 45;
            boolean allOk = spriteOk && styledOk;
            String detail = String.format(java.util.Locale.ROOT,
                "spriteOk=%s styledOk=%s op9=%d op4=%d spriteLen=%d text=%s flags=%d style=%d rgb=%06X bg=%08X",
                spriteOk, styledOk, op9, op4, sLen, text, tFlags, styleFlags, runRgb, tBg);
            return (allOk ? "ok=true " : "ok=false ") + detail;
        } catch (Throwable t) {
            return "error: " + t;
        } finally {
            worldRenderActive = prevWorld;
            DrawList.clear();
            WorldDrawList.reset();
        }
    }

    /** Diagnostic query for the smoke test: recipe display resolution, ingredient matching and menu layout. */
    public static String probeRecipeVillager() {
        try {
            if (mc.player == null) return "no-player";
            Item cobble = HorizonItems.item("minecraft:cobblestone");
            Item dirt = HorizonItems.item("minecraft:dirt");
            Ingredient ingredient = Ingredient.of(cobble);
            boolean ingredientOk = ingredient.test(new ItemStack(cobble, 1))
                && !ingredient.test(new ItemStack(dirt, 1));
            ClientRecipeBook book = new ClientRecipeBook();
            ShapedCraftingRecipeDisplay display = new ShapedCraftingRecipeDisplay(1, 1,
                java.util.List.of(ingredient.display()), new ItemStack(dirt, 1));
            RecipeDisplayEntry entry = new RecipeDisplayEntry(new RecipeDisplayId(1), display,
                new RecipeBookCategory(), java.util.List.of(ingredient));
            book.add(entry);
            java.util.List<ItemStack> results = entry.resultItems(SlotDisplayContext.fromLevel(mc.level));
            boolean recipeOk = results != null && !results.isEmpty()
                && results.get(0).getItem() == dirt && results.get(0).getCount() == 1;
            CraftingMenu crafting = new CraftingMenu(0, mc.player.getInventory());
            boolean craftingOk = crafting.slots.size() >= 46
                && crafting.getGridWidth() == 3 && crafting.getGridHeight() == 3
                && crafting.getResultSlot() != null && !crafting.getInputGridSlots().isEmpty();
            MerchantMenu trading = new MerchantMenu(0, mc.player.getInventory(), new SampleMerchant());
            MerchantOffers offers = trading.getOffers();
            boolean merchantOk = offers != null && offers.size() == 2;
            boolean allOk = ingredientOk && recipeOk && craftingOk && merchantOk;
            String detail = String.format(java.util.Locale.ROOT,
                "recipe=%s ingredient=%s crafting=%s slots=%d merchant=%s offers=%d",
                recipeOk, ingredientOk, craftingOk, crafting.slots.size(), merchantOk,
                offers == null ? -1 : offers.size());
            return (allOk ? "ok=true " : "ok=false ") + detail;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /** Diagnostic query for the smoke test: the joined player's fed recipe book entries. */
    public static String probeRecipeBook() {
        try {
            if (mc.player == null) return "no-player";
            ClientRecipeBook book = mc.player.getRecipeBook();
            if (book == null) return "ok=false no-book";
            int count = book.horizon$knownCount();
            String first = "-";
            RecipeDisplayEntry entry = book.horizon$firstEntry();
            if (entry != null) {
                List<ItemStack> results = entry.resultItems(SlotDisplayContext.fromLevel(mc.level));
                if (results != null && !results.isEmpty() && results.get(0) != null && !results.get(0).isEmpty()) {
                    ItemStack stack = results.get(0);
                    first = horizon$itemId(stack.getItem()) + "x" + stack.getCount();
                }
            }
            return "ok=true count=" + count + " first=" + first;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /** Diagnostic query for the smoke test: the open merchant menu's fed offers. */
    public static String probeMerchantOffers() {
        try {
            if (mc.player == null) return "no-player";
            if (mc.player.containerMenu instanceof MerchantMenu menu) {
                MerchantOffers offers = menu.getOffers();
                int n = offers == null ? 0 : offers.size();
                String first = "-";
                if (offers != null && !offers.isEmpty()) {
                    MerchantOffer offer = offers.get(0);
                    if (offer != null) {
                        ItemStack costA = offer.getBaseCostA();
                        ItemStack result = offer.getResult();
                        Item itemA = costA != null ? costA.getItem() : null;
                        Item itemR = result != null ? result.getItem() : null;
                        int countA = costA != null ? costA.getCount() : 0;
                        int countR = result != null ? result.getCount() : 0;
                        first = horizon$itemId(itemA) + "x" + countA + "->" + horizon$itemId(itemR) + "x" + countR;
                    }
                }
                return "ok=true offers=" + n + " first=" + first;
            }
            return "ok=false no-merchant";
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /** Diagnostic query for the smoke test: the forwarded screen items applied to the open menu. */
    public static String probeScreenItems() {
        try {
            return HorizonScreenItems.probeScreenItems();
        } catch (Throwable t) {
            return "ok=false error=" + t;
        }
    }

    /** Diagnostic query for the smoke test: selecting a trade in the open merchant menu (Outbox op 5). */
    public static String probeSelectTrade(int index) {
        try {
            if (mc.player != null && mc.player.containerMenu instanceof MerchantMenu menu) {
                menu.tryMoveItems(index);
                return "ok=true index=" + index;
            }
            return "ok=false no-merchant";
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    private static String horizon$itemId(Item item) {
        if (item == null) return "unknown";
        try {
            if (item.horizonId != null && !item.horizonId.isEmpty()) return item.horizonId;
        } catch (Throwable ignored) {}
        try {
            return String.valueOf(BuiltInRegistries.ITEM.getKey(item));
        } catch (Throwable ignored) {}
        return "unknown";
    }

    /** Counting vertex consumer for the render probes: counts addVertex calls, tracks the last UV. */
    public static final class CountingVertexConsumer implements VertexConsumer {
        public int vertices;
        public float lastU, lastV;
        public int lastColor = -1;

        @Override public VertexConsumer addVertex(float x, float y, float z) {
            this.vertices++;
            return this;
        }
        @Override public VertexConsumer addVertex(Matrix4f matrix, float x, float y, float z) {
            return this.addVertex(x, y, z);
        }
        @Override public VertexConsumer addVertex(PoseStack.Pose pose, float x, float y, float z) {
            return this.addVertex(x, y, z);
        }
        @Override public VertexConsumer addVertex(Vector3f p) {
            return p == null ? this.addVertex(0.0F, 0.0F, 0.0F) : this.addVertex(p.x, p.y, p.z);
        }
        @Override public VertexConsumer addVertex(PoseStack.Pose pose, Vector3f p) {
            return this.addVertex(p);
        }
        @Override public VertexConsumer setColor(int r, int g, int b, int a) {
            this.lastColor = (a & 255) << 24 | (r & 255) << 16 | (g & 255) << 8 | (b & 255);
            return this;
        }
        @Override public VertexConsumer setColor(int argb) {
            this.lastColor = argb;
            return this;
        }
        @Override public VertexConsumer setUv(float u, float v) {
            this.lastU = u;
            this.lastV = v;
            return this;
        }
        @Override public VertexConsumer setUv1(int u, int v) { return this; }
        @Override public VertexConsumer setUv2(int u, int v) { return this; }
        @Override public VertexConsumer setNormal(float x, float y, float z) { return this; }
        @Override public VertexConsumer setLight(int packedLight) { return this; }
        @Override public VertexConsumer setOverlay(int packedOverlay) { return this; }
    }

    /** A buffer source that hands the same vertex consumer to every render type. */
    public static final class SingleConsumerBufferSource implements MultiBufferSource {
        private final VertexConsumer consumer;

        public SingleConsumerBufferSource(VertexConsumer consumer) {
            this.consumer = consumer;
        }

        @Override public VertexConsumer getBuffer(RenderType type) {
            return this.consumer;
        }
    }

    /** Merchant backed by Horizon's fed offers; overrideOffers keeps an open menu's trader in sync. */
    public static final class HorizonMerchant implements Merchant {
        private MerchantOffers offers;
        private Player tradingPlayer;

        public HorizonMerchant(MerchantOffers offers) {
            this.offers = offers != null ? offers : new MerchantOffers();
        }

        @Override public void setTradingPlayer(Player player) { this.tradingPlayer = player; }
        @Override public Player getTradingPlayer() { return this.tradingPlayer; }
        @Override public MerchantOffers getOffers() { return this.offers; }
        @Override public void overrideOffers(MerchantOffers offers) {
            if (offers != null) this.offers = offers;
        }
    }

    /** Sample villager offers for the merchant screen probe. */
    public static final class SampleMerchant implements Merchant {
        private final MerchantOffers offers = new MerchantOffers();
        private Player tradingPlayer;

        public SampleMerchant() {
            this.offers.add(new MerchantOffer(
                new ItemCost(HorizonItems.item("minecraft:cobblestone"), 4),
                java.util.Optional.empty(),
                new ItemStack(HorizonItems.item("minecraft:dirt"), 1),
                0, 12, 1, 0.05F));
            this.offers.add(new MerchantOffer(
                new ItemCost(HorizonItems.item("minecraft:stick"), 2),
                java.util.Optional.empty(),
                new ItemStack(HorizonItems.item("minecraft:cobblestone"), 1),
                0, 8, 1, 0.05F));
        }

        @Override public void setTradingPlayer(Player player) { this.tradingPlayer = player; }
        @Override public Player getTradingPlayer() { return this.tradingPlayer; }
        @Override public MerchantOffers getOffers() { return this.offers; }
        @Override public void overrideOffers(MerchantOffers offers) {
            if (offers == null) return;
            this.offers.clear();
            this.offers.addAll(offers);
        }
    }

    /** Heap and class numbers for Horizon's log. */
    public static String stats() {
        var mem = ManagementFactory.getMemoryMXBean();
        return String.format("heap %.1f MB, non-heap %.1f MB, %d classes",
            mem.getHeapMemoryUsage().getUsed() / 1048576.0, mem.getNonHeapMemoryUsage().getUsed() / 1048576.0,
            ManagementFactory.getClassLoadingMXBean().getLoadedClassCount());
    }

    private static String blockEntityItem(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return "empty";
        return BuiltInRegistries.ITEM.getKey(stack.getItem()) + " x" + stack.getCount();
    }

    private static String signLines(SignText text) {
        StringBuilder sb = new StringBuilder();
        var messages = text.getMessages(false);
        for (int i = 0; i < 4; i++) {
            if (i > 0) sb.append('|');
            sb.append(i < messages.length && messages[i] != null ? messages[i].getString() : "");
        }
        return sb.toString();
    }

    /**
     * Diagnostic query for the smoke test: block entity lookups, types, states, sign text and
     * container slots at the smoke world's known positions.
     */
    public static String probeBlockEntities() {
        try {
            if (mc.level == null) return "no-level";
            BlockPos chestPos = new BlockPos(106, 70, -208);
            BlockPos signPos = new BlockPos(106, 70, -207);
            BlockEntity chest = mc.level.getBlockEntity(chestPos);
            BlockEntity sign = mc.level.getBlockEntity(signPos);
            BlockEntity missing = mc.level.getBlockEntity(new BlockPos(104, 70, -208));
            List<String> typeIds = new ArrayList<>();
            for (BlockEntityType<?> type : mc.level.getBlockEntityTypes()) {
                typeIds.add(dev.horizon.facade.HorizonBlockEntities.idOf(type));
            }
            Collections.sort(typeIds);
            StringBuilder sb = new StringBuilder();
            sb.append("count=").append(mc.level.blockEntityCount())
                .append(" types=").append(String.join(",", typeIds))
                .append(" chest=").append(chest != null);
            if (chest != null) {
                sb.append(" chestCls=")
                    .append(chest instanceof net.minecraft.world.level.block.entity.ChestBlockEntity ? "chest" : "other")
                    .append(" chestType=").append(BlockEntityType.getKey(chest.getType()))
                    .append(" chestState=").append(BuiltInRegistries.BLOCK.getKey(chest.getBlockState().getBlock()));
                if (chest instanceof Container container) {
                    sb.append(" size=").append(container.getContainerSize())
                        .append(" item0=").append(blockEntityItem(container.getItem(0)))
                        .append(" item4=").append(blockEntityItem(container.getItem(4)))
                        .append(" empty=").append(container.isEmpty());
                }
            }
            sb.append(" sign=").append(sign != null);
            if (sign instanceof SignBlockEntity signEntity) {
                sb.append(" signCls=").append(signEntity != null ? "sign" : "other")
                    .append(" signType=").append(BlockEntityType.getKey(signEntity.getType()))
                    .append(" signState=").append(signEntity.getBlockState())
                    .append(" front=").append(signLines(signEntity.getFrontText()))
                    .append(" frontColor=").append(signEntity.getFrontText().getColor().getName())
                    .append(" frontGlow=").append(signEntity.getFrontText().hasGlowingText())
                    .append(" back=").append(signLines(signEntity.getBackText()))
                    .append(" backColor=").append(signEntity.getBackText().getColor().getName())
                    .append(" backGlow=").append(signEntity.getBackText().hasGlowingText())
                    .append(" waxed=").append(signEntity.isWaxed());
            }
            sb.append(" posOk=").append(chest != null && sign != null
                    && chestPos.equals(chest.getBlockPos()) && signPos.equals(sign.getBlockPos()))
                .append(" levelOk=").append(chest != null && sign != null
                    && chest.getLevel() == mc.level && sign.getLevel() == mc.level)
                .append(" missing=").append(missing);
            return sb.toString();
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: structured component parsing. Parses a translatable
     * component with a styled argument, yellow root colour and an extra sibling, plus the plain
     * component {@code "Hello"}. Reports the root contents class, translatable key/fallback/args,
     * child styles, colour/bold flags, extra siblings, {@code getString()} and the plain parse.
     */
    public static String probeStructuredText() {
        try {
            String json = "{\"translate\":\"multiplayer.player.joined\",\"with\":[{\"text\":\"Steve\",\"color\":\"#FFAA00\",\"bold\":true}],\"color\":\"yellow\",\"extra\":[{\"text\":\"!\"}]}";
            Component root = dev.horizon.facade.HorizonComponents.parseJson(json);
            net.minecraft.network.chat.ComponentContents contents = root.getContents();
            boolean translatableContent = contents instanceof net.minecraft.network.chat.contents.TranslatableContents;
            String contentsClass = horizon$contentsName(root);
            String rootClass = root instanceof net.minecraft.network.chat.MutableComponent
                ? "MutableComponent" : (root == null ? "null" : "Component");
            net.minecraft.network.chat.contents.TranslatableContents translatable =
                translatableContent ? (net.minecraft.network.chat.contents.TranslatableContents) contents : null;
            String key = translatable == null ? "-" : translatable.getKey();
            String fallback = translatable == null ? "-" : String.valueOf(translatable.getFallback());
            Object[] rawArgs = translatable == null || translatable.getArgs() == null
                ? new Object[0] : translatable.getArgs();
            String arg0Text = "-";
            String arg0Color = "-";
            boolean arg0Bold = false;
            StringBuilder args = new StringBuilder();
            for (int i = 0; i < rawArgs.length; i++) {
                if (i > 0) args.append('|');
                Object arg = rawArgs[i];
                if (arg instanceof Component component) {
                    String text = component.getString();
                    Style style = component.getStyle();
                    String color = style != null && style.getColor() != null
                        ? String.format(java.util.Locale.ROOT, "#%06X", style.getColor().getValue() & 0xFFFFFF) : "-";
                    boolean bold = style != null && style.isBold();
                    args.append("\"").append(text).append("\"@").append(color).append(":bold=").append(bold);
                    if (i == 0) {
                        arg0Text = text;
                        arg0Color = color;
                        arg0Bold = bold;
                    }
                } else {
                    args.append(String.valueOf(arg));
                    if (i == 0) arg0Text = String.valueOf(arg);
                }
            }
            Style rootStyle = root.getStyle();
            String color = rootStyle != null && rootStyle.getColor() != null
                ? String.format(java.util.Locale.ROOT, "#%06X", rootStyle.getColor().getValue() & 0xFFFFFF) : "-";
            boolean bold = rootStyle != null && rootStyle.isBold();
            List<Component> siblings = root.getSiblings();
            StringBuilder extra = new StringBuilder();
            if (siblings != null) {
                for (int i = 0; i < siblings.size(); i++) {
                    if (i > 0) extra.append('|');
                    extra.append(siblings.get(i) != null ? siblings.get(i).getString() : "null");
                }
            }
            String rootString = root.getString();
            Component plain = dev.horizon.facade.HorizonComponents.parseJson("\"Hello\"");
            String plainString = plain.getString();
            String plainContents = horizon$contentsName(plain);
            String plainClass = plain instanceof net.minecraft.network.chat.MutableComponent ? "MutableComponent" : "Component";
            boolean ok = translatableContent
                && translatable != null
                && "multiplayer.player.joined".equals(key)
                && rawArgs.length == 1
                && rawArgs[0] instanceof Component
                && "#FFAA00".equals(arg0Color)
                && arg0Bold
                && "#FFFF55".equals(color)
                && siblings != null && siblings.size() == 1
                && "!".equals(extra.toString())
                && "Hello".equals(plainString)
                && plain.getContents() instanceof net.minecraft.network.chat.contents.PlainTextContents;
            return (ok ? "ok=true" : "ok=false")
                + " contents=" + contentsClass
                + " rootClass=" + rootClass
                + " key=" + key
                + " fallback=" + fallback
                + " argCount=" + rawArgs.length
                + " arg0=\"" + arg0Text + "\""
                + " arg0Color=" + arg0Color
                + " arg0Bold=" + arg0Bold
                + " args=\"" + args + "\""
                + " color=" + color
                + " bold=" + bold
                + " extraCount=" + (siblings == null ? 0 : siblings.size())
                + " extra=\"" + extra + "\""
                + " str=\"" + rootString + "\""
                + " plain=\"" + plainString + "\""
                + " plainContents=" + plainContents
                + " plainClass=" + plainClass;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: per-entity snapshot details, sorted by entity id. Each
     * entity is a compact token
     * {@code id:type:pose=P:vel=x,y,z:veh=id:pass=ids:abs=v:fx=effects:eq=slots}, where
     * {@code ids} is comma separated or {@code -}; effects are
     * {@code id:amplifier:duration:amb=0|1:vis=0|1:icon=0|1} joined by {@code ;} or {@code -}; and
     * equipment is six slots mainhand|offhand|feet|legs|chest|head, each {@code item:count:damage} or
     * {@code -}. Non-living entities report {@code abs=-:fx=-:eq=-}.
     */
    public static String probeEntityDetail() {
        try {
            if (mc == null || mc.level == null) return "no-level";
            java.util.List<net.minecraft.world.entity.Entity> all = new java.util.ArrayList<>();
            for (var e : mc.level.getAllEntities()) if (e != null) all.add(e);
            all.sort((a, b) -> Integer.compare(a.getId(), b.getId()));
            StringBuilder sb = new StringBuilder("all=").append(all.size());
            for (var e : all) {
                sb.append(' ').append(e.getId()).append(':');
                sb.append(e.getType() != null ? e.getType().horizon$id() : "minecraft:unknown");
                String pose = e.getPose() != null ? e.getPose().name() : "STANDING";
                net.minecraft.world.phys.Vec3 velocity = e.getDeltaMovement();
                if (velocity == null) velocity = net.minecraft.world.phys.Vec3.ZERO;
                sb.append(":pose=").append(pose)
                    .append(":vel=").append(String.format(java.util.Locale.ROOT, "%.2f,%.2f,%.2f",
                        velocity.x, velocity.y, velocity.z));
                net.minecraft.world.entity.Entity vehicle = e.getVehicle();
                sb.append(":veh=").append(vehicle != null ? vehicle.getId() : -1);
                List<net.minecraft.world.entity.Entity> passengers = e.getPassengers();
                sb.append(":pass=");
                if (passengers == null || passengers.isEmpty()) {
                    sb.append('-');
                } else {
                    for (int i = 0; i < passengers.size(); i++) {
                        if (i > 0) sb.append(',');
                        var passenger = passengers.get(i);
                        sb.append(passenger != null ? passenger.getId() : -1);
                    }
                }
                if (e instanceof net.minecraft.world.entity.LivingEntity living) {
                    sb.append(":abs=").append(String.format(java.util.Locale.ROOT, "%.2f", living.getAbsorptionAmount()));
                    sb.append(":fx=");
                    java.util.Collection<net.minecraft.world.effect.MobEffectInstance> effects = living.getActiveEffects();
                    if (effects == null || effects.isEmpty()) {
                        sb.append('-');
                    } else {
                        boolean first = true;
                        for (net.minecraft.world.effect.MobEffectInstance effect : effects) {
                            if (effect == null) continue;
                            if (!first) sb.append(';');
                            first = false;
                            sb.append(effectId(effect))
                                .append(':').append(effect.getAmplifier())
                                .append(':').append(effect.getDuration())
                                .append(":amb=").append(effect.isAmbient() ? 1 : 0)
                                .append(":vis=").append(effect.isVisible() ? 1 : 0)
                                .append(":icon=").append(effect.showIcon() ? 1 : 0);
                        }
                        if (first) sb.append('-');
                    }
                    sb.append(":eq=");
                    net.minecraft.world.entity.EquipmentSlot[] slots = {
                        net.minecraft.world.entity.EquipmentSlot.MAINHAND,
                        net.minecraft.world.entity.EquipmentSlot.OFFHAND,
                        net.minecraft.world.entity.EquipmentSlot.FEET,
                        net.minecraft.world.entity.EquipmentSlot.LEGS,
                        net.minecraft.world.entity.EquipmentSlot.CHEST,
                        net.minecraft.world.entity.EquipmentSlot.HEAD
                    };
                    for (int i = 0; i < slots.length; i++) {
                        if (i > 0) sb.append('|');
                        sb.append(equipmentSlotDetail(living.getItemBySlot(slots[i])));
                    }
                } else {
                    sb.append(":abs=-:fx=-:eq=-");
                }
            }
            return sb.toString();
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    private static String horizon$contentsName(Component component) {
        if (component == null || component.getContents() == null) return "null";
        net.minecraft.network.chat.ComponentContents contents = component.getContents();
        if (contents instanceof net.minecraft.network.chat.contents.TranslatableContents) return "TranslatableContents";
        if (contents instanceof net.minecraft.network.chat.contents.PlainTextContents) return "PlainTextContents";
        return "ComponentContents";
    }

    private static String effectId(net.minecraft.world.effect.MobEffectInstance effect) {
        try {
            net.minecraft.core.Holder<net.minecraft.world.effect.MobEffect> holder = effect.getEffect();
            if (holder == null) return "unknown";
            String name = holder.getRegisteredName();
            if (name != null && !name.isEmpty()) return name;
            if (holder.unwrapKey().isPresent()) {
                var location = holder.unwrapKey().get().location();
                if (location != null) return location.toString();
            }
        } catch (Throwable ignored) {
            // fall through
        }
        return "unknown";
    }

    private static String equipmentSlotDetail(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return "-";
        Item item = stack.getItem();
        String id = item == null ? "unknown"
            : (item.horizonId != null && !item.horizonId.isEmpty() ? item.horizonId
                : String.valueOf(BuiltInRegistries.ITEM.getKey(item)));
        return id + ":" + stack.getCount() + ":" + stack.getDamageValue();
    }

    /**
     * Diagnostic query for the smoke test: the chest's slot 5 item details (id, count, damage, max
     * damage, custom name) and the raw NBT block entity at (107, 70, -208) ({@code Foo}/{@code Count}).
     */
    public static String probeBlockEntityPayloads() {
        try {
            if (mc == null || mc.level == null) return "no-level";
            BlockPos chestPos = new BlockPos(106, 70, -208);
            BlockPos rawPos = new BlockPos(107, 70, -208);
            BlockEntity chest = mc.level.getBlockEntity(chestPos);
            ItemStack stack = null;
            if (chest instanceof Container container && container.getContainerSize() > 5) {
                stack = container.getItem(5);
            }
            String itemId = "-";
            int count = 0;
            int dmg = 0;
            int max = 0;
            String name = "-";
            boolean itemOk = false;
            if (stack != null && !stack.isEmpty()) {
                itemId = horizon$itemId(stack.getItem());
                count = stack.getCount();
                dmg = stack.getDamageValue();
                max = stack.getMaxDamage();
                Component custom = stack.get(DataComponents.CUSTOM_NAME);
                if (custom == null) {
                    try { custom = stack.getCustomName(); } catch (Throwable ignored) { custom = null; }
                }
                if (custom != null) name = custom.getString();
                itemOk = true;
            }
            BlockEntity raw = mc.level.getBlockEntity(rawPos);
            String rawType = "-";
            String rawFoo = "-";
            int rawCount = Integer.MIN_VALUE;
            boolean rawOk = false;
            if (raw != null) {
                rawType = dev.horizon.facade.HorizonBlockEntities.idOf(raw.getType());
                CompoundTag tag = raw.saveWithFullMetadata(null);
                if (tag != null) {
                    rawFoo = tag.getStringOr("Foo", "");
                    rawCount = tag.getIntOr("Count", Integer.MIN_VALUE);
                    rawOk = !rawFoo.isEmpty() && rawCount != Integer.MIN_VALUE;
                }
            }
            boolean ok = itemOk && rawOk;
            return (ok ? "ok=true" : "ok=false")
                + " item=" + itemId + " x" + count + " dmg=" + dmg + " max=" + max + " name=" + name
                + " type=" + rawType + " rawFoo=" + rawFoo + " rawCount=" + rawCount;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: the snapshot's sparse stack raw-NBT tail (version 2,
     * F_STACK_NBT). Slot 10's sword gets custom name "Blade" plus backfilled wire damage 50/max
     * 250/max stack 1; the carried sword gets custom name "Carried" and NBT damage 12.
     */
    public static String probeSnapshotStackNbt() {
        try {
            if (mc == null || mc.player == null) return "ok=false no-player";
            ItemStack slot = mc.player.getInventory().getItem(10);
            Component slotName = slot != null && !slot.isEmpty() ? slot.get(DataComponents.CUSTOM_NAME) : null;
            boolean slotOk = slot != null && !slot.isEmpty()
                && slot.getCount() == 1
                && slot.getDamageValue() == 50
                && slot.getMaxDamage() == 250
                && slot.getMaxStackSize() == 1
                && slot.horizonComponents != 0
                && slotName != null && "Blade".equals(slotName.getString());
            ItemStack carried = mc.player.containerMenu != null
                ? mc.player.containerMenu.getCarried() : ItemStack.EMPTY;
            Component carriedName = carried != null && !carried.isEmpty()
                ? carried.get(DataComponents.CUSTOM_NAME) : null;
            boolean carriedOk = carried != null && !carried.isEmpty()
                && carried.getCount() == 1
                && carried.getDamageValue() == 12
                && carried.getMaxDamage() == 250
                && carried.getMaxStackSize() == 1
                && carried.horizonComponents != 0
                && carriedName != null && "Carried".equals(carriedName.getString());
            boolean ok = slotOk && carriedOk;
            return (ok ? "ok=true " : "ok=false ")
                + "slotOk=" + slotOk + " slotDmg=" + (slot == null ? -1 : slot.getDamageValue())
                + " slotName=" + (slotName == null ? "-" : slotName.getString())
                + " carriedOk=" + carriedOk + " carriedDmg=" + (carried == null ? -1 : carried.getDamageValue())
                + " carriedName=" + (carriedName == null ? "-" : carriedName.getString());
        } catch (Throwable t) {
            return "ok=false error=" + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: the decorated pot block entity at (107, 70, -207) is a
     * DecoratedPotBlockEntity with type minecraft:decorated_pot and preserves sherds, item, the
     * unknown key and its metadata on saveWithFullMetadata.
     */
    public static String probeDecoratedPot() {
        try {
            if (mc == null || mc.level == null) return "ok=false no-level";
            BlockPos pos = new BlockPos(107, 70, -207);
            BlockEntity be = mc.level.getBlockEntity(pos);
            boolean cls = be instanceof net.minecraft.world.level.block.entity.DecoratedPotBlockEntity;
            String type = be != null ? dev.horizon.facade.HorizonBlockEntities.idOf(be.getType()) : "-";
            boolean typeOk = "minecraft:decorated_pot".equals(type);
            boolean sherdsOk = false, itemOk = false, extraOk = false, metaOk = false;
            if (be != null) {
                CompoundTag tag = be.saveWithFullMetadata(null);
                if (tag != null) {
                    CompoundTag sherds = tag.getCompoundOrEmpty("sherds");
                    sherdsOk = "minecraft:brick".equals(sherds.getStringOr("back", ""))
                        && "minecraft:brick".equals(sherds.getStringOr("left", ""))
                        && "minecraft:brick".equals(sherds.getStringOr("right", ""))
                        && "minecraft:skull_pottery_sherd".equals(sherds.getStringOr("front", ""));
                    CompoundTag itemTag = tag.getCompoundOrEmpty("item");
                    ItemStack itemStack = ItemStack.parse(null, itemTag).orElse(ItemStack.EMPTY);
                    Component itemName = itemStack.isEmpty() ? null : itemStack.get(DataComponents.CUSTOM_NAME);
                    itemOk = !itemStack.isEmpty() && itemStack.getCount() == 1
                        && itemName != null && "PotItem".equals(itemName.getString());
                    extraOk = "keep".equals(tag.getStringOr("UnknownPotKey", ""));
                    metaOk = "minecraft:decorated_pot".equals(tag.getStringOr("id", ""))
                        && tag.getIntOr("x", Integer.MIN_VALUE) == 107
                        && tag.getIntOr("y", Integer.MIN_VALUE) == 70
                        && tag.getIntOr("z", Integer.MIN_VALUE) == -207;
                }
            }
            boolean ok = cls && typeOk && sherdsOk && itemOk && extraOk && metaOk;
            return (ok ? "ok=true " : "ok=false ")
                + "cls=" + cls + " type=" + type + " typeOk=" + typeOk
                + " sherds=" + sherdsOk + " item=" + itemOk + " extra=" + extraOk + " meta=" + metaOk;
        } catch (Throwable t) {
            return "ok=false error=" + t;
        }
    }

    private static boolean horizon$patchOk(DataComponentPatch patch) {
        if (patch == null) return false;
        java.util.Optional<?> damage = patch.get(DataComponents.DAMAGE);
        java.util.Optional<?> nameOpt = patch.get(DataComponents.CUSTOM_NAME);
        Object name = nameOpt != null ? nameOpt.orElse(null) : null;
        boolean nameOk = name instanceof Component c && "PatchName".equals(c.getString());
        boolean damageOk = damage != null && damage.isPresent() && Integer.valueOf(5).equals(damage.get());
        boolean removed = patch.split().removed().contains(DataComponents.TOOLTIP_STYLE);
        return damageOk && nameOk && removed && patch.size() == 3;
    }

    private static DataComponentPatch horizon$samplePatch() {
        return DataComponentPatch.builder()
            .set(DataComponents.DAMAGE, Integer.valueOf(5))
            .set(DataComponents.CUSTOM_NAME, Component.literal("PatchName"))
            .remove(DataComponents.TOOLTIP_STYLE)
            .build();
    }

    /**
     * Diagnostic query for the smoke test: the component stream codecs (DataComponentType,
     * DataComponentPatch plain and delimited, TypedDataComponent) and ItemStack.MAP_CODEC round-trips.
     */
    public static String probeComponentStreams() {
        boolean typeOk = false, patchOk = false, delimitedOk = false, typedOk = false, mapOk = false;
        try {
            ByteBuf raw = Unpooled.buffer();
            try {
                RegistryFriendlyByteBuf buf = new RegistryFriendlyByteBuf(raw, RegistryAccess.EMPTY);
                DataComponentType.STREAM_CODEC.encode(buf, DataComponents.DAMAGE);
                DataComponentType.STREAM_CODEC.encode(buf, DataComponents.CUSTOM_NAME);
                DataComponentType<?> type1 = DataComponentType.STREAM_CODEC.decode(buf);
                DataComponentType<?> type2 = DataComponentType.STREAM_CODEC.decode(buf);
                typeOk = type1 == DataComponents.DAMAGE && type2 == DataComponents.CUSTOM_NAME;

                DataComponentPatch sample = horizon$samplePatch();
                DataComponentPatch.STREAM_CODEC.encode(buf, sample);
                DataComponentPatch plain = DataComponentPatch.STREAM_CODEC.decode(buf);
                patchOk = horizon$patchOk(plain);

                DataComponentPatch.DELIMITED_STREAM_CODEC.encode(buf, sample);
                DataComponentPatch delimited = DataComponentPatch.DELIMITED_STREAM_CODEC.decode(buf);
                delimitedOk = horizon$patchOk(delimited);

                TypedDataComponent<Integer> typed = new TypedDataComponent<>(DataComponents.DAMAGE, Integer.valueOf(9));
                TypedDataComponent.STREAM_CODEC.encode(buf, typed);
                TypedDataComponent<?> backTyped = TypedDataComponent.STREAM_CODEC.decode(buf);
                typedOk = backTyped != null && backTyped.type() == DataComponents.DAMAGE
                    && Integer.valueOf(9).equals(backTyped.value());

                CompoundTag inputTag = new CompoundTag();
                inputTag.putString("id", "minecraft:diamond_sword");
                inputTag.putInt("count", 1);
                CompoundTag components = new CompoundTag();
                components.putString("minecraft:custom_name", "MapBlade");
                CompoundTag customData = new CompoundTag();
                customData.putString("note", "map");
                components.put("minecraft:custom_data", customData);
                components.putString("minecraft:test_unknown", "keep");
                inputTag.put("components", components);
                ItemStack input = ItemStack.parse(null, inputTag).orElse(ItemStack.EMPTY);
                Tag encoded = ItemStack.MAP_CODEC.codec().encodeStart(NbtOps.INSTANCE, input).result().orElse(null);
                ItemStack decoded = encoded != null
                    ? ItemStack.MAP_CODEC.codec().parse(NbtOps.INSTANCE, encoded).result().orElse(ItemStack.EMPTY)
                    : ItemStack.EMPTY;
                CompoundTag resaved = decoded.isEmpty() ? new CompoundTag()
                    : (decoded.save(null) instanceof CompoundTag ct ? ct : new CompoundTag());
                CompoundTag resavedComps = resaved.getCompoundOrEmpty("components");
                Component decodedName = decoded.isEmpty() ? null : decoded.get(DataComponents.CUSTOM_NAME);
                CustomData decodedCustom = decoded.isEmpty() ? null : decoded.get(DataComponents.CUSTOM_DATA);
                boolean encodedShape = encoded instanceof CompoundTag enc
                    && "minecraft:diamond_sword".equals(enc.getStringOr("id", ""));
                mapOk = !input.isEmpty() && !decoded.isEmpty() && encodedShape
                    && decoded.getItem() == input.getItem()
                    && decoded.getCount() == 1
                    && decodedName != null && "MapBlade".equals(decodedName.getString())
                    && decodedCustom != null && "map".equals(decodedCustom.copyTag().getStringOr("note", ""))
                    && "keep".equals(resavedComps.getStringOr("minecraft:test_unknown", ""))
                    && ItemStack.isSameItemSameComponents(input, decoded);
            } finally {
                raw.release();
            }
            boolean ok = typeOk && patchOk && delimitedOk && typedOk && mapOk;
            return (ok ? "ok=true " : "ok=false ")
                + "type=" + typeOk + " patch=" + patchOk + " delimited=" + delimitedOk
                + " typed=" + typedOk + " map=" + mapOk;
        } catch (Throwable t) {
            return "ok=false type=" + typeOk + " patch=" + patchOk + " delimited=" + delimitedOk
                + " typed=" + typedOk + " map=" + mapOk + " error=" + t;
        }
    }

    // ---- MiniHUD / Servux / Carpet probes (reflection; the mods may be absent) ----

    private static Object horizon$static(Object value, String field) {
        return horizon$field(value, field);
    }

    private static Object horizon$field(Object target, String name) {
        if (target == null || name == null) return null;
        boolean isStatic = target instanceof Class<?>;
        Class<?> c = isStatic ? (Class<?>) target : target.getClass();
        for (; c != null; c = c.getSuperclass()) {
            try {
                java.lang.reflect.Field f = c.getDeclaredField(name);
                f.setAccessible(true);
                return f.get(isStatic ? null : target);
            } catch (NoSuchFieldException ignored) {
                // try the superclass
            } catch (Throwable t) {
                return null;
            }
        }
        return null;
    }

    private static Object horizon$invoke(Object target, String name, Object... args) {
        if (target == null || name == null) return null;
        boolean isStatic = target instanceof Class<?>;
        Class<?> c = isStatic ? (Class<?>) target : target.getClass();
        try {
            for (java.lang.reflect.Method m : c.getMethods()) {
                if (!m.getName().equals(name) || m.getParameterCount() != args.length) continue;
                m.setAccessible(true);
                return m.invoke(isStatic ? null : target, args);
            }
        } catch (Throwable ignored) {
            // missing or throwing method: treat as absent
        }
        return null;
    }

    private static Object horizon$invokeAny(Object target, String... names) {
        for (String name : names) {
            Object value = horizon$invoke(target, name);
            if (value != null) return value;
        }
        return null;
    }

    private static boolean horizon$bool(Object value, boolean fallback) {
        return value instanceof Boolean b ? b.booleanValue() : fallback;
    }

    private static String horizon$text(Object value, String fallback) {
        if (value == null) return fallback;
        String s = String.valueOf(value);
        return s.isEmpty() ? fallback : s;
    }

    /**
     * Enables the MiniHUD features the smoke test drives: structure bounding boxes
     * ({@code OVERLAY_STRUCTURE_MAIN_TOGGLE}), the Servux HUD data sync ({@code HUD_DATA_SYNC}),
     * mob caps ({@code MOB_CAPS}) and entity data sync, then registers the structure and HUD
     * channels. Reflection only (the mods are optional); never throws.
     */
    public static void enableMiniHud() {
        try {
            Class<?> rendererToggle = Class.forName("fi.dy.masa.minihud.config.RendererToggle");
            Object toggle = horizon$static(rendererToggle, "OVERLAY_STRUCTURE_MAIN_TOGGLE");
            horizon$invoke(toggle, "setBooleanValue", Boolean.TRUE);
        } catch (Throwable t) { fail("enableMiniHud", t); }
        try {
            Class<?> dataStorage = Class.forName("fi.dy.masa.minihud.util.DataStorage");
            Object ds = horizon$invoke(dataStorage, "getInstance");
            if (ds == null) ds = horizon$static(dataStorage, "INSTANCE");
            horizon$invoke(ds, "registerStructureChannel");
        } catch (Throwable t) { fail("enableMiniHud", t); }
        try {
            Class<?> generic = Class.forName("fi.dy.masa.minihud.config.Configs$Generic");
            Object hudSync = horizon$static(generic, "HUD_DATA_SYNC");
            horizon$invoke(hudSync, "setBooleanValue", Boolean.TRUE);
            Object entitySync = horizon$static(generic, "ENTITY_DATA_SYNC");
            horizon$invoke(entitySync, "setBooleanValue", Boolean.TRUE);
        } catch (Throwable t) { fail("enableMiniHud", t); }
        try {
            Class<?> hudData = Class.forName("fi.dy.masa.minihud.data.HudDataManager");
            Object hd = horizon$invoke(hudData, "getInstance");
            if (hd == null) hd = horizon$static(hudData, "INSTANCE");
            horizon$invoke(hd, "registerChannel");
        } catch (Throwable t) { fail("enableMiniHud", t); }
        try {
            Class<?> infoToggle = Class.forName("fi.dy.masa.minihud.config.InfoToggle");
            Object mobCaps = horizon$static(infoToggle, "MOB_CAPS");
            horizon$invoke(mobCaps, "setBooleanValue", Boolean.TRUE);
        } catch (Throwable t) { fail("enableMiniHud", t); }
    }

    /**
     * Diagnostic query for the smoke test: MiniHUD's Servux/carpet state (structure count and first
     * box, HUD metadata, TPS/MSPT, Carpet server flag, mob caps). One line of tokens; missing
     * pieces are {@code -}. Never throws.
     */
    public static String probeMiniHud() {
        Object ds = null;
        try {
            Class<?> dataStorage = Class.forName("fi.dy.masa.minihud.util.DataStorage");
            ds = horizon$invoke(dataStorage, "getInstance");
            if (ds == null) ds = horizon$static(dataStorage, "INSTANCE");
        } catch (Throwable ignored) {
            ds = null;
        }
        Object hd = null;
        try {
            Class<?> hudData = Class.forName("fi.dy.masa.minihud.data.HudDataManager");
            hd = horizon$invoke(hudData, "getInstance");
            if (hd == null) hd = horizon$static(hudData, "INSTANCE");
        } catch (Throwable ignored) {
            hd = null;
        }

        // Structures
        Object structures = horizon$field(ds, "structures");
        Object count = horizon$invoke(ds, "getStrucutreCount");
        if (!(count instanceof Number) && structures != null) {
            count = horizon$invoke(structures, "size");
        }
        String structCount = count instanceof Number n ? String.valueOf(n.intValue()) : "-";
        String boxes = "-";
        try {
            if (structures != null) {
                Object first = null;
                Object entries = horizon$invoke(structures, "entries");
                if (entries instanceof Iterable<?> it) {
                    for (Object e : it) { first = e; break; }
                } else if (entries != null && entries.getClass().isArray()) {
                    if (java.lang.reflect.Array.getLength(entries) > 0) first = java.lang.reflect.Array.get(entries, 0);
                }
                Object structureData = null;
                if (first instanceof java.util.Map.Entry<?, ?> entry) {
                    structureData = entry.getValue();
                } else if (first != null && !(entries instanceof Iterable<?>)) {
                    structureData = first;
                }
                if (structureData instanceof java.util.Collection<?> col) {
                    structureData = col.isEmpty() ? null : col.iterator().next();
                }
                if (structureData != null) {
                    Object box = horizon$invoke(structureData, "getBoundingBox");
                    if (box == null) box = horizon$field(structureData, "mainBox");
                    if (box != null) {
                        Object minX = horizon$field(box, "minX");
                        Object minY = horizon$field(box, "minY");
                        Object minZ = horizon$field(box, "minZ");
                        Object maxX = horizon$field(box, "maxX");
                        Object maxY = horizon$field(box, "maxY");
                        Object maxZ = horizon$field(box, "maxZ");
                        if (minX instanceof Number a && minY instanceof Number b && minZ instanceof Number c
                                && maxX instanceof Number d && maxY instanceof Number e && maxZ instanceof Number f) {
                            boxes = a.intValue() + "," + b.intValue() + "," + c.intValue() + ","
                                + d.intValue() + "," + e.intValue() + "," + f.intValue();
                        }
                    }
                }
            }
        } catch (Throwable ignored) {
            boxes = "-";
        }

        // HUD data (spawn, seed, radius, servux)
        String spawn = "-";
        Object spawnPos = horizon$invoke(hd, "getWorldSpawn");
        if (spawnPos == null) spawnPos = horizon$field(hd, "worldSpawn");
        if (spawnPos != null) {
            // BlockPos is a Minecraft facade class: its runtime names are intermediary.
            Object x = horizon$invokeAny(spawnPos, "getX", "method_10263");
            Object y = horizon$invokeAny(spawnPos, "getY", "method_10264");
            Object z = horizon$invokeAny(spawnPos, "getZ", "method_10260");
            if (x instanceof Number a && y instanceof Number b && z instanceof Number c) {
                spawn = a.intValue() + "," + b.intValue() + "," + c.intValue();
            }
        }
        Object spawnValidObj = horizon$invoke(hd, "isWorldSpawnKnown");
        if (!(spawnValidObj instanceof Boolean)) spawnValidObj = horizon$field(hd, "worldSpawnValid");
        boolean spawnValid = horizon$bool(spawnValidObj, false);
        Object radius = horizon$invoke(hd, "getSpawnChunkRadius");
        if (!(radius instanceof Number)) radius = horizon$field(hd, "spawnChunkRadius");
        String radiusStr = radius instanceof Number n ? String.valueOf(n.intValue()) : "-";
        Object seed = horizon$invoke(hd, "worldSeed");
        if (!(seed instanceof Number)) seed = horizon$field(hd, "worldSeed");
        String seedStr = seed instanceof Number n ? String.valueOf(n.longValue()) : "-";
        Object seedValidObj = horizon$field(hd, "worldSeedValid");
        if (!(seedValidObj instanceof Boolean)) seedValidObj = horizon$invoke(hd, "hasStoredWorldSeed");
        boolean seedValid = horizon$bool(seedValidObj, false);
        boolean hudServux = horizon$bool(horizon$invoke(hd, "hasServuxServer"), false);
        Object hudVersionObj = horizon$invoke(hd, "getServuxVersion");
        if (hudVersionObj == null) hudVersionObj = horizon$field(hd, "servuxVersion");
        String hudVersion = horizon$text(hudVersionObj, "-");

        // TPS / carpet (DataStorage)
        Object tps = horizon$invoke(ds, "getServerTPS");
        if (!(tps instanceof Number)) tps = horizon$field(ds, "serverTPS");
        Object mspt = horizon$invoke(ds, "getServerMSPT");
        if (!(mspt instanceof Number)) mspt = horizon$field(ds, "serverMSPT");
        Object tpsValidObj = horizon$invoke(ds, "hasTPSData");
        if (!(tpsValidObj instanceof Boolean)) tpsValidObj = horizon$field(ds, "serverTPSValid");
        boolean tpsValid = horizon$bool(tpsValidObj, false);
        Object carpetObj = horizon$invoke(ds, "hasCarpetServer");
        if (!(carpetObj instanceof Boolean)) carpetObj = horizon$field(ds, "carpetServer");
        boolean carpet = horizon$bool(carpetObj, false);
        String tpsStr = tps instanceof Number n ? String.format(java.util.Locale.ROOT, "%.1f", n.doubleValue()) : "-";
        String msptStr = mspt instanceof Number n ? String.format(java.util.Locale.ROOT, "%.1f", n.doubleValue()) : "-";

        // Mob caps (DataStorage.getMobCapData())
        boolean mobcapValid = false;
        String mobcaps = "-";
        try {
            Object handler = horizon$invoke(ds, "getMobCapData");
            boolean handlerValid = horizon$bool(horizon$invoke(handler, "getHasValidData"), false);
            Object capData = horizon$invoke(handler, "getMobCapData");
            boolean dataValid = horizon$bool(horizon$invoke(capData, "getHasValidData"), false);
            mobcapValid = handlerValid && dataValid;
            if (mobcapValid) {
                Object data = horizon$field(capData, "data");
                if (data != null && data.getClass().isArray()) {
                    int n = java.lang.reflect.Array.getLength(data);
                    StringBuilder sb = new StringBuilder();
                    for (int i = 0; i < n; i++) {
                        Object cap = java.lang.reflect.Array.get(data, i);
                        Object cur = horizon$invoke(cap, "getCurrent");
                        if (!(cur instanceof Number)) cur = horizon$field(cap, "current");
                        Object max = horizon$invoke(cap, "getCap");
                        if (!(max instanceof Number)) max = horizon$field(cap, "cap");
                        int c = cur instanceof Number a ? a.intValue() : -1;
                        int m = max instanceof Number a ? a.intValue() : -1;
                        if (i > 0) sb.append(',');
                        sb.append(c).append('/').append(m);
                    }
                    if (sb.length() > 0) mobcaps = sb.toString();
                }
            }
        } catch (Throwable ignored) {
            mobcapValid = false;
            mobcaps = "-";
        }

        return "servuxStruct=" + structCount
            + " boxes=" + boxes
            + " spawn=" + spawn
            + " spawnValid=" + spawnValid
            + " radius=" + radiusStr
            + " seed=" + seedStr
            + " seedValid=" + seedValid
            + " hudServux=" + hudServux
            + " hudVersion=" + hudVersion
            + " tps=" + tpsStr
            + " mspt=" + msptStr
            + " tpsValid=" + tpsValid
            + " carpet=" + carpet
            + " mobcapValid=" + mobcapValid
            + " mobcaps=" + mobcaps;
    }

    // ---- v2 block model / biome climate probes ----

    /** Biome climate: grass modifier, base temperature and downfall per biome id (JNI `([Ljava/lang/String;[B[F[F)V`). */
    public static void setBiomeClimate(String[] ids, byte[] modifiers, float[] temperatures, float[] downfalls) {
        try { HorizonBiomes.setClimate(ids, modifiers, temperatures, downfalls); } catch (Throwable t) { fail("setBiomeClimate", t); }
    }

    /**
     * Diagnostic query for the smoke test: v2 fed state models. Exercises weighted variant selection
     * over the grass_block state (both fixture sprites across seeds), multipart part collection on
     * oak_fence, the fed quad colour folded into BakedQuad vertex colour, and the position seed.
     */
    public static String probeBlockModelVariants() {
        try {
            dev.horizon.facade.HorizonBlocks.init();
            BlockState grass = dev.horizon.facade.HorizonBlocks.state(
                "minecraft:grass_block", List.of(), null, 0, 0, 0, 0, List.of());
            BlockState fence = dev.horizon.facade.HorizonBlocks.state(
                "minecraft:oak_fence", List.of(), null, 0, 0, 0, 0, List.of());
            dev.horizon.facade.HorizonBlockModel grassModel = new dev.horizon.facade.HorizonBlockModel(grass);

            java.util.LinkedHashSet<String> grassSprites = new java.util.LinkedHashSet<>();
            boolean grassPartsOk = true;
            for (long seed = 0L; seed < 32L; seed++) {
                if (!horizon$collectSinglePartSprite(grassModel, seed, grassSprites)) grassPartsOk = false;
            }
            // Small raw LegacyRandomSource seeds share their high bits; if the weighted draw did
            // not show both fixture sprites, also sample position-like seeds.
            for (int i = 0; i < 256 && grassSprites.size() < 2; i++) {
                long seed = dev.horizon.facade.HorizonBlockModel.horizon$positionSeed(
                    i * 37 + 1, 70 + i, -i * 13 - 5);
                if (!horizon$collectSinglePartSprite(grassModel, seed, grassSprites)) grassPartsOk = false;
            }
            boolean grassOk = grassPartsOk && grassSprites.size() >= 2;

            HorizonModels.StateModel grassFed = HorizonModels.lookup("minecraft:grass_block");
            boolean grassWeighted = grassFed != null && !grassFed.isMultipart()
                && grassFed.variant != null && grassFed.variant.weighted;
            int quadColor = 0;
            if (grassFed != null && grassFed.variant != null) {
                for (int i = 0; i < grassFed.variant.entryCount(); i++) {
                    HorizonModels.BakedModel bm = grassFed.variant.modelAt(i);
                    if (bm == null || bm.quads == null) continue;
                    for (HorizonModels.Quad q : bm.quads) {
                        if (q != null && q.color != 0) {
                            quadColor = q.color;
                            break;
                        }
                    }
                    if (quadColor != 0) break;
                }
            }
            boolean colorFieldOk = quadColor != 0;
            boolean modelTableOk = false;
            if (grassFed != null && grassFed.variant != null && grassFed.variant.weighted) {
                int selected = grassFed.variant.select(RandomSource.create(7L));
                HorizonModels.BakedModel viaTable = HorizonModels.model(selected);
                HorizonModels.BakedModel viaPick = grassFed.variant.pickModel(RandomSource.create(7L));
                modelTableOk = viaTable != null && viaTable == viaPick;
            }
            int vertexColor = -1;
            List<BakedQuad> grassAll = grassModel.allQuads();
            if (grassAll != null) {
                for (BakedQuad quad : grassAll) {
                    if (quad == null || quad.vertices() == null || quad.vertices().length < 4) continue;
                    int c = quad.vertices()[3];
                    if (c != -1 && c != 0) {
                        vertexColor = c;
                        break;
                    }
                }
            }
            boolean vertexColorOk = quadColor != 0 && vertexColor == quadColor;

            dev.horizon.facade.HorizonBlockModel fenceModel = new dev.horizon.facade.HorizonBlockModel(fence);
            List<BlockModelPart> fenceParts = fenceModel.collectParts(RandomSource.create(42L));
            int fenceQuads = 0;
            if (fenceParts != null) {
                for (BlockModelPart part : fenceParts) {
                    if (part == null) continue;
                    for (Direction direction : Direction.values()) {
                        List<BakedQuad> quads = part.getQuads(direction);
                        if (quads != null) fenceQuads += quads.size();
                    }
                    List<BakedQuad> unculled = part.getQuads(null);
                    if (unculled != null) fenceQuads += unculled.size();
                }
            }
            boolean fenceOk = fenceParts != null && fenceParts.size() == 2 && fenceQuads > 0;

            long posSeed = dev.horizon.facade.HorizonBlockModel.horizon$positionSeed(104, 70, -207);
            long posSeedOther = dev.horizon.facade.HorizonBlockModel.horizon$positionSeed(105, 70, -207);
            boolean posSeedOk = posSeed != 0L && posSeedOther != 0L && posSeed != posSeedOther;

            boolean ok = grassOk && grassWeighted && colorFieldOk && modelTableOk && vertexColorOk
                && fenceOk && posSeedOk;
            String detail = String.format(java.util.Locale.ROOT,
                "grassPartsOk=%s grassSprites=%d grassWeighted=%s modelTable=%s color=%08X vertexColor=%08X fenceParts=%d fenceQuads=%d posSeed=%d posSeedOther=%d",
                grassPartsOk, grassSprites.size(), grassWeighted, modelTableOk, quadColor, vertexColor,
                fenceParts == null ? -1 : fenceParts.size(), fenceQuads, posSeed, posSeedOther);
            return (ok ? "ok=true " : "ok=false ") + detail;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    private static boolean horizon$collectSinglePartSprite(dev.horizon.facade.HorizonBlockModel model, long seed,
                                                           java.util.Set<String> sprites) {
        List<BlockModelPart> parts = new ArrayList<>();
        model.collectParts(RandomSource.create(seed), parts);
        if (parts.size() != 1) return false;
        String sprite = horizon$firstPartSprite(parts);
        if (sprite != null && !"none".equals(sprite)) sprites.add(sprite);
        return true;
    }

    private static String horizon$firstPartSprite(List<BlockModelPart> parts) {
        if (parts == null) return "none";
        for (BlockModelPart part : parts) {
            if (part == null) continue;
            for (Direction direction : Direction.values()) {
                List<BakedQuad> quads = part.getQuads(direction);
                if (quads == null) continue;
                for (BakedQuad quad : quads) {
                    String sprite = horizon$quadSprite(quad);
                    if (sprite != null) return sprite;
                }
            }
            List<BakedQuad> unculled = part.getQuads(null);
            if (unculled == null) continue;
            for (BakedQuad quad : unculled) {
                String sprite = horizon$quadSprite(quad);
                if (sprite != null) return sprite;
            }
        }
        return "none";
    }

    private static String horizon$quadSprite(BakedQuad quad) {
        if (quad == null || quad.sprite() == null) return null;
        try {
            var contents = quad.sprite().contents();
            if (contents != null && contents.name() != null) return contents.name().toString();
        } catch (Throwable ignored) {}
        try {
            var id = quad.sprite().horizon$id();
            return id != null ? id.toString() : null;
        } catch (Throwable ignored) {}
        return null;
    }

    /**
     * Diagnostic query for the smoke test: biome grass colour modifiers and climate. Feeds dark
     * forest (1), swamp (2) and no-modifier (0) test biomes, checks the dark forest blend, scans a
     * grid for swamp noise hits and base hits, and checks the fed base temperature.
     */
    public static String probeBiomeModifiers() {
        try {
            String[] ids = {"horizon:test_dark_forest", "horizon:test_swamp", "horizon:test_plains"};
            int base = 0x79C05A;
            int[] colors = new int[ids.length * 3];
            for (int i = 0; i < ids.length; i++) {
                colors[i * 3] = base;
                colors[i * 3 + 1] = 0x59AE30;
                colors[i * 3 + 2] = 0x3F76E4;
            }
            byte[] modifiers = {1, 2, 0};
            float[] temperatures = {0.7F, 0.8F, 0.25F};
            float[] downfalls = {0.8F, 0.9F, 0.4F};
            HorizonBiomes.setColors(ids, colors);
            setBiomeClimate(ids, modifiers, temperatures, downfalls);

            net.minecraft.world.level.biome.Biome dark = HorizonBiomes.biome(ids[0]);
            net.minecraft.world.level.biome.Biome swamp = HorizonBiomes.biome(ids[1]);
            net.minecraft.world.level.biome.Biome plains = HorizonBiomes.biome(ids[2]);
            if (dark == null || swamp == null || plains == null) return "ok=false missing-biome";

            int darkExpected = ((base & 0xFEFEFE) + 0x28340A) >> 1;
            int darkActual = dark.getGrassColor(0.0, 0.0) & 0xFFFFFF;
            boolean darkOk = darkActual == darkExpected;

            int swampHits = 0;
            int baseHits = 0;
            for (int x = -1000; x <= 1000; x += 17) {
                for (int z = -1000; z <= 1000; z += 17) {
                    int c = swamp.getGrassColor(x, z) & 0xFFFFFF;
                    if (c == 0x4C763C) {
                        swampHits++;
                    } else if (c == 0x6A7039) {
                        baseHits++;
                    }
                }
            }
            boolean swampOk = swampHits > 0 && baseHits > 0;

            int plainsGrass = plains.getGrassColor(12.0, -34.0) & 0xFFFFFF;
            boolean plainsOk = plainsGrass == base;
            boolean tempOk = plains.getBaseTemperature() == 0.25F;
            boolean ok = darkOk && swampOk && plainsOk && tempOk;
            String detail = String.format(java.util.Locale.ROOT,
                "dark=%06X darkExpected=%06X swampHits=%d baseHits=%d plains=%06X temp=%.2f",
                darkActual, darkExpected, swampHits, baseHits, plainsGrass, plains.getBaseTemperature());
            return (ok ? "ok=true " : "ok=false ") + detail;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: per-mob entity subclasses, EntityType base classes,
     * LegacyRandomSource seeding constants and the renderer/freecam facade hooks.
     */
    public static String probeEntitySubclasses() {
        try {
            if (mc == null || mc.level == null) return "no-level";
            net.minecraft.world.entity.Entity pigEntity = mc.level.getEntity(1001);
            net.minecraft.world.entity.Entity zombieEntity = mc.level.getEntity(1002);
            net.minecraft.world.entity.Entity playerEntity = mc.level.getEntity(1003);
            boolean pig = pigEntity instanceof net.minecraft.world.entity.animal.Pig;
            boolean zombie = zombieEntity instanceof net.minecraft.world.entity.monster.Zombie;
            boolean player = playerEntity instanceof net.minecraft.world.entity.player.Player;
            net.minecraft.world.entity.EntityType<?> pigType = pigEntity != null ? pigEntity.getType()
                : net.minecraft.world.entity.EntityType.byString("minecraft:pig").orElse(null);
            net.minecraft.world.entity.EntityType<?> zombieType = zombieEntity != null ? zombieEntity.getType()
                : net.minecraft.world.entity.EntityType.byString("minecraft:zombie").orElse(null);
            boolean base = pigType != null && pigType.getBaseClass() == net.minecraft.world.entity.animal.Pig.class
                && zombieType != null && zombieType.getBaseClass() == net.minecraft.world.entity.monster.Zombie.class;
            boolean rng = RandomSource.create(0L).nextInt() == -1155484576;
            boolean rngLong = RandomSource.create(0L).nextLong() == -4962768465676381896L;
            boolean cam = mc.player != null && mc.getCameraEntity() == mc.player;
            boolean disp = false;
            try {
                if (mc.levelRenderer != null) {
                    mc.levelRenderer.setSectionDirty(0, 0, 0);
                    mc.levelRenderer.setSectionDirtyWithNeighbors(0, 0, 0);
                }
                if (mc.gameRenderer != null) {
                    mc.gameRenderer.setRenderHand(true);
                }
                net.minecraft.client.renderer.entity.EntityRenderDispatcher dispatcher = mc.getEntityRenderDispatcher();
                if (dispatcher != null && mc.gameRenderer != null && mc.player != null) {
                    dispatcher.prepare(mc.level, mc.gameRenderer.getMainCamera(), mc.player);
                    int light = dispatcher.getPackedLightCoords(mc.player, 0.0F);
                    boolean should = dispatcher.shouldRender(mc.player, null, 0.0, 0.0, 0.0);
                    disp = light >= 0 && should;
                }
            } catch (Throwable t) {
                disp = false;
            }
            boolean ok = pig && zombie && player && base && rng && rngLong && cam && disp;
            return (ok ? "ok=true " : "ok=false ")
                + "pig=" + pig + " zombie=" + zombie + " player=" + player
                + " base=" + base + " rng=" + rng + " rngLong=" + rngLong
                + " cam=" + cam + " disp=" + disp;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    // ---- player list / recipe book flow / HUD text / chat / creative / mod probes ----

    /**
     * Diagnostic query for the smoke test: the player list fed by Bridge.setPlayerList. Checks Tester
     * (SURVIVAL, latency 42, gold display name "Tester") and the spectator entry by UUID, plus the
     * online/listed counts.
     */
    public static String probePlayerList() {
        try {
            ClientPacketListener conn = mc == null ? null : mc.getConnection();
            if (conn == null) return "ok=false no-connection";
            PlayerInfo tester = conn.getPlayerInfo("Tester");
            PlayerInfo spec = conn.getPlayerInfo(UUID.fromString("22222222-3333-4444-5555-666666666666"));
            boolean testerOk = tester != null
                && tester.getProfile() != null
                && "Tester".equals(tester.getProfile().getName())
                && tester.getGameMode() == GameType.SURVIVAL
                && tester.getLatency() == 42;
            boolean testerDisplayOk = false;
            String testerColor = "-";
            if (testerOk && tester.getTabListDisplayName() != null) {
                Component name = tester.getTabListDisplayName();
                Style st = name.getStyle();
                if (st != null && st.getColor() != null) {
                    testerColor = String.format(java.util.Locale.ROOT, "%06X", st.getColor().getValue() & 0xFFFFFF);
                    testerDisplayOk = "Tester".equals(name.getString())
                        && (st.getColor().getValue() & 0xFFFFFF) == 0xFFAA00;
                }
            }
            boolean specOk = spec != null
                && spec.getProfile() != null
                && spec.getGameMode() == GameType.SPECTATOR
                && spec.getLatency() == 17;
            boolean specDisplayOk = false;
            if (specOk && spec.getTabListDisplayName() != null) {
                Component name = spec.getTabListDisplayName();
                Style st = name.getStyle();
                specDisplayOk = st != null && Boolean.TRUE.equals(st.isItalic())
                    && st.getColor() != null && (st.getColor().getValue() & 0xFFFFFF) == 0xAAAAAA;
            }
            int online = conn.getOnlinePlayers() != null ? conn.getOnlinePlayers().size() : 0;
            int listed = conn.getListedOnlinePlayers() != null ? conn.getListedOnlinePlayers().size() : 0;
            boolean testerAll = testerOk && testerDisplayOk;
            boolean specAll = specOk && specDisplayOk;
            boolean ok = testerAll && specAll && online >= 2 && listed >= 2;
            return (ok ? "ok=true " : "ok=false ")
                + "online=" + online + " listed=" + listed
                + " tester=" + testerAll + " spec=" + specAll + " color=" + testerColor;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: the open recipe-book screen's fed settings, ghost recipe
     * packet/ghost slots, recipe click (display id 7) and settings update packet.
     */
    public static String probeRecipeBookFlow() {
        try {
            if (mc == null || mc.player == null || mc.screen == null) return "ok=false no-screen";
            AbstractRecipeBookScreen<?> screen = mc.screen instanceof AbstractRecipeBookScreen<?> s ? s : null;
            if (screen == null) return "ok=false not-recipe-screen";
            RecipeBookComponent<?> comp = screen.horizon$recipeBookComponent();
            if (comp == null) return "ok=false no-component";
            ClientRecipeBook book = mc.player.getRecipeBook();
            boolean open = book != null && book.isOpen(RecipeBookType.CRAFTING);
            boolean filtering = book != null && book.isFiltering(RecipeBookType.CRAFTING);
            ClientPacketListener conn = mc.getConnection();
            boolean ghostPkt = conn != null && conn.horizon$lastGhostRecipe() != null;
            int ghostSlots = comp.getGhostSlots() != null ? comp.getGhostSlots().size() : 0;
            boolean clicked = comp.horizon$clickRecipe(new RecipeDisplayId(7), false);
            try { comp.sendUpdateSettings(); } catch (Throwable ignored) {}
            RecipeDisplayId last = comp.getLastRecipe();
            boolean lastOk = last != null && last.index() == 7;
            boolean ok = open && !filtering && ghostPkt && ghostSlots > 0 && clicked && lastOk;
            return (ok ? "ok=true " : "ok=false ")
                + "open=" + open + " filtering=" + filtering + " ghostPkt=" + ghostPkt
                + " ghostSlots=" + ghostSlots + " clicked=" + clicked
                + " last=" + (last == null ? "-" : String.valueOf(last.index()));
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /** Diagnostic query for the smoke test: styled HUD text (DrawList op 10 TEXT_STYLED). */
    public static String probeStyledHud() {
        boolean prev = hudRenderActive;
        try {
            if (mc == null || mc.font == null) return "ok=false no-font";
            DrawList.clear();
            hudRenderActive = true;
            GuiGraphics g = new GuiGraphics(mc, null);
            Component c = Component.literal("Hi").withStyle(
                Style.EMPTY.withBold(true).withColor(TextColor.fromRgb(0xFF5555)));
            g.drawString(mc.font, c, 5, 6, 0xFFFFFFFF, true);
            ByteBuffer b = DrawList.BUF.duplicate().order(ByteOrder.LITTLE_ENDIAN);
            int used = b.getInt(0);
            if (used < 24 || used > b.capacity()) return "ok=false used=" + used;
            int op = b.get(4) & 0xff;
            float x = b.getFloat(5), y = b.getFloat(9);
            int argb = b.getInt(13), bg = b.getInt(17);
            int flags = b.get(21) & 0xff;
            int runs = b.getShort(22) & 0xffff;
            int style = 0, rgb = 0;
            int textLen = 0;
            String text = "";
            if (runs >= 1 && used >= 35) {
                style = b.get(24) & 0xff;
                rgb = b.getInt(25);
                textLen = b.getShort(33) & 0xffff;
                if (textLen > 0 && 35 + textLen <= b.capacity()) {
                    byte[] tb = new byte[textLen];
                    for (int i = 0; i < textLen; i++) tb[i] = b.get(35 + i);
                    text = new String(tb, StandardCharsets.UTF_8);
                }
            }
            boolean ok = op == 10 && x == 5.0F && y == 6.0F && argb == 0xFFFFFFFF && bg == 0
                && (flags & 1) != 0 && runs >= 1 && style == 33 && rgb == 0x00FF5555
                && "Hi".equals(text);
            return (ok ? "ok=true " : "ok=false ")
                + "op=" + op + " runs=" + runs + " flags=" + flags + " style=" + style
                + String.format(java.util.Locale.ROOT, " rgb=%06X", rgb & 0xFFFFFF) + " text=" + text;
        } catch (Throwable t) {
            return "error: " + t;
        } finally {
            hudRenderActive = prev;
            DrawList.clear();
        }
    }

    /** Diagnostic query for the smoke test: a styled system chat message stored and rendered by ChatComponent. */
    public static String probeChatHistory() {
        boolean prev = hudRenderActive;
        try {
            if (mc == null || mc.gui == null) return "ok=false no-gui";
            ClientPacketListener conn = mc.getConnection();
            if (conn == null) return "ok=false no-connection";
            Component c = Component.literal("Hello").withStyle(
                Style.EMPTY.withColor(TextColor.fromRgb(0xFFAA00)).withBold(true));
            conn.handleSystemChat(new ClientboundSystemChatPacket(c, false));
            ChatComponent chat = mc.gui.getChat();
            if (chat == null) return "ok=false no-chat";
            int count = chat.horizon$messageCount();
            Component last = chat.horizon$lastMessage();
            boolean lastOk = last != null && "Hello".equals(last.getString());
            Style st = last != null ? last.getStyle() : null;
            boolean styleOk = st != null && Boolean.TRUE.equals(st.isBold())
                && st.getColor() != null && (st.getColor().getValue() & 0xFFFFFF) == 0xFFAA00;
            int used = 0;
            try {
                DrawList.clear();
                hudRenderActive = true;
                chat.render(new GuiGraphics(mc, null), 0, 0, 0, false);
                used = DrawList.BUF.duplicate().order(ByteOrder.LITTLE_ENDIAN).getInt(0);
            } finally {
                hudRenderActive = prev;
                DrawList.clear();
            }
            boolean drawn = used > 4;
            boolean ok = count >= 1 && lastOk && styleOk && drawn;
            return (ok ? "ok=true " : "ok=false ") + "count=" + count
                + " last=" + (last == null ? "-" : last.getString())
                + " drawn=" + drawn;
        } catch (Throwable t) {
            return "error: " + t;
        } finally {
            hudRenderActive = prev;
        }
    }

    /** Diagnostic query for the smoke test: the creative inventory search, tabs and visible item counts. */
    public static String probeCreativeSearch() {
        try {
            if (mc == null || !(mc.screen instanceof CreativeModeInventoryScreen cs)) return "ok=false no-creative";
            CreativeModeInventoryScreen.ItemPickerMenu menu = cs.getMenu();
            int all = cs.horizon$visibleCount();
            cs.horizon$setSearch("diamond");
            int diamond = cs.horizon$visibleCount();
            boolean diamondIds = true;
            if (menu != null && menu.items != null) {
                for (int i = 0; i < menu.items.size(); i++) {
                    ItemStack st = menu.items.get(i);
                    String id = st == null || st.isEmpty() ? "" : horizon$itemId(st.getItem());
                    if (!id.toLowerCase(java.util.Locale.ROOT).contains("diamond")) {
                        diamondIds = false;
                        break;
                    }
                }
            } else {
                diamondIds = false;
            }
            cs.horizon$setSearch("");
            cs.horizon$selectTab(1);
            int blocks = cs.horizon$visibleCount();
            cs.horizon$selectTab(0);
            int allAfter = cs.horizon$visibleCount();
            int tabs = cs.horizon$tabCount();
            boolean ok = all > 0 && diamond > 0 && diamondIds && blocks > 0 && allAfter == all && tabs >= 2;
            return (ok ? "ok=true " : "ok=false ")
                + "all=" + all + " diamond=" + diamond + " blocks=" + blocks + " tabs=" + tabs;
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: Tweakeroo's feature toggles through reflection (free camera,
     * fly speed preset, chat timestamp, placement restriction). Restores every toggle it changes.
     */
    public static String probeTweakerooFeatures() {
        boolean freecam = false;
        boolean fly = false;
        boolean chat = false;
        boolean placement = false;
        boolean tweakeroo = false;
        String flySpeed = "-";
        try {
            Object freeCamToggle = null;
            Class<?> cameraClass = null;
            try {
                Class<?> ft = Class.forName("fi.dy.masa.tweakeroo.config.FeatureToggle");
                tweakeroo = true;
                freeCamToggle = horizon$field(ft, "TWEAK_FREE_CAMERA");
                if (freeCamToggle != null) horizon$invoke(freeCamToggle, "setBooleanValue", Boolean.TRUE);
                try { cameraClass = Class.forName("fi.dy.masa.tweakeroo.util.CameraEntity"); }
                catch (Throwable ignored) { cameraClass = null; }
                if (cameraClass != null) horizon$invoke(cameraClass, "setCameraState", Boolean.TRUE);
                if (mc != null) {
                    Entity cam = mc.getCameraEntity();
                    freecam = cam != null && cam != mc.player;
                }
            } catch (Throwable ignored) {
                // leave freecam false
            } finally {
                try {
                    if (cameraClass != null) horizon$invoke(cameraClass, "setCameraState", Boolean.FALSE);
                } catch (Throwable ignored) {}
                try {
                    if (freeCamToggle != null) horizon$invoke(freeCamToggle, "setBooleanValue", Boolean.FALSE);
                } catch (Throwable ignored) {}
                try {
                    if (mc != null && mc.player != null && mc.getCameraEntity() != mc.player) mc.setCameraEntity(mc.player);
                } catch (Throwable ignored) {}
            }

            try {
                Class<?> ft = Class.forName("fi.dy.masa.tweakeroo.config.FeatureToggle");
                tweakeroo = true;
                Object flyToggle = horizon$field(ft, "TWEAK_FLY_SPEED");
                if (flyToggle != null) horizon$invoke(flyToggle, "setBooleanValue", Boolean.TRUE);
                try {
                    Class<?> internal = Class.forName("fi.dy.masa.tweakeroo.config.Configs$Internal");
                    Object preset = horizon$field(internal, "FLY_SPEED_PRESET");
                    if (preset != null) horizon$invoke(preset, "setIntegerValue", Integer.valueOf(1));
                } catch (Throwable ignored) {}
                float speed = mc != null && mc.player != null ? mc.player.getAbilities().getFlyingSpeed() : 0.0F;
                fly = speed > 0.0F;
                flySpeed = String.format(java.util.Locale.ROOT, "%.3f", speed);
                if (flyToggle != null) horizon$invoke(flyToggle, "setBooleanValue", Boolean.FALSE);
            } catch (Throwable ignored) {}

            try {
                Class<?> ft = Class.forName("fi.dy.masa.tweakeroo.config.FeatureToggle");
                tweakeroo = true;
                Object chatToggle = horizon$field(ft, "TWEAK_CHAT_TIMESTAMP");
                if (chatToggle != null) horizon$invoke(chatToggle, "setBooleanValue", Boolean.TRUE);
                boolean added = false;
                try {
                    ClientPacketListener conn = mc == null ? null : mc.getConnection();
                    if (conn != null) {
                        conn.handleSystemChat(new ClientboundSystemChatPacket(Component.literal("ts"), false));
                        ChatComponent component = mc.gui != null ? mc.gui.getChat() : null;
                        Component last = component != null ? component.horizon$lastMessage() : null;
                        added = last != null && last.getString() != null;
                    }
                } catch (Throwable ignored) {}
                chat = chatToggle != null && added;
                if (chatToggle != null) horizon$invoke(chatToggle, "setBooleanValue", Boolean.FALSE);
            } catch (Throwable ignored) {}

            try {
                Class<?> ft = Class.forName("fi.dy.masa.tweakeroo.config.FeatureToggle");
                tweakeroo = true;
                Object placementToggle = horizon$field(ft, "TWEAK_PLACEMENT_RESTRICTION");
                if (placementToggle != null) {
                    horizon$invoke(placementToggle, "setBooleanValue", Boolean.TRUE);
                    horizon$invoke(placementToggle, "setBooleanValue", Boolean.FALSE);
                    placement = true;
                }
            } catch (Throwable ignored) {}

            boolean ok = tweakeroo && freecam && fly && chat && placement;
            return (ok ? "ok=true " : "ok=false ")
                + "freecam=" + freecam + " fly=" + fly + " flySpeed=" + flySpeed
                + " chat=" + chat + " placement=" + placement + " tweakeroo=" + tweakeroo;
        } catch (Throwable t) {
            return "ok=false freecam=" + freecam + " fly=" + fly + " flySpeed=" + flySpeed
                + " chat=" + chat + " placement=" + placement + " tweakeroo=" + tweakeroo
                + " error=" + t;
        }
    }

    /**
     * Diagnostic query for the smoke test: ItemScroller's config toggles and data storage singletons
     * through reflection. Per-step failures leave that step's flag false.
     */
    public static String probeItemScrollerFeatures() {
        boolean itemScroller = false;
        Object storage = null;
        Object villagerData = null;
        try {
            try {
                Class<?> toggles = Class.forName("fi.dy.masa.itemscroller.config.Configs$Toggles");
                itemScroller = true;
                Object craftingToggle = horizon$field(toggles, "CRAFTING_FEATURES");
                if (craftingToggle != null) horizon$invoke(craftingToggle, "setBooleanValue", Boolean.TRUE);
                Object villagerToggle = horizon$field(toggles, "VILLAGER_TRADE_FEATURES");
                if (villagerToggle != null) horizon$invoke(villagerToggle, "setBooleanValue", Boolean.TRUE);
            } catch (Throwable ignored) {}
            try {
                Class<?> rs = Class.forName("fi.dy.masa.itemscroller.recipes.RecipeStorage");
                itemScroller = true;
                storage = horizon$invoke(rs, "getInstance");
            } catch (Throwable ignored) {}
            try {
                Class<?> vds = Class.forName("fi.dy.masa.itemscroller.villager.VillagerDataStorage");
                itemScroller = true;
                villagerData = horizon$invoke(vds, "getInstance");
                if (villagerData != null) {
                    try { horizon$invoke(villagerData, "toggleFavorite", Integer.valueOf(0)); }
                    catch (Throwable ignored) {}
                }
            } catch (Throwable ignored) {}
            boolean ok = itemScroller && storage != null && villagerData != null;
            return (ok ? "ok=true " : "ok=false ")
                + "recipeStorage=" + (storage != null) + " villagerStorage=" + (villagerData != null);
        } catch (Throwable t) {
            return "error: " + t;
        }
    }

    // ---- phase 5 helper probe wrappers ----

    /** Diagnostic query: Mixin target class loader state (HorizonMixinTargetsProbe). */
    public static String probeMixinTargets() {
        try { return HorizonMixinTargetsProbe.probeMixinTargets(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: entity selectors and NBT path parsing (HorizonSelectorProbe). */
    public static String probeSelectorsAndNbtPath() {
        try { return HorizonSelectorProbe.probeSelectorsAndNbtPath(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: entity variant, owner and leash facade wiring (HorizonVariantProbe). */
    public static String probeEntityVariants() {
        try { return HorizonVariantProbe.probeEntityVariants(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: variant entity class factory (HorizonVariantProbe). */
    public static String probeVariantFactory() {
        try { return HorizonVariantProbe.probeVariantFactory(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: renderer class loading (HorizonRendererProbe). */
    public static String probeRenderersLoad() {
        try { return HorizonRendererProbe.probeRenderersLoad(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: entity and block entity renderer dispatch (HorizonRendererProbe). */
    public static String probeEntityRenderers() {
        try { return HorizonRendererProbe.probeEntityRenderers(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: Litematica synthetic schematic ghost render (HorizonGhostProbe). */
    public static String probeGhostRender() {
        try { return HorizonGhostProbe.probeGhostRender(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: Tweakeroo behavioral feature hooks (HorizonFeatureProbe). */
    public static String probeTweakerooBehavioral() {
        try { return HorizonFeatureProbe.probeTweakerooBehavioral(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: ItemScroller behavioral feature hooks (HorizonFeatureProbe). */
    public static String probeItemScrollerBehavioral() {
        try { return HorizonFeatureProbe.probeItemScrollerBehavioral(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: Tweakeroo/ItemScroller class and method reachability (HorizonFeatureProbe). */
    public static String probeFeatureClasses() {
        try { return HorizonFeatureProbe.probeFeatureClasses(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: fed block model light/AO metadata (HorizonModelColorsProbe). */
    public static String probeModelLightAo() {
        try { return HorizonModelColorsProbe.probeModelLightAo(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: vanilla biome zoom algorithm (HorizonModelColorsProbe). */
    public static String probeBiomeZoom() {
        try { return HorizonModelColorsProbe.probeBiomeZoom(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: biome blend radius colour averaging (HorizonModelColorsProbe). */
    public static String probeBiomeBlend() {
        try { return HorizonModelColorsProbe.probeBiomeBlend(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: special block/liquid render paths (HorizonModelColorsProbe). */
    public static String probeSpecialLiquid() {
        try { return HorizonModelColorsProbe.probeSpecialLiquid(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: recipe book fidelity helpers (HorizonRecipeProbe). */
    public static String probeRecipeBookFidelity() {
        try { return HorizonRecipeProbe.probeRecipeBookFidelity(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: recipe book seen-recipe outbox op (HorizonRecipeProbe). */
    public static String probeRecipeBookSeen() {
        try { return HorizonRecipeProbe.probeRecipeBookSeen(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: creative tab model (HorizonCreativeProbe). */
    public static String probeCreativeTabs() {
        try { return HorizonCreativeProbe.probeCreativeTabs(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: creative tab registry (HorizonCreativeProbe). */
    public static String probeCreativeTabRegistry() {
        try { return HorizonCreativeProbe.probeCreativeTabRegistry(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: creative op-tab extra items hook (HorizonCreativeProbe). */
    public static String probeCreativeExtraItems() {
        try { return HorizonCreativeProbe.probeCreativeExtraItems(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: the fed creative tabs and operator-permission gating (Bridge.setCreativeTabs). */
    public static String probeCreativeFeed() {
        try {
            if (mc == null) return "ok=false no-minecraft";
            boolean fed = HorizonCreativeTabs.isFed();
            int tabs = CreativeModeTabs.allTabs().size();
            CreativeModeTab opTab = CreativeModeTabs.horizon$tabsById().get("minecraft:op_blocks");
            boolean saved = HorizonCreativeTabs.horizon$hasPermissions();
            HorizonCreativeTabs.setPermissions(false);
            boolean opHidden = opTab != null && !CreativeModeTabs.tabs().contains(opTab)
                && !opTab.hasAnyItems();
            HorizonCreativeTabs.setPermissions(true);
            boolean opVisible = opTab != null && CreativeModeTabs.tabs().contains(opTab)
                && opTab.hasAnyItems();
            HorizonCreativeTabs.setPermissions(saved);
            boolean ok = fed && tabs == 14 && opHidden && opVisible;
            return (ok ? "ok=true" : "ok=false")
                + " fed=" + fed + " tabs=" + tabs + " opHidden=" + opHidden
                + " opVisible=" + opVisible + " perms=" + saved;
        } catch (Throwable t) {
            return "ok=false error=" + t;
        }
    }

    /** Diagnostic query: chat screen input and history hooks (HorizonChatProbe). */
    public static String probeChatScreen() {
        try { return HorizonChatProbe.probeChatScreen(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: chat screen mixin-facing members (HorizonChatProbe). */
    public static String probeChatScreenHooks() {
        try { return HorizonChatProbe.probeChatScreenHooks(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: helper chat history/tag/icon probe (HorizonChatProbe). */
    public static String probeChatHistoryHelper() {
        try { return HorizonChatProbe.probeChatHistory(); } catch (Throwable t) { return "ok=false error=" + t; }
    }

    /** Diagnostic query: version 8 snapshot entity variant/owner/leash fields (HorizonVariantProbe). */
    public static String probeSnapshotVariants() {
        try { return HorizonVariantProbe.probeSnapshotVariants(); } catch (Throwable t) { return "ok=false error=" + t; }
    }
}
