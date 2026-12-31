package net.minecraft.client.multiplayer;

import com.mojang.authlib.GameProfile;
import dev.horizon.facade.Outbox;
import java.util.Collection;
import java.util.Collections;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.UUID;
import net.minecraft.client.DebugQueryHandler;
import net.minecraft.client.GuiMessageTag;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.inventory.AbstractRecipeBookScreen;
import net.minecraft.client.gui.screens.inventory.CreativeModeInventoryScreen;
import net.minecraft.client.gui.screens.recipebook.RecipeBookComponent;
import net.minecraft.client.multiplayer.chat.ChatListener;
import net.minecraft.core.BlockPos;
import net.minecraft.network.Connection;
import net.minecraft.network.ConnectionProtocol;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MessageSignature;
import net.minecraft.network.protocol.PacketUtils;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload;
import net.minecraft.network.protocol.game.ClientboundAwardStatsPacket;
import net.minecraft.network.protocol.game.ClientboundBlockUpdatePacket;
import net.minecraft.network.protocol.game.ClientboundCommandsPacket;
import net.minecraft.network.protocol.game.ClientboundContainerClosePacket;
import net.minecraft.network.protocol.game.ClientboundContainerSetContentPacket;
import net.minecraft.network.protocol.game.ClientboundContainerSetDataPacket;
import net.minecraft.network.protocol.game.ClientboundContainerSetSlotPacket;
import net.minecraft.network.protocol.game.ClientboundEntityEventPacket;
import net.minecraft.network.protocol.game.ClientboundForgetLevelChunkPacket;
import net.minecraft.network.protocol.game.ClientboundLevelChunkWithLightPacket;
import net.minecraft.network.protocol.game.ClientboundLoginPacket;
import net.minecraft.network.protocol.game.ClientboundMerchantOffersPacket;
import net.minecraft.network.protocol.game.ClientboundOpenScreenPacket;
import net.minecraft.network.protocol.game.ClientboundPlaceGhostRecipePacket;
import net.minecraft.network.protocol.game.ClientboundPlayerCombatKillPacket;
import net.minecraft.network.protocol.game.ClientboundPlayerInfoRemovePacket;
import net.minecraft.network.protocol.game.ClientboundPlayerInfoUpdatePacket;
import net.minecraft.network.protocol.game.ClientboundRecipeBookSettingsPacket;
import net.minecraft.network.protocol.game.ClientboundRespawnPacket;
import net.minecraft.network.protocol.game.ClientboundSectionBlocksUpdatePacket;
import net.minecraft.network.protocol.game.ClientboundSetChunkCacheCenterPacket;
import net.minecraft.network.protocol.game.ClientboundSetChunkCacheRadiusPacket;
import net.minecraft.network.protocol.game.ClientboundSetCursorItemPacket;
import net.minecraft.network.protocol.game.ClientboundSetDefaultSpawnPositionPacket;
import net.minecraft.network.protocol.game.ClientboundSetHealthPacket;
import net.minecraft.network.protocol.game.ClientboundSetPlayerInventoryPacket;
import net.minecraft.network.protocol.game.ClientboundSetTimePacket;
import net.minecraft.network.protocol.game.ClientboundSystemChatPacket;
import net.minecraft.network.protocol.game.ClientboundTabListPacket;
import net.minecraft.network.protocol.game.ClientboundTagQueryPacket;
import net.minecraft.resources.ResourceKey;
import net.minecraft.stats.RecipeBookSettings;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.MerchantMenu;
import net.minecraft.world.inventory.RecipeBookMenu;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;

/**
 * FACADE ClientPacketListener: play-phase handler hooks. Horizon drives packets from the host and mods
 * inject into the handlers below at the same call sites as vanilla.
 */
public class ClientPacketListener extends ClientCommonPacketListenerImpl {
    private GameProfile horizonProfile;
    private ClientLevel level;
    private int serverChunkRadius;
    private int serverSimulationDistance;
    private DebugQueryHandler debugQueryHandler;
    private boolean closed;

    private final Map<UUID, PlayerInfo> playerInfoMap = new HashMap<>();
    private final Set<PlayerInfo> listedPlayers = new LinkedHashSet<>();
    private RecipeBookSettings horizon$bookSettings = new RecipeBookSettings();
    private ClientboundPlaceGhostRecipePacket horizon$lastGhostRecipe;
    private Component horizon$tabHeader;
    private Component horizon$tabFooter;
    private long horizon$gameTime;
    private BlockPos horizon$spawnPos;

    public ClientPacketListener(Minecraft mc, Connection connection, CommonListenerCookie cookie) {
        super(mc, connection, cookie);
        this.horizonProfile = new GameProfile(dev.horizon.host.Bridge.playerUuid, dev.horizon.host.Bridge.playerName);
    }

    public GameProfile horizonProfile() { return this.horizonProfile; }
    public GameProfile getLocalGameProfile() { return this.horizonProfile; }
    public Connection getConnection() { return this.connection; }
    public ClientLevel getLevel() { return this.level; }
    /** Vanilla's command-suggestion provider; facade callers do not use suggestions yet. */
    public ClientSuggestionProvider getSuggestionsProvider() {
        return null;
    }
    public FeatureFlagSet enabledFeatures() { return null; }

    public DebugQueryHandler getDebugQueryHandler() {
        if (this.debugQueryHandler == null) this.debugQueryHandler = new DebugQueryHandler(this);
        return this.debugQueryHandler;
    }

    /** Horizon's joinWorld sets the player name/UUID on the (possibly configuration-created) play listener. */
    public void horizon$setProfile(String name, String uuid) {
        java.util.UUID id = dev.horizon.host.Bridge.playerUuid;
        if (uuid != null) {
            try { id = java.util.UUID.fromString(uuid); } catch (IllegalArgumentException ignored) {}
        }
        if (id == null) id = java.util.UUID.nameUUIDFromBytes("OfflinePlayer:Player".getBytes());
        this.horizonProfile = new GameProfile(id, name != null ? name : dev.horizon.host.Bridge.playerName);
    }
    @Override public ConnectionProtocol protocol() { return ConnectionProtocol.PLAY; }

    /** Fabric's ClientPlayConnectionEvents.JOIN and Carpet's gameJoined inject here. */
    public void handleLogin(ClientboundLoginPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (this.minecraft == null || packet == null) return;
        this.serverChunkRadius = packet.chunkRadius();
        this.serverSimulationDistance = packet.simulationDistance();
        if (this.minecraft.gameMode == null) {
            this.minecraft.gameMode = new MultiPlayerGameMode(this.minecraft, this);
        }
        ClientLevel newWorld = this.minecraft.level != null ? this.minecraft.level
            : new ClientLevel(this, null, Level.OVERWORLD, null, packet.chunkRadius(), packet.simulationDistance(), null, false, 0L, 63);
        this.level = newWorld;
        this.minecraft.setLevel(this.level, null);
        if (this.minecraft.player != null && this.minecraft.player.getRecipeBook() != null && this.horizon$bookSettings != null) {
            this.minecraft.player.getRecipeBook().setBookSettings(this.horizon$bookSettings.copy());
        }
        if (this.debugQueryHandler == null) this.debugQueryHandler = new DebugQueryHandler(this);
    }

    /** Player list updates (tab list): creates/updates PlayerInfo entries and the listed set. */
    public void handlePlayerInfoUpdate(ClientboundPlayerInfoUpdatePacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (packet == null || packet.entries() == null) return;
        for (ClientboundPlayerInfoUpdatePacket.Entry entry : packet.entries()) {
            if (entry == null) continue;
            UUID uuid = entry.profileId();
            GameProfile profile = entry.profile();
            if (uuid == null && profile != null) uuid = profile.getId();
            if (uuid == null) continue;
            PlayerInfo info = this.playerInfoMap.get(uuid);
            GameProfile existingProfile = info != null ? info.getProfile() : null;
            if (profile == null) profile = existingProfile != null ? existingProfile : new GameProfile(uuid, uuid.toString());
            if (info == null) {
                info = new PlayerInfo(profile, false);
                this.playerInfoMap.put(uuid, info);
            } else if (existingProfile == null
                    || !Objects.equals(existingProfile.getId(), profile.getId())
                    || !Objects.equals(existingProfile.getName(), profile.getName())) {
                PlayerInfo replacement = new PlayerInfo(profile, false);
                this.playerInfoMap.put(uuid, replacement);
                if (this.listedPlayers.remove(info)) this.listedPlayers.add(replacement);
                info = replacement;
            }
            if (entry.gameMode() != null) info.setGameMode(entry.gameMode());
            info.setLatency(entry.latency());
            info.setTabListDisplayName(entry.displayName());
            info.setShowHat(entry.showHat());
            info.setTabListOrder(entry.listOrder());
            info.setListed(entry.listed());
            if (entry.listed()) this.listedPlayers.add(info);
            else this.listedPlayers.remove(info);
        }
    }

    public void handlePlayerInfoRemove(ClientboundPlayerInfoRemovePacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (packet == null || packet.profileIds() == null) return;
        for (UUID id : packet.profileIds()) {
            if (id == null) continue;
            PlayerInfo removed = this.playerInfoMap.remove(id);
            if (removed != null) this.listedPlayers.remove(removed);
            else this.listedPlayers.removeIf(p -> p != null && p.getProfile() != null && id.equals(p.getProfile().getId()));
        }
    }

    public PlayerInfo getPlayerInfo(UUID uuid) {
        return uuid == null ? null : this.playerInfoMap.get(uuid);
    }

    public PlayerInfo getPlayerInfo(String name) {
        if (name == null) return null;
        for (PlayerInfo info : this.playerInfoMap.values()) {
            if (info != null && info.getProfile() != null && name.equals(info.getProfile().getName())) return info;
        }
        return null;
    }

    public Collection<PlayerInfo> getOnlinePlayers() {
        return Collections.unmodifiableCollection(this.playerInfoMap.values());
    }

    public Collection<PlayerInfo> getListedOnlinePlayers() {
        return Collections.unmodifiableCollection(this.listedPlayers);
    }

    /** Horizon probe helpers: raw player-list views. */
    public Map<UUID, PlayerInfo> horizon$playerInfoMap() {
        return Collections.unmodifiableMap(this.playerInfoMap);
    }

    public Set<PlayerInfo> horizon$listedPlayers() {
        return Collections.unmodifiableSet(this.listedPlayers);
    }

    public void handleRecipeBookSettings(ClientboundRecipeBookSettingsPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (packet == null) return;
        RecipeBookSettings settings = packet.bookSettings();
        this.horizon$bookSettings = settings != null ? settings.copy() : new RecipeBookSettings();
        if (this.minecraft != null && this.minecraft.player != null && this.minecraft.player.getRecipeBook() != null) {
            this.minecraft.player.getRecipeBook().setBookSettings(this.horizon$bookSettings.copy());
        }
        if (this.minecraft != null && this.minecraft.screen instanceof AbstractRecipeBookScreen<?> screen) {
            RecipeBookComponent<?> component = screen.horizon$recipeBookComponent();
            if (component != null && component.getMenu() != null) {
                component.setVisible(this.horizon$bookSettings.isOpen(component.getMenu().getRecipeBookType()));
            }
        }
    }

    /** MiniHUD's MixinClientPlayNetworkHandler injects at RETURN of the four handlers below. */
    public void handleTabListCustomisation(ClientboundTabListPacket packet) {
        if (packet == null) return;
        this.horizon$tabHeader = packet.header();
        this.horizon$tabFooter = packet.footer();
    }
    public void handleSetTime(ClientboundSetTimePacket packet) {
        if (packet == null) return;
        this.horizon$gameTime = packet.gameTime();
        if (this.minecraft != null && this.minecraft.level != null) {
            this.minecraft.level.setTimeFromServer(packet.gameTime(), packet.dayTime(), packet.tickDayTime());
        }
    }
    public void handleSetSpawn(ClientboundSetDefaultSpawnPositionPacket packet) {
        if (packet == null) return;
        this.horizon$spawnPos = packet.getPos();
        if (this.minecraft != null && this.minecraft.level != null && packet.getPos() != null) {
            this.minecraft.level.horizonSpawn = packet.getPos();
        }
    }
    /** Litematica's MixinClientPlayNetworkHandler injects at the ChatListener.handleSystemMessage call. */
    public void handleSystemChat(ClientboundSystemChatPacket packet) {
        if (packet == null || this.minecraft == null || this.minecraft.gui == null) return;
        Component content = packet.content();
        ChatListener listener = this.minecraft.getChatListener();
        if (listener != null) {
            listener.handleSystemMessage(content, packet.overlay());
        } else if (packet.overlay()) {
            this.minecraft.gui.setOverlayMessage(content, false);
        } else if (this.minecraft.gui.getChat() != null) {
            this.minecraft.gui.getChat().addMessage(content);
        }
    }

    /** Player chat line with its signature and optional chat-reporting tag (vanilla ChatListener target). */
    public void handlePlayerChat(Component content, MessageSignature signature, GuiMessageTag tag) {
        if (content == null || this.minecraft == null || this.minecraft.gui == null) return;
        ChatListener listener = this.minecraft.getChatListener();
        if (listener != null) {
            listener.handlePlayerChatMessage(content, signature, tag);
        } else if (this.minecraft.gui.getChat() != null) {
            this.minecraft.gui.getChat().addMessage(content, signature, tag);
        }
    }

    public RecipeBookSettings horizon$bookSettings() { return this.horizon$bookSettings; }
    public ClientboundPlaceGhostRecipePacket horizon$lastGhostRecipe() { return this.horizon$lastGhostRecipe; }
    public Component horizon$tabHeader() { return this.horizon$tabHeader; }
    public Component horizon$tabFooter() { return this.horizon$tabFooter; }
    public long horizon$gameTime() { return this.horizon$gameTime; }
    public BlockPos horizon$spawnPos() { return this.horizon$spawnPos; }

    public void handleAwardStats(ClientboundAwardStatsPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
    }

    public void handleOpenScreen(ClientboundOpenScreenPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
    }

    public void handleCommands(ClientboundCommandsPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
    }

    public void handleSetHealth(ClientboundSetHealthPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
    }

    public void handleBlockUpdate(ClientboundBlockUpdatePacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
    }

    public void handleLevelChunkWithLight(ClientboundLevelChunkWithLightPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
    }

    public void handleChunkBlocksUpdate(ClientboundSectionBlocksUpdatePacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
    }

    public void handleForgetLevelChunk(ClientboundForgetLevelChunkPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
    }

    public void handleSetChunkCacheRadius(ClientboundSetChunkCacheRadiusPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (packet != null) this.serverChunkRadius = packet.getRadius();
    }

    public void handleSetChunkCacheCenter(ClientboundSetChunkCacheCenterPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
    }

    public void handlePlaceRecipe(ClientboundPlaceGhostRecipePacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (packet == null) return;
        this.horizon$lastGhostRecipe = packet;
        if (this.minecraft == null || this.minecraft.player == null) return;
        AbstractContainerMenu menu = this.minecraft.player.containerMenu;
        if (menu instanceof RecipeBookMenu && packet.containerId() == menu.containerId) {
            if (this.minecraft.screen instanceof AbstractRecipeBookScreen<?> screen) {
                RecipeBookComponent<?> component = screen.horizon$recipeBookComponent();
                if (component != null) component.fillGhostRecipe(packet.recipeDisplay());
            } else if (this.minecraft.screen != null) {
                try {
                    java.lang.reflect.Method getter = this.minecraft.screen.getClass().getMethod("horizon$recipeBookComponent");
                    Object value = getter.invoke(this.minecraft.screen);
                    if (value instanceof RecipeBookComponent<?> component) component.fillGhostRecipe(packet.recipeDisplay());
                } catch (Throwable ignored) {
                    // not a recipe-book screen
                }
            }
        }
    }

    public void handleContainerSetSlot(ClientboundContainerSetSlotPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (this.minecraft == null || this.minecraft.player == null || packet == null) return;
        Player player = this.minecraft.player;
        int containerId = packet.getContainerId();
        int slot = packet.getSlot();
        ItemStack stack = packet.getItem() != null ? packet.getItem() : ItemStack.EMPTY;
        boolean creativeScreen = this.minecraft.screen instanceof CreativeModeInventoryScreen;
        if (containerId == 0) {
            player.inventoryMenu.setItem(slot, packet.getStateId(), stack);
            this.horizon$popHotbarSlot(player, slot);
        } else if (player.containerMenu != null && containerId == player.containerMenu.containerId) {
            if (!creativeScreen || player.containerMenu != player.inventoryMenu) {
                player.containerMenu.setItem(slot, packet.getStateId(), stack);
            }
        }
    }

    /** Hotbar pickup animation for a player-inventory slot update (slots 36..44 in InventoryMenu). */
    private void horizon$popHotbarSlot(Player player, int slot) {
        if (player == null || slot < 36 || slot > 44) return;
        try {
            Inventory inventory = player.getInventory();
            if (inventory == null) return;
            java.lang.reflect.Method setPopTime = inventory.getClass().getMethod("setPopTime", int.class);
            setPopTime.invoke(inventory, Integer.valueOf(5));
        } catch (Throwable ignored) {
            // the facade Inventory has no popTime animation field
        }
    }

    public void handleContainerContent(ClientboundContainerSetContentPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (this.minecraft == null || this.minecraft.player == null || packet == null) return;
        Player player = this.minecraft.player;
        List<ItemStack> items = packet.items();
        ItemStack carried = packet.carriedItem() != null ? packet.carriedItem() : ItemStack.EMPTY;
        if (packet.containerId() == 0) {
            player.inventoryMenu.initializeContents(packet.stateId(), items, carried);
        } else if (player.containerMenu != null && packet.containerId() == player.containerMenu.containerId) {
            player.containerMenu.initializeContents(packet.stateId(), items, carried);
        }
    }

    public void handleSetCursorItem(ItemStack contents) {
        if (this.minecraft == null || this.minecraft.player == null) return;
        if (this.minecraft.screen instanceof CreativeModeInventoryScreen) return;
        AbstractContainerMenu menu = this.minecraft.player.containerMenu;
        if (menu != null) menu.setCarried(contents != null ? contents : ItemStack.EMPTY);
    }

    public void handleSetCursorItem(ClientboundSetCursorItemPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (packet != null) this.handleSetCursorItem(packet.contents());
    }

    public void handleSetPlayerInventory(int slot, ItemStack stack) {
        if (this.minecraft == null || this.minecraft.player == null) return;
        Inventory inventory = this.minecraft.player.getInventory();
        if (inventory == null) return;
        if (slot >= 0 && slot <= 40) {
            inventory.setItem(slot, stack != null ? stack : ItemStack.EMPTY);
        }
    }

    public void handleSetPlayerInventory(ClientboundSetPlayerInventoryPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (packet != null) this.handleSetPlayerInventory(packet.slot(), packet.contents());
    }

    public void handleContainerSetData(int containerId, int id, int value) {
        if (this.minecraft == null || this.minecraft.player == null) return;
        Player player = this.minecraft.player;
        if (player.containerMenu != null && containerId == player.containerMenu.containerId) {
            player.containerMenu.setData(id, value);
        }
        if (containerId == 0) player.inventoryMenu.setData(id, value);
    }

    public void handleContainerSetData(ClientboundContainerSetDataPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (packet != null) this.handleContainerSetData(packet.containerId(), packet.id(), packet.value());
    }

    public void handleContainerClose(int containerId) {
        if (this.minecraft == null || this.minecraft.player == null) return;
        Player player = this.minecraft.player;
        if (containerId != 0 && player.containerMenu != null && containerId == player.containerMenu.containerId) {
            player.containerMenu = player.inventoryMenu;
        }
    }

    public void handleContainerClose(ClientboundContainerClosePacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (packet != null) this.handleContainerClose(packet.containerId());
    }

    public void handleTagQueryPacket(ClientboundTagQueryPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (packet == null) return;
        if (this.getDebugQueryHandler().handleResponse(packet.getTransactionId(), packet.getTag())) {
        }
    }

    public void handleMerchantOffers(ClientboundMerchantOffersPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (this.minecraft == null || this.minecraft.player == null || packet == null) return;
        AbstractContainerMenu containerMenu = this.minecraft.player.containerMenu;
        if (containerMenu instanceof MerchantMenu menu && packet.getContainerId() == menu.containerId) {
            menu.setOffers(packet.getOffers());
            menu.setXp(packet.getVillagerXp());
            menu.setMerchantLevel(packet.getVillagerLevel());
            menu.setShowProgressBar(packet.showProgress());
            menu.setCanRestock(packet.canRestock());
        }
    }

    public void handlePlayerCombatKill(ClientboundPlayerCombatKillPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (this.minecraft != null) this.minecraft.setScreen(null);
    }

    public void handleEntityEvent(ClientboundEntityEventPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (packet == null || this.minecraft == null) return;
        if (packet.getEventId() == 35 && this.minecraft.player != null) {
            this.findTotem(this.minecraft.player);
        }
    }

    public void handleRespawn(ClientboundRespawnPacket packet) {
        PacketUtils.ensureRunningOnSameThread(packet, this, this.minecraft);
        if (this.minecraft == null || packet == null) return;
        ResourceKey<Level> dimension = this.level != null ? this.level.dimension() : Level.OVERWORLD;
        int chunkRadius = this.serverChunkRadius > 0 ? this.serverChunkRadius : 12;
        int simulationDistance = this.serverSimulationDistance > 0 ? this.serverSimulationDistance : 12;
        ClientLevel newWorld = new ClientLevel(this, null, dimension, null, chunkRadius, simulationDistance, null, false, 0L, 63);
        this.level = newWorld;
        if (this.minecraft.gameMode == null) {
            this.minecraft.gameMode = new MultiPlayerGameMode(this.minecraft, this);
        }
    }

    private ItemStack findTotem(Player player) {
        if (player == null) return ItemStack.EMPTY;
        Inventory inventory = player.getInventory();
        if (inventory == null) return ItemStack.EMPTY;
        for (int i = 0; i < inventory.getContainerSize(); i++) {
            ItemStack stack = inventory.getItem(i);
            if (stack == null || stack.isEmpty()) continue;
            Item item = stack.getItem();
            if (item != null && "minecraft:totem_of_undying".equals(item.horizonId)) return stack;
        }
        return ItemStack.EMPTY;
    }

    public void close() {
        this.closed = true;
        this.playerInfoMap.clear();
        this.listedPlayers.clear();
    }

    public void sendChat(String message) {
        Outbox.message(1, message == null ? "" : message);
    }

    public void sendCommand(String command) {
        Outbox.message(2, command == null ? "" : command);
    }

    @Override public void handleCustomPayload(CustomPacketPayload payload) { this.handleUnknownCustomPayload(payload); }
    private void handleUnknownCustomPayload(CustomPacketPayload payload) {}
}
