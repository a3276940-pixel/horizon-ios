package net.minecraft.client;

import com.mojang.blaze3d.platform.Window;
import dev.horizon.facade.FixedDeltaTracker;
import java.io.File;
import net.minecraft.client.color.block.BlockColors;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.Gui;
import net.minecraft.client.gui.GuiSpriteManager;
import net.minecraft.client.gui.components.DebugScreenOverlay;
import net.minecraft.client.gui.screens.Overlay;
import net.minecraft.client.gui.screens.ReceivingLevelScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.main.GameConfig;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.renderer.GameRenderer;
import net.minecraft.client.renderer.ItemInHandRenderer;
import net.minecraft.client.renderer.LevelRenderer;
import net.minecraft.client.renderer.RenderBuffers;
import net.minecraft.client.renderer.block.BlockRenderDispatcher;
import net.minecraft.client.renderer.blockentity.BlockEntityRenderDispatcher;
import net.minecraft.client.renderer.debug.DebugRenderer;
import net.minecraft.client.renderer.entity.EntityRenderDispatcher;
import net.minecraft.client.renderer.texture.TextureManager;
import net.minecraft.client.resources.model.ModelManager;
import net.minecraft.core.BlockPos;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.thread.ReentrantBlockableEventLoop;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.EntityHitResult;
import net.minecraft.world.phys.HitResult;

/**
 * FACADE Minecraft. Horizon constructs it once and then calls the hook methods (tick, setLevel, disconnect...)
 * at the moments vanilla would. Mixins from the mods are applied to this class by the real Mixin.
 */
public class Minecraft extends ReentrantBlockableEventLoop<Runnable> {
    static Minecraft instance;
    /** not a compile-time constant on purpose: malilib injects at the GETSTATIC of this field */
    public static final boolean ON_OSX = Boolean.getBoolean("horizon.onOsx");
    public final File gameDirectory;
    public final Options options;
    public final Gui gui;
    public final Font font;
    public final MouseHandler mouseHandler;
    public final KeyboardHandler keyboardHandler;
    private final Window window;
    private final FixedDeltaTracker horizonDelta = new FixedDeltaTracker();
    private final com.mojang.blaze3d.pipeline.RenderTarget mainRenderTarget = new com.mojang.blaze3d.pipeline.RenderTarget("main", true);
    private final RenderBuffers renderBuffers;
    private final BlockColors blockColors;
    private final ModelManager modelManager;
    private final TextureManager textureManager;
    private final GuiSpriteManager guiSprites;
    /** Cached per-atlas sprite lookups (vanilla's getTextureAtlas returns a Function bound to the atlas). */
    private final java.util.Map<ResourceLocation, java.util.function.Function<ResourceLocation, net.minecraft.client.renderer.texture.TextureAtlasSprite>> textureAtlasLookups = new java.util.concurrent.ConcurrentHashMap<>();
    private final BlockRenderDispatcher blockRenderer;
    private final EntityRenderDispatcher entityRenderDispatcher;
    private final BlockEntityRenderDispatcher blockEntityRenderDispatcher;
    public final LevelRenderer levelRenderer;
    public final GameRenderer gameRenderer;
    public final DebugRenderer debugRenderer;
    private Thread gameThread;
    public ClientLevel level;
    public LocalPlayer player;
    public MultiPlayerGameMode gameMode;
    public Screen screen;
    public HitResult hitResult;
    public Entity crosshairPickEntity;
    private Entity cameraEntity;
    /** Lazy in-memory command history (TweakerMore's commandHistoryLimit mixin targets CommandHistory). */
    private CommandHistory commandHistory;
    /** Lazy play-phase chat listener (ClientPacketListener.handleSystemChat calls handleSystemMessage). */
    private net.minecraft.client.multiplayer.chat.ChatListener chatListener;
    public int horizonFps = 60;
    /** Tweakeroo's smart-cull toggle; read by MixinLevelRenderer/EntityRenderDispatcher. */
    public boolean smartCull = true;
    /** Vanilla's use-item cooldown and attack miss time; Tweakeroo's MinecraftClientMixin shadows both. */
    private int rightClickDelay;
    protected int missTime;

    public Minecraft(GameConfig config) {
        super("Client");
        instance = this;
        this.gameThread = Thread.currentThread();
        this.gameDirectory = net.fabricmc.loader.api.FabricLoader.getInstance().getGameDir().toFile();
        this.renderBuffers = new RenderBuffers(4);
        this.blockColors = new BlockColors();
        this.modelManager = new ModelManager();
        this.textureManager = new TextureManager();
        this.guiSprites = new GuiSpriteManager();
        this.blockRenderer = new BlockRenderDispatcher();
        this.entityRenderDispatcher = new EntityRenderDispatcher();
        this.blockEntityRenderDispatcher = new BlockEntityRenderDispatcher();
        this.levelRenderer = new LevelRenderer(this, this.entityRenderDispatcher, this.blockEntityRenderDispatcher, this.renderBuffers);
        this.gameRenderer = new GameRenderer(this, new ItemInHandRenderer(this, this.entityRenderDispatcher, null, null), null, this.renderBuffers);
        this.debugRenderer = new DebugRenderer(this);
        // what Fabric's EntrypointPatch inserts into the vanilla constructor: run the "main" + "client" entrypoints
        net.fabricmc.loader.impl.game.minecraft.Hooks.startClient(this.gameDirectory, this);
        this.options = new Options(this, this.gameDirectory);
        // vanilla initializes the pipeline registry during startup (shader manager); mods inject at its <clinit> TAIL
        net.minecraft.client.renderer.RenderPipelines.getStaticPipelines();
        this.window = new Window(null, null, null, null, null);
        this.font = new Font(null, false);
        this.mouseHandler = new MouseHandler(this);
        this.keyboardHandler = new KeyboardHandler(this);
        this.gui = new Gui(this);
    }

    public static Minecraft getInstance() { return instance; }
    /** Horizon boots the host on its own thread, then calls the hooks from the game thread. */
    public void horizon$setGameThread(Thread t) { this.gameThread = t; }

    /** Client tick hook (20 Hz). Mods inject at HEAD / RETURN. */
    public void tick() {
        this.runTick(false);
    }

    /**
     * Vanilla's client game-loop frame. Horizon calls tick() from Bridge.tick(); the facade has no separate
     * render frame, so the light tick work plus the mods' game-loop and keybind hooks live here (Tweakeroo
     * injects at RETURN of runTick and HEAD of handleKeybinds, TweakerMore at GameRenderer.render).
     */
    public void runTick(boolean render) {
        if (this.rightClickDelay > 0) --this.rightClickDelay;
        this.runAllTasks();
        if (this.screen != null) this.screen.tick();
        if (this.screen == null) {
            this.handleKeybinds();
            if (this.missTime > 0) --this.missTime;
        }
        if (this.gameRenderer != null) {
            this.gameRenderer.tick();
            this.gameRenderer.render(this.horizonDelta, this.screen != null);
        }
        if (this.levelRenderer != null) this.levelRenderer.tick();
        this.gui.tick(false);
    }

    /**
     * Vanilla's in-game key handling: the attack/use clicks Tweakeroo's hold tweaks feed through KeyMapping
     * and its onProcessKeybindsPre HEAD injection. Hotbar / perspective keys stay Horizon's own.
     */
    public void handleKeybinds() {
        if (this.screen != null || this.player == null || this.options == null) return;
        while (this.options.keyAttack.consumeClick()) {
            this.startAttack();
        }
        while (this.options.keyUse.consumeClick()) {
            this.startUseItem();
        }
        if (this.options.keyUse.isDown() && this.rightClickDelay == 0 && this.gameMode != null) {
            this.startUseItem();
        }
        while (this.options.keyPickItem.consumeClick()) {
            this.pickBlock();
        }
    }

    /** Vanilla pick-block: TweakerMore's clientEntityTargetingSelectAll mixin wraps the hitResult read. */
    public void pickBlock() {
        HitResult hitResult = this.hitResult;
        if (hitResult == null || hitResult.getType() == HitResult.Type.MISS) return;
        boolean controlDown = Screen.hasControlDown();
        if (this.gameMode == null) return;
        if (hitResult instanceof BlockHitResult blockHit) {
            this.gameMode.handlePickItemFromBlock(blockHit.getBlockPos(), controlDown);
        } else if (hitResult instanceof EntityHitResult entityHit) {
            this.gameMode.handlePickItemFromEntity(entityHit.getEntity(), controlDown);
        }
    }

    /** Vanilla's in-game attack click: Tweakeroo's MinecraftClientMixin injects around attack/startDestroyBlock/swing. */
    public boolean startAttack() {
        if (this.missTime > 0) return false;
        if (this.hitResult == null) {
            if (this.gameMode != null && this.gameMode.hasMissTime()) this.missTime = 10;
            return false;
        }
        if (this.player == null || this.gameMode == null || this.level == null) return false;
        boolean flag = false;
        HitResult.Type type = this.hitResult.getType();
        if (type == HitResult.Type.ENTITY) {
            EntityHitResult entityHit = (EntityHitResult) this.hitResult;
            Entity entity = entityHit.getEntity();
            if (entity != null) {
                this.gameMode.attack(this.player, entity);
            }
        } else if (type == HitResult.Type.BLOCK) {
            BlockHitResult blockHit = (BlockHitResult) this.hitResult;
            BlockPos pos = blockHit.getBlockPos();
            if (!this.level.getBlockState(pos).isAir()) {
                this.gameMode.startDestroyBlock(pos, blockHit.getDirection());
                if (this.level.getBlockState(pos).isAir()) flag = true;
            }
        } else if (type == HitResult.Type.MISS) {
            if (this.gameMode.hasMissTime()) this.missTime = 10;
        }
        this.player.swing(InteractionHand.MAIN_HAND);
        return flag;
    }

    /** Vanilla's in-game use click: Tweakeroo's MinecraftClientMixin redirects the useItemOn call. */
    public void startUseItem() {
        if (this.player == null || this.gameMode == null || this.hitResult == null) return;
        this.rightClickDelay = 4;
        for (InteractionHand hand : InteractionHand.values()) {
            ItemStack stack = this.player.getItemInHand(hand);
            if (stack == null) continue;
            if (this.hitResult.getType() == HitResult.Type.ENTITY) {
                EntityHitResult entityHit = (EntityHitResult) this.hitResult;
                Entity entity = entityHit.getEntity();
                if (entity != null) {
                    InteractionResult result = this.gameMode.interactAt(this.player, entity, entityHit, hand);
                    if (result == null) result = InteractionResult.PASS;
                    if (!result.consumesAction()) {
                        result = this.gameMode.interact(this.player, entity, hand);
                    }
                    if (result instanceof InteractionResult.Success success) {
                        if (success.swingSource() == InteractionResult.SwingSource.CLIENT) {
                            this.player.swing(hand);
                        }
                        return;
                    }
                }
            } else if (this.hitResult.getType() == HitResult.Type.BLOCK) {
                BlockHitResult blockHit = (BlockHitResult) this.hitResult;
                int count = stack.getCount();
                InteractionResult result = this.gameMode.useItemOn(this.player, hand, blockHit);
                if (result instanceof InteractionResult.Success success) {
                    if (success.swingSource() == InteractionResult.SwingSource.CLIENT) {
                        this.player.swing(hand);
                        if (!stack.isEmpty() && (stack.getCount() != count || this.player.hasInfiniteMaterials())) {
                            if (this.gameRenderer != null && this.gameRenderer.itemInHandRenderer != null) {
                                this.gameRenderer.itemInHandRenderer.itemUsed(hand);
                            }
                        }
                    }
                    return;
                }
                if (result instanceof InteractionResult.Fail) return;
            }
            if (!stack.isEmpty()) {
                InteractionResult result = this.gameMode.useItem(this.player, hand);
                if (result instanceof InteractionResult.Success success) {
                    if (success.swingSource() == InteractionResult.SwingSource.CLIENT) {
                        this.player.swing(hand);
                    }
                    if (this.gameRenderer != null && this.gameRenderer.itemInHandRenderer != null) {
                        this.gameRenderer.itemInHandRenderer.itemUsed(hand);
                    }
                    return;
                }
            }
        }
    }

    /** Tweakeroo/TweakerMore's multiplayer toggle mixin targets this. */
    public boolean allowsMultiplayer() { return true; }

    /** World joined / dimension changed. Mods inject at HEAD / RETURN. */
    public void setLevel(ClientLevel level, ReceivingLevelScreen.Reason reason) {
        this.level = level;
        if (this.levelRenderer != null) this.levelRenderer.setLevel(level);
    }
    public void disconnect(Screen next, boolean keepResourcePacks) { this.clearClientLevel(next); }
    public void clearClientLevel(Screen next) {
        if (this.gui != null) this.gui.onDisconnected();
        this.level = null; this.player = null; this.gameMode = null; this.cameraEntity = null;
        if (this.levelRenderer != null) this.levelRenderer.setLevel(null);
    }
    public void setScreen(Screen s) {
        this.screen = s;
        if (s != null) s.init(this, this.window.getGuiScaledWidth(), this.window.getGuiScaledHeight());
    }

    public Window getWindow() { return this.window; }

    /** MacliLib's MixinMinecraftClient injects at the GameProfileCache.setUsesAuthentication call. */
    public void doWorldLoad(net.minecraft.world.level.storage.LevelStorageSource.LevelStorageAccess levelStorageAccess,
                            net.minecraft.server.packs.repository.PackRepository packRepository,
                            net.minecraft.server.WorldStem worldStem, boolean newWorld) {
        net.minecraft.server.players.GameProfileCache.setUsesAuthentication(false);
    }

    /** Resource reload failure handler: the mods wrap the two list clears here (TweakerMore). */
    public void clearResourcePacksOnError(Throwable failure, net.minecraft.network.chat.Component message, GameLoadCookie cookie) {
        java.util.List<String> selected = new java.util.ArrayList<>();
        java.util.List<String> pending = new java.util.ArrayList<>();
        selected.clear();
        pending.clear();
    }

    public static final class GameLoadCookie {}
    public com.mojang.blaze3d.pipeline.RenderTarget getMainRenderTarget() { return this.mainRenderTarget; }
    public RenderBuffers renderBuffers() { return this.renderBuffers; }
    public TextureManager getTextureManager() { return this.textureManager; }
    public BlockRenderDispatcher getBlockRenderer() { return this.blockRenderer; }
    public BlockColors getBlockColors() { return this.blockColors; }
    public ModelManager getModelManager() { return this.modelManager; }
    public ModelManager getBakedModelManager() { return this.modelManager; }
    public GuiSpriteManager getGuiSprites() { return this.guiSprites; }
    /**
     * Vanilla's per-atlas sprite lookup: a cached Function resolving sprite ids to facade sprites.
     * MaLiLib's RenderUtils calls {@code mc.getTextureAtlas(atlas).apply(sprite)} before blitSprite.
     */
    public java.util.function.Function<ResourceLocation, net.minecraft.client.renderer.texture.TextureAtlasSprite> getTextureAtlas(ResourceLocation atlasLocation) {
        ResourceLocation key = atlasLocation != null ? atlasLocation : net.minecraft.client.renderer.texture.TextureAtlas.LOCATION_BLOCKS;
        java.util.function.Function<ResourceLocation, net.minecraft.client.renderer.texture.TextureAtlasSprite> cached = this.textureAtlasLookups.get(key);
        if (cached != null) return cached;
        net.minecraft.client.renderer.texture.TextureAtlas atlas = this.modelManager != null ? this.modelManager.getAtlas(key) : null;
        if (atlas == null) atlas = new net.minecraft.client.renderer.texture.TextureAtlas(key);
        final net.minecraft.client.renderer.texture.TextureAtlas lookupAtlas = atlas;
        java.util.function.Function<ResourceLocation, net.minecraft.client.renderer.texture.TextureAtlasSprite> fn = lookupAtlas::getSprite;
        java.util.function.Function<ResourceLocation, net.minecraft.client.renderer.texture.TextureAtlasSprite> previous = this.textureAtlasLookups.putIfAbsent(key, fn);
        return previous != null ? previous : fn;
    }
    public EntityRenderDispatcher getEntityRenderDispatcher() { return this.entityRenderDispatcher; }
    public BlockEntityRenderDispatcher getBlockEntityRenderDispatcher() { return this.blockEntityRenderDispatcher; }
    public DebugScreenOverlay getDebugOverlay() { return this.gui.getDebugOverlay(); }
    public DeltaTracker getDeltaTracker() { return this.horizonDelta; }
    public FixedDeltaTracker horizonDeltaTracker() { return this.horizonDelta; }
    public int getFps() { return this.horizonFps; }
    public Overlay getOverlay() { return null; }
    public Entity getCameraEntity() { return this.cameraEntity != null ? this.cameraEntity : this.player; }
    public void setCameraEntity(Entity e) { this.cameraEntity = e; }
    public ClientPacketListener getConnection() { return this.player == null ? null : this.player.connection; }
    public CommandHistory commandHistory() {
        if (this.commandHistory == null) this.commandHistory = new CommandHistory();
        return this.commandHistory;
    }
    public net.minecraft.client.multiplayer.chat.ChatListener getChatListener() {
        if (this.chatListener == null) this.chatListener = new net.minecraft.client.multiplayer.chat.ChatListener(this);
        return this.chatListener;
    }
    public boolean isSingleplayer() { return this.hasSingleplayerServer(); }
    public ServerData getCurrentServer() { return null; }
    public boolean isLocalServer() { return false; }
    public boolean hasSingleplayerServer() { return false; }
    public net.minecraft.client.server.IntegratedServer getSingleplayerServer() { return null; }
    public boolean isEnforceUnicode() { return false; }

    // BlockableEventLoop plumbing: mod code may call mc.execute(...)
    @Override public Runnable wrapRunnable(Runnable r) { return r; }
    @Override protected boolean shouldRun(Runnable r) { return true; }
    @Override protected Thread getRunningThread() { return this.gameThread; }
}
