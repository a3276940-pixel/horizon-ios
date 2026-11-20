package net.minecraft.client.gui.screens.inventory;

import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.ClickType;
import net.minecraft.world.inventory.Slot;

/** FACADE AbstractContainerScreen: layout + slot hit-testing + the slotClicked path into MultiPlayerGameMode. */
public abstract class AbstractContainerScreen<T extends AbstractContainerMenu> extends Screen {
    protected int imageWidth = 176, imageHeight = 166;
    protected final T menu;
    protected final Component playerInventoryTitle;
    protected Slot hoveredSlot;
    protected int leftPos, topPos;

    public AbstractContainerScreen(T menu, Inventory inv, Component title) {
        super(title);
        this.menu = menu;
        this.playerInventoryTitle = inv == null ? Component.empty() : Component.literal("Inventory");
    }
    @Override protected void init() {
        this.leftPos = (this.width - this.imageWidth) / 2;
        this.topPos = (this.height - this.imageHeight) / 2;
    }
    public T getMenu() { return this.menu; }

    @Override public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        this.hoveredSlot = this.getHoveredSlot(mouseX, mouseY);
        this.renderTooltip(g, mouseX, mouseY);
    }
    protected void renderTooltip(GuiGraphics g, int x, int y) {}

    public Slot getHoveredSlot(double x, double y) {
        for (Slot s : this.menu.slots) if (s.isActive() && this.isHovering(s.x, s.y, 16, 16, x, y)) return s;
        return null;
    }
    protected boolean isHovering(int x, int y, int w, int h, double mx, double my) {
        mx -= this.leftPos; my -= this.topPos;
        return mx >= x - 1 && mx < x + w + 1 && my >= y - 1 && my < y + h + 1;
    }
    protected void slotClicked(Slot slot, int slotId, int button, ClickType type) {
        if (slot != null) slotId = slot.index;
        this.minecraft.gameMode.handleInventoryMouseClick(this.menu.containerId, slotId, button, type, this.minecraft.player);
    }
    /** Horizon's own screen does the vanilla click; the facade only lets the mods see the event. */
    @Override public boolean mouseClicked(double x, double y, int button) { return false; }
}
