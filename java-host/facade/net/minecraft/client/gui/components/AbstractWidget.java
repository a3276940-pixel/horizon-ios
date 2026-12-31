package net.minecraft.client.gui.components;

import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.events.GuiEventListener;
import net.minecraft.network.chat.Component;

/**
 * FACADE AbstractWidget: the small base every vanilla-style widget shares (position, size, visibility, focus and
 * mouse-over tracking). MaLiLib's text fields extend EditBox which extends this; drawing goes to GuiGraphics.
 */
public abstract class AbstractWidget implements Renderable, GuiEventListener {
    protected int width;
    protected int height;
    private int x;
    private int y;
    private Component message;
    protected boolean isHovered;
    public boolean active = true;
    public boolean visible = true;
    protected float alpha = 1.0F;
    private boolean focused;
    private int tabOrderGroup;

    public AbstractWidget(int x, int y, int width, int height, Component message) {
        this.x = x;
        this.y = y;
        this.width = width;
        this.height = height;
        this.message = message;
    }

    public int getWidth() { return this.width; }
    public int getHeight() { return this.height; }
    public void setWidth(int width) { this.width = width; }
    public void setHeight(int height) { this.height = height; }
    public int getX() { return this.x; }
    public int getY() { return this.y; }
    public void setX(int x) { this.x = x; }
    public void setY(int y) { this.y = y; }
    public int getRight() { return this.getX() + this.getWidth(); }
    public int getBottom() { return this.getY() + this.getHeight(); }
    public void setSize(int width, int height) { this.width = width; this.height = height; }
    public void setPosition(int x, int y) { this.x = x; this.y = y; }
    public void setRectangle(int x, int y, int width, int height) { this.setPosition(x, y); this.setSize(width, height); }
    public Component getMessage() { return this.message; }
    public void setMessage(Component message) { this.message = message; }
    public boolean isVisible() { return this.visible; }
    public void setVisible(boolean visible) { this.visible = visible; }
    public boolean isActive() { return this.active; }
    public void setActive(boolean active) { this.active = active; }
    public boolean isHovered() { return this.isHovered; }
    public boolean isHoveredOrFocused() { return this.isHovered || this.focused; }
    public boolean isFocused() { return this.focused; }
    public void setFocused(boolean focused) { this.focused = focused; }
    public float getAlpha() { return this.alpha; }
    public void setAlpha(float alpha) { this.alpha = alpha; }
    public int getTabOrderGroup() { return this.tabOrderGroup; }
    public void setTabOrderGroup(int group) { this.tabOrderGroup = group; }

    public boolean isMouseOver(double mouseX, double mouseY) {
        return mouseX >= this.getX() && mouseX < this.getX() + this.getWidth()
            && mouseY >= this.getY() && mouseY < this.getY() + this.getHeight();
    }

    @Override
    public final void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        if (!this.visible) return;
        this.isHovered = this.isMouseOver(mouseX, mouseY);
        this.renderWidget(g, mouseX, mouseY, partialTick);
    }

    protected abstract void renderWidget(GuiGraphics g, int mouseX, int mouseY, float partialTick);

    public void onClick(double mouseX, double mouseY) {}
    public void onRelease(double mouseX, double mouseY) {}
    public void playDownSound(net.minecraft.client.sounds.SoundManager soundManager) {}

    protected boolean isValidClickButton(int button) { return button == 0; }

    @Override
    public boolean mouseClicked(double mouseX, double mouseY, int button) {
        if (!this.active || !this.visible) return false;
        if (this.isMouseOver(mouseX, mouseY) && this.isValidClickButton(button)) {
            this.onClick(mouseX, mouseY);
            return true;
        }
        return false;
    }

    @Override
    public boolean mouseReleased(double mouseX, double mouseY, int button) {
        this.onRelease(mouseX, mouseY);
        return false;
    }

    @Override
    public boolean mouseDragged(double mouseX, double mouseY, int button, double dragX, double dragY) {
        return false;
    }

    @Override
    public boolean mouseScrolled(double mouseX, double mouseY, double scrollX, double scrollY) {
        return false;
    }

    @Override
    public boolean keyPressed(int keyCode, int scanCode, int modifiers) { return false; }
    @Override
    public boolean keyReleased(int keyCode, int scanCode, int modifiers) { return false; }
    @Override
    public boolean charTyped(char codePoint, int modifiers) { return false; }
}
