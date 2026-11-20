package net.minecraft.client.gui;

import net.minecraft.client.DeltaTracker;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.DebugScreenOverlay;
import net.minecraft.network.chat.Component;

/** FACADE Gui (the in-game HUD). Horizon draws its own HUD and then calls render() so mods draw on top. */
public class Gui {
    private final Minecraft minecraft;
    private final DebugScreenOverlay debugOverlay;
    private int overlayMessageTime;
    private final LayeredDraw layers = new LayeredDraw();

    public Gui(Minecraft mc) {
        this.minecraft = mc;
        this.debugOverlay = new DebugScreenOverlay(mc);
    }

    /** HUD render hook. MaLiLib injects at TAIL and fires its overlay render event. */
    public void render(GuiGraphics g, DeltaTracker delta) {
        // vanilla registers its HUD layers here; Horizon draws its own HUD, so only mod-added layers are in the list
        this.layers.render(g, delta);
    }
    public void tick(boolean paused) { if (this.overlayMessageTime > 0) this.overlayMessageTime--; }
    public DebugScreenOverlay getDebugOverlay() { return this.debugOverlay; }
    public void setOverlayMessage(Component c, boolean animate) {
        if (c != null) dev.horizon.facade.Outbox.message(0, c.getString());
        this.overlayMessageTime = 60;
    }
}
