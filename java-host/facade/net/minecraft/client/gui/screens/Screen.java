package net.minecraft.client.gui.screens;

import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.events.AbstractContainerEventHandler;
import net.minecraft.client.gui.components.events.GuiEventListener;
import net.minecraft.network.chat.Component;

/** FACADE Screen: Horizon shows its own screen UI; the facade screen is the object mods inspect and hook. */
public abstract class Screen extends AbstractContainerEventHandler {
    protected final Component title;
    protected Minecraft minecraft;
    protected Font font;
    public int width, height;

    protected Screen(Component title) { this.title = title; }

    public final void init(Minecraft mc, int w, int h) {
        this.minecraft = mc; this.font = mc.font; this.width = w; this.height = h;
        this.init();
    }
    protected void init() {}
    public void tick() {}
    public void afterMouseAction() {}
    public void renderWithTooltip(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        this.render(g, mouseX, mouseY, partialTick);
    }
    public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {}
    public void renderBackground(GuiGraphics g, int mouseX, int mouseY, float partialTick) {}
    public void onClose() { if (this.minecraft != null) this.minecraft.setScreen(null); }
    public boolean isPauseScreen() { return false; }
    public boolean shouldCloseOnEsc() { return true; }
    protected void renderBlurredBackground() {}
    protected void renderMenuBackground(GuiGraphics g) {}
    public void resize(Minecraft mc, int width, int height) {
        this.minecraft = mc; this.font = mc.font; this.width = width; this.height = height;
        this.init();
    }
    public void added() {}
    public void removed() {}
    public Component getTitle() { return this.title; }
    /** modifier state comes from Horizon input */
    public static boolean horizonShift, horizonCtrl, horizonAlt;
    public static boolean hasShiftDown() { return horizonShift; }
    public static boolean hasControlDown() { return horizonCtrl; }
    public static boolean hasAltDown() { return horizonAlt; }
    @Override public List<? extends GuiEventListener> children() { return List.of(); }
    @Override public boolean mouseScrolled(double x, double y, double dx, double dy) { return false; }
    @Override public boolean mouseClicked(double x, double y, int button) { return false; }
    @Override public boolean mouseReleased(double x, double y, int button) { return false; }
    @Override public boolean keyPressed(int key, int scancode, int mods) {
        if (key == 256 && this.shouldCloseOnEsc()) { this.onClose(); return true; }
        return false;
    }
    @Override public boolean keyReleased(int key, int scancode, int mods) { return false; }
    @Override public boolean charTyped(char c, int mods) { return false; }
}
