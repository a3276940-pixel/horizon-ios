package net.minecraft.client.gui.screens.inventory;

import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.recipebook.CraftingRecipeBookComponent;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.inventory.CraftingMenu;

/** FACADE CraftingScreen: the crafting table screen (3x3 grid + recipe book panel). */
public class CraftingScreen extends AbstractRecipeBookScreen<CraftingMenu> {
    public CraftingScreen(CraftingMenu menu, Inventory inv, Component title) {
        super(menu, new CraftingRecipeBookComponent(menu), inv, title);
    }

    public CraftingScreen(CraftingMenu menu, Inventory inv) {
        this(menu, inv, Component.translatable("container.crafting"));
    }

    @Override public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        this.renderBg(g, partialTick, mouseX, mouseY);
        super.render(g, mouseX, mouseY, partialTick);
    }

    @Override public void renderBg(GuiGraphics g, float partialTick, int mouseX, int mouseY) {
        if (g == null) return;
        g.fill(this.leftPos, this.topPos, this.leftPos + this.imageWidth, this.topPos + this.imageHeight, 0xFFC6C6C6);
        g.renderOutline(this.leftPos, this.topPos, this.imageWidth, this.imageHeight, 0xFF373737);
    }
}
