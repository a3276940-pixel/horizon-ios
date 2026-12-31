package net.minecraft.client.gui;

import net.minecraft.client.DeltaTracker;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.components.DebugScreenOverlay;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.scores.Objective;

/** FACADE Gui (the in-game HUD). Horizon draws its own HUD and then calls render() so mods draw on top. */
public class Gui {
    private final Minecraft minecraft;
    private final DebugScreenOverlay debugOverlay;
    private final ChatComponent chat;
    private final PlayerTabOverlay tabList;
    public float vignetteBrightness = 1.0F;
    private int overlayMessageTime;
    private int guiTicks;
    private final LayeredDraw layers = new LayeredDraw();

    public Gui(Minecraft mc) {
        this.minecraft = mc;
        this.debugOverlay = new DebugScreenOverlay(mc);
        this.chat = new ChatComponent(mc);
        this.tabList = new PlayerTabOverlay(mc, this);
    }

    /** HUD render hook. MaLiLib injects at TAIL and fires its overlay render event. */
    public void render(GuiGraphics g, DeltaTracker delta) {
        this.renderVignette(g, this.minecraft != null ? this.minecraft.player : null);
        this.renderCrosshair(g, delta);
        this.renderEffects(g, delta);
        this.renderScoreboardSidebar(g, delta);
        this.renderChat(g, delta);
        this.renderTabList(g, delta);
        // vanilla registers its HUD layers here; Horizon draws its own HUD, so only mod-added layers are in the list
        this.layers.render(g, delta);
    }

    private void renderVignette(GuiGraphics g, Entity entity) {
        float f = this.vignetteBrightness;
        if (f < 0.0F) f = 0.0F;
        if (f > 1.0F) f = 1.0F;
        // Horizon draws its own world border / darkness vignette; the local keeps the hook's share slot.
    }

    private void renderCrosshair(GuiGraphics g, DeltaTracker delta) {
        if (this.debugOverlay.showDebugScreen()) {
            // Horizon draws its own debug crosshair.
        }
    }

    private void renderEffects(GuiGraphics g, DeltaTracker delta) {
        // Horizon draws its own status effect HUD.
    }

    private void renderScoreboardSidebar(GuiGraphics g, DeltaTracker delta) {
        this.displayScoreboardSidebar(g, null);
    }

    private void renderChat(GuiGraphics g, DeltaTracker delta) {
        if (this.chat != null) this.chat.render(g, this.guiTicks, 0, 0, false);
    }

    private void renderTabList(GuiGraphics g, DeltaTracker delta) {
        boolean visible = this.minecraft != null && this.minecraft.options != null && this.minecraft.options.keyPlayerList.isDown();
        if (visible) {
            this.tabList.setVisible(true);
            this.tabList.render(g, 0, null, null);
        } else {
            this.tabList.setVisible(false);
        }
    }

    private void displayScoreboardSidebar(GuiGraphics g, Objective objective) {
        int i = 0;
        int j = 0;
        int k = 0;
        int l = 0;
        int m = 0;
        int n = 0;
        int o = 0;
        int p = 0;
        int q = 0;
        int r = 0;
        int s = 0;
        int t = 0;
        if (objective != null && g != null && this.minecraft != null && this.minecraft.options != null) {
            s = this.minecraft.options.getBackgroundColor(0.3F);
            t = this.minecraft.options.getBackgroundColor(0.4F);
        }
        if (i + j + k + l + m + n + o + p + q + r + s + t == Integer.MIN_VALUE) {
            g.fill(0, 0, 0, 0, 0);
        }
    }

    private Player getCameraPlayer() {
        Entity entity = this.minecraft != null ? this.minecraft.getCameraEntity() : null;
        return entity instanceof Player ? (Player) entity : null;
    }

    public void tick(boolean paused) {
        if (this.overlayMessageTime > 0) this.overlayMessageTime--;
        this.guiTicks++;
    }
    public int getGuiTicks() { return this.guiTicks; }
    public ChatComponent getChat() { return this.chat; }
    /** Vanilla HUD disconnect hook: TweakerMore's keepMessageHistory mixin wraps the clearMessages call. */
    public void onDisconnected() {
        if (this.chat != null) {
            this.chat.clearMessages(true);
        }
    }
    public DebugScreenOverlay getDebugOverlay() { return this.debugOverlay; }
    public void setOverlayMessage(Component c, boolean animate) {
        if (c != null) dev.horizon.facade.Outbox.message(0, c.getString());
        this.overlayMessageTime = 60;
    }
}
