package net.minecraft.client.gui.screens.inventory;

import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.recipebook.CraftingRecipeBookComponent;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.InventoryMenu;

/** FACADE InventoryScreen. Horizon opens it when its own inventory UI opens. */
public class InventoryScreen extends AbstractRecipeBookScreen<InventoryMenu> {
    protected EffectsInInventory effects;

    public InventoryScreen(Player player) {
        super(player.inventoryMenu, new CraftingRecipeBookComponent(player.inventoryMenu), player.getInventory(),
            Component.translatable("container.crafting"));
        this.effects = new EffectsInInventory(this);
    }

    @Override public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) {
        this.renderBg(g, partialTick, mouseX, mouseY);
        super.render(g, mouseX, mouseY, partialTick);
        if (this.effects != null) {
            this.effects.render(g, mouseX, mouseY, partialTick);
        }
    }

    public void renderBg(GuiGraphics g, float partialTick, int mouseX, int mouseY) {
        if (g != null) {
            g.fill(this.leftPos, this.topPos, this.leftPos + this.imageWidth, this.topPos + this.imageHeight, 0xFFC6C6C6);
            g.renderOutline(this.leftPos, this.topPos, this.imageWidth, this.imageHeight, 0xFF373737);
        }
        if (this.minecraft != null && this.minecraft.player != null) {
            // TweakerMore's disableInventoryScreenPlayerModelRendering wraps this call (INVOKE).
            renderEntityInInventoryFollowsMouse(g, this.leftPos + 26, this.topPos + 8, this.leftPos + 75, this.topPos + 78,
                30, 0.0625F, mouseX, mouseY, this.minecraft.player);
        }
    }

    /** Horizon draws the player model in its own inventory UI; the facade keeps the vanilla call site. */
    public static void renderEntityInInventoryFollowsMouse(GuiGraphics g, int x1, int y1, int x2, int y2, int size,
                                                           float yOffset, float mouseX, float mouseY, LivingEntity entity) {
    }
}
