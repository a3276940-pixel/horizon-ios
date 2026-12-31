package net.minecraft.client.gui.components;

import net.minecraft.client.gui.GuiGraphics;

/** FACADE Renderable: widgets and screens that draw themselves through a GuiGraphics recorder. */
public interface Renderable {
    void render(GuiGraphics g, int mouseX, int mouseY, float partialTick);
}
