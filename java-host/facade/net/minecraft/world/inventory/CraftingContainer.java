package net.minecraft.world.inventory;

import java.util.List;
import net.minecraft.world.Container;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.CraftingInput;

/** FACADE CraftingContainer: vanilla's crafting grid interface (implemented by the facade grid container). */
public interface CraftingContainer extends Container {
    int getWidth();

    int getHeight();

    List<ItemStack> getItems();

    default CraftingInput asCraftInput() {
        return CraftingInput.of(this.getWidth(), this.getHeight(), this.getItems());
    }
}
