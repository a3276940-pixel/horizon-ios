package net.minecraft.client.gui.screens.inventory;

import java.util.List;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.ClickType;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;

/**
 * FACADE AbstractContainerScreen: layout + slot hit-testing + the slotClicked path into MultiPlayerGameMode,
 * plus minimal slot/item rendering so the screen classes draw a usable panel. All mixin target members
 * (leftPos/topPos/imageWidth/imageHeight/hoveredSlot/menu, getHoveredSlot, slotClicked,
 * getTooltipFromContainerItem, render, isHovering, mouseClicked) are preserved, and render() still calls
 * super.render() for Litematica's MixinHandledScreen.
 */
public abstract class AbstractContainerScreen<T extends AbstractContainerMenu> extends Screen {
    protected int imageWidth = 176, imageHeight = 166;
    protected final T menu;
    protected final Component playerInventoryTitle;
    protected Slot hoveredSlot;
    protected int leftPos, topPos;

    public AbstractContainerScreen(T menu, Inventory inv, Component title) {
        super(title);
        this.menu = menu;
        this.playerInventoryTitle = inv == null ? Component.empty() : Component.translatable("container.inventory");
    }

    @Override protected void init() {
        this.leftPos = (this.width - this.imageWidth) / 2;
        this.topPos = (this.height - this.imageHeight) / 2;
    }

    public T getMenu() { return this.menu; }

    @Override public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        // Litematica's MixinHandledScreen injects at this super.render() call (INVOKE Screen.render).
        super.render(g, mouseX, mouseY, partialTick);
        if (g == null) return;
        this.hoveredSlot = this.getHoveredSlot(mouseX, mouseY);
        this.renderSlots(g);
        this.renderLabels(g, mouseX, mouseY);
        if (this.menu != null && this.minecraft != null && this.minecraft.player != null) {
            ItemStack carried = this.menu.getCarried();
            if (carried != null && !carried.isEmpty()) {
                this.renderFloatingItem(g, carried, mouseX - 8, mouseY - 8, null);
            }
        }
        this.renderTooltip(g, mouseX, mouseY);
    }

    /** Draws every active slot's background and item; subclasses can extend this. */
    protected void renderSlots(GuiGraphics g) {
        if (g == null || this.menu == null) return;
        for (Slot slot : this.menu.slots) {
            if (slot == null || !slot.isActive()) continue;
            int x = this.leftPos + slot.x;
            int y = this.topPos + slot.y;
            g.fill(x, y, x + 16, y + 16, 0xFF8B8B8B);
            g.fill(x + 1, y + 1, x + 15, y + 15, 0xFF373737);
            ItemStack stack = slot.getItem();
            if (stack != null && !stack.isEmpty()) {
                g.renderItem(stack, x, y);
                if (this.font != null) g.renderItemDecorations(this.font, stack, x, y, null);
            }
        }
        if (this.hoveredSlot != null && this.hoveredSlot.isActive()) {
            int x = this.leftPos + this.hoveredSlot.x;
            int y = this.topPos + this.hoveredSlot.y;
            g.fill(x, y, x + 16, y + 16, 0x80FFFFFF);
        }
    }

    /** Vanilla draws the screen title and inventory label here; facade screens override where needed. */
    protected void renderLabels(GuiGraphics g, int mouseX, int mouseY) {
        if (g == null || this.font == null) return;
        if (this.title != null) {
            g.drawString(this.font, this.title, this.leftPos + 8, this.topPos + 6, 0x404040, false);
        }
        if (this.playerInventoryTitle != null) {
            g.drawString(this.font, this.playerInventoryTitle, this.leftPos + 8,
                this.topPos + this.imageHeight - 94, 0x404040, false);
        }
    }

    /** Subclasses draw their panel background (and models) here. */
    protected void renderBg(GuiGraphics g, float partialTick, int mouseX, int mouseY) {
    }

    protected void renderFloatingItem(GuiGraphics g, ItemStack stack, int x, int y, String text) {
        if (g == null || stack == null || stack.isEmpty()) return;
        g.renderItem(stack, x, y);
        if (this.font != null) g.renderItemDecorations(this.font, stack, x, y, text);
    }

    protected void renderTooltip(GuiGraphics g, int x, int y) {
        Slot slot = this.hoveredSlot;
        if (slot != null && slot.hasItem()) {
            ItemStack stack = slot.getItem();
            if (stack != null && !stack.isEmpty()) {
                List<Component> lines = this.getTooltipFromContainerItem(stack);
                if (lines != null && !lines.isEmpty() && g != null && this.font != null) {
                    g.renderTooltip(this.font, lines, x, y);
                }
            }
        }
    }

    protected List<Component> getTooltipFromContainerItem(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return List.of();
        return List.of(stack.getHoverName());
    }

    public Slot getHoveredSlot(double x, double y) {
        if (this.menu == null) return null;
        for (Slot s : this.menu.slots) {
            if (s != null && s.isActive() && this.isHovering(s.x, s.y, 16, 16, x, y)) return s;
        }
        return null;
    }

    protected boolean isHovering(int x, int y, int w, int h, double mx, double my) {
        mx -= this.leftPos; my -= this.topPos;
        return mx >= x - 1 && mx < x + w + 1 && my >= y - 1 && my < y + h + 1;
    }

    protected void slotClicked(Slot slot, int slotId, int button, ClickType type) {
        if (slot != null) slotId = slot.index;
        if (this.minecraft == null || this.minecraft.gameMode == null || this.menu == null) return;
        this.minecraft.gameMode.handleInventoryMouseClick(this.menu.containerId, slotId, button, type, this.minecraft.player);
    }

    /** Horizon's own screen does the vanilla click; the facade only lets the mods see the event. */
    @Override public boolean mouseClicked(double x, double y, int button) { return false; }

    /** Horizon: screen placement of this container screen (used to draw ghost recipe items on top of slots). */
    public int horizon$leftPos() { return this.leftPos; }
    public int horizon$topPos() { return this.topPos; }
}
