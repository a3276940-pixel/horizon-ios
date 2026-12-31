package net.minecraft.world.inventory;

/** FACADE RecipeBookMenu (hierarchy only). */
public abstract class RecipeBookMenu extends AbstractContainerMenu {
    public RecipeBookMenu(MenuType<?> type, int id) { super(type, id); }
    public RecipeBookType getRecipeBookType() { return RecipeBookType.CRAFTING; }
}
