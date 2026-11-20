package net.minecraft.client;

import com.mojang.blaze3d.platform.Window;
import dev.horizon.facade.FixedDeltaTracker;
import java.io.File;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.Gui;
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
import net.minecraft.util.thread.ReentrantBlockableEventLoop;
import net.minecraft.world.entity.Entity;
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
    private Thread gameThread;
    public ClientLevel level;
    public LocalPlayer player;
    public MultiPlayerGameMode gameMode;
    public Screen screen;
    public HitResult hitResult;
    public Entity crosshairPickEntity;
    private Entity cameraEntity;
    public int horizonFps = 60;

    public Minecraft(GameConfig config) {
        super("Client");
        instance = this;
        this.gameThread = Thread.currentThread();
        this.gameDirectory = net.fabricmc.loader.api.FabricLoader.getInstance().getGameDir().toFile();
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
        this.runAllTasks();
        if (this.screen != null) this.screen.tick();
        this.gui.tick(false);
    }

    /** World joined / dimension changed. Mods inject at HEAD / RETURN. */
    public void setLevel(ClientLevel level, ReceivingLevelScreen.Reason reason) {
        this.level = level;
    }
    public void disconnect(Screen next, boolean keepResourcePacks) { this.clearClientLevel(next); }
    public void clearClientLevel(Screen next) {
        this.level = null; this.player = null; this.gameMode = null; this.cameraEntity = null;
    }
    public void setScreen(Screen s) {
        this.screen = s;
        if (s != null) s.init(this, this.window.getGuiScaledWidth(), this.window.getGuiScaledHeight());
    }
    public boolean startAttack() { return false; }
    public void startUseItem() {}

    public Window getWindow() { return this.window; }
    public com.mojang.blaze3d.pipeline.RenderTarget getMainRenderTarget() { return this.mainRenderTarget; }
    public DebugScreenOverlay getDebugOverlay() { return this.gui.getDebugOverlay(); }
    public DeltaTracker getDeltaTracker() { return this.horizonDelta; }
    public FixedDeltaTracker horizonDeltaTracker() { return this.horizonDelta; }
    public int getFps() { return this.horizonFps; }
    public Overlay getOverlay() { return null; }
    public Entity getCameraEntity() { return this.cameraEntity != null ? this.cameraEntity : this.player; }
    public void setCameraEntity(Entity e) { this.cameraEntity = e; }
    public ClientPacketListener getConnection() { return this.player == null ? null : this.player.connection; }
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
