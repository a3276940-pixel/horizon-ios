package net.minecraft.world.inventory;

import net.minecraft.core.NonNullList;
import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.RecipeHolder;

/** FACADE ResultContainer: the single-slot crafting output container. */
public class ResultContainer implements Container {
    private final NonNullList<ItemStack> itemStacks = NonNullList.withSize(1, ItemStack.EMPTY);
    private RecipeHolder<?> recipeUsed;

    public ResultContainer() {}

    @Override public int getContainerSize() { return 1; }

    @Override public boolean isEmpty() {
        ItemStack stack = this.itemStacks.get(0);
        return stack == null || stack.isEmpty();
    }

    @Override public ItemStack getItem(int slot) {
        if (slot < 0 || slot >= this.itemStacks.size()) return ItemStack.EMPTY;
        ItemStack stack = this.itemStacks.get(slot);
        return stack != null ? stack : ItemStack.EMPTY;
    }

    @Override public ItemStack removeItem(int slot, int amount) {
        if (slot < 0 || slot >= this.itemStacks.size()) return ItemStack.EMPTY;
        ItemStack stack = this.itemStacks.get(slot);
        if (stack == null || stack.isEmpty()) return ItemStack.EMPTY;
        this.itemStacks.set(slot, ItemStack.EMPTY);
        return stack;
    }

    @Override public ItemStack removeItemNoUpdate(int slot) {
        if (slot < 0 || slot >= this.itemStacks.size()) return ItemStack.EMPTY;
        ItemStack stack = this.itemStacks.get(slot);
        this.itemStacks.set(slot, ItemStack.EMPTY);
        return stack != null ? stack : ItemStack.EMPTY;
    }

    @Override public void setItem(int slot, ItemStack stack) {
        if (slot >= 0 && slot < this.itemStacks.size()) {
            this.itemStacks.set(slot, stack != null ? stack : ItemStack.EMPTY);
        }
    }

    @Override public void setChanged() {}

    @Override public boolean stillValid(Player player) { return true; }

    @Override public void clearContent() {
        for (int i = 0; i < this.itemStacks.size(); i++) this.itemStacks.set(i, ItemStack.EMPTY);
    }

    public void setRecipeUsed(RecipeHolder<?> recipe) {
        this.recipeUsed = recipe;
    }

    public RecipeHolder<?> getRecipeUsed() {
        return this.recipeUsed;
    }
}
