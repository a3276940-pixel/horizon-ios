package net.minecraft.client.gui.screens.inventory;

import net.minecraft.client.gui.screens.recipebook.RecipeBookComponent;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.inventory.RecipeBookMenu;

/** FACADE AbstractRecipeBookScreen (hierarchy only; the recipe book is Horizon's). */
public abstract class AbstractRecipeBookScreen<T extends RecipeBookMenu> extends AbstractContainerScreen<T> {
    public AbstractRecipeBookScreen(T menu, RecipeBookComponent<?> book, Inventory inv, Component title) { super(menu, inv, title); }
}
