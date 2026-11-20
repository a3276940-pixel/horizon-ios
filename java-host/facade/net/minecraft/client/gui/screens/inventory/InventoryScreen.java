package net.minecraft.client.gui.screens.inventory;

import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.InventoryMenu;

/** FACADE InventoryScreen. Horizon opens it when its own inventory UI opens. */
public class InventoryScreen extends AbstractRecipeBookScreen<InventoryMenu> {
    public InventoryScreen(Player player) {
        super(player.inventoryMenu, null, player.getInventory(), Component.translatable("container.crafting"));
    }
    @Override public void render(GuiGraphics g, int mouseX, int mouseY, float partialTick) { super.render(g, mouseX, mouseY, partialTick); }
}
