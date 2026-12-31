package net.minecraft.client.gui.screens.inventory;

import java.util.Collection;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.world.effect.MobEffectInstance;

/**
 * FACADE EffectsInInventory: draws the player's active effects beside an inventory screen. Vanilla constructs
 * one per InventoryScreen/CreativeModeInventoryScreen and calls render(); render() calls the mixin target
 * renderEffects(GuiGraphics,int,int) (method_2477 in intermediary names), which ItemScroller and Tweakeroo
 * cancel while their recipe view/effect display is active.
 */
public class EffectsInInventory {
    private final AbstractContainerScreen<?> screen;
    private final Minecraft minecraft;

    public EffectsInInventory(AbstractContainerScreen<?> screen) {
        this.screen = screen;
        this.minecraft = Minecraft.getInstance();
    }

    public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        if (this.canSeeEffects()) {
            this.renderEffects(g, mouseX, mouseY);
        }
    }

    public boolean canSeeEffects() {
        if (this.minecraft == null || this.minecraft.player == null) return false;
        Collection<MobEffectInstance> effects = this.minecraft.player.getActiveEffects();
        return effects != null && !effects.isEmpty();
    }

    public void renderEffects(GuiGraphics g, int mouseX, int mouseY) {
        if (g == null || this.screen == null || this.minecraft == null || this.minecraft.player == null) return;
        Collection<MobEffectInstance> effects = this.minecraft.player.getActiveEffects();
        if (effects == null || effects.isEmpty()) return;
        int x = this.screen.leftPos + this.screen.imageWidth + 6;
        int y = this.screen.topPos;
        int index = 0;
        for (MobEffectInstance effect : effects) {
            if (effect == null) continue;
            int top = y + index * 20;
            g.fill(x, top, x + 24, top + 18, 0x80303030);
            g.fill(x + 1, top + 1, x + 23, top + 17, 0x80A0A0A0);
            index++;
            if (index >= 8) break;
        }
    }
}
