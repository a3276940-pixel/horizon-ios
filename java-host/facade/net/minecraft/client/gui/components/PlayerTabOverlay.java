package net.minecraft.client.gui.components;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.network.chat.Component;
import net.minecraft.world.scores.Objective;
import net.minecraft.world.scores.Scoreboard;

/**
 * FACADE PlayerTabOverlay: Horizon draws its own player list, so the facade keeps the fields and methods
 * the mods hook (Tweakeroo's always-on player list toggles visibility and renders it).
 */
public class PlayerTabOverlay {
    private final Minecraft minecraft;
    private final net.minecraft.client.gui.Gui gui;
    private boolean visible;

    public PlayerTabOverlay(Minecraft minecraft, net.minecraft.client.gui.Gui gui) {
        this.minecraft = minecraft;
        this.gui = gui;
    }

    public void setVisible(boolean visible) { this.visible = visible; }
    public void render(GuiGraphics g, int width, Scoreboard scoreboard, Objective objective) {}
    public void reset() { this.visible = false; }
}
