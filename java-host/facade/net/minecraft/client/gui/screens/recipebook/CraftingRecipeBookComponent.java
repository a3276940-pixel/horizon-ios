package net.minecraft.client.gui.screens.recipebook;

import net.minecraft.world.inventory.AbstractCraftingMenu;
import net.minecraft.world.inventory.Slot;

/**
 * FACADE CraftingRecipeBookComponent: the crafting recipe book (vanilla class_9933). ItemScroller's
 * MixinAbstractCraftingRecipeBookWidget is an empty marker mixin on this class, so the facade provides the
 * constructor used by InventoryScreen/CraftingScreen and the crafting classification hook.
 */
public class CraftingRecipeBookComponent extends RecipeBookComponent<AbstractCraftingMenu> {
    public CraftingRecipeBookComponent(AbstractCraftingMenu menu) {
        super(menu, java.util.List.of());
    }

    public CraftingRecipeBookComponent() {
        super(null, java.util.List.of());
    }

    @Override
    protected boolean isCraftingSlot(Slot slot) {
        return slot != null;
    }
}
