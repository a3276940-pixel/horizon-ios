package net.minecraft.world.item.crafting;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.world.item.ItemStack;

/**
 * FACADE CraftingInput: vanilla's snapshot of a crafting grid (width, height and the stacks in
 * row-major order). ItemScroller builds one from a CraftingContainer to look up recipes.
 */
public final class CraftingInput {
    public static final CraftingInput EMPTY = new CraftingInput(0, 0, List.of());
    private final int width;
    private final int height;
    private final List<ItemStack> items;

    public CraftingInput(int width, int height, List<ItemStack> items) {
        this.width = width;
        this.height = height;
        this.items = items == null ? List.of() : new ArrayList<>(items);
    }

    public static CraftingInput of(int width, int height, List<ItemStack> items) {
        return new CraftingInput(width, height, items);
    }

    public int width() { return this.width; }
    public int height() { return this.height; }
    public List<ItemStack> items() { return this.items; }
    public int size() { return this.items.size(); }

    public boolean isEmpty() {
        for (ItemStack item : this.items) {
            if (item != null && !item.isEmpty()) return false;
        }
        return true;
    }

    public ItemStack getItem(int index) {
        if (index < 0 || index >= this.items.size()) return ItemStack.EMPTY;
        ItemStack item = this.items.get(index);
        return item == null ? ItemStack.EMPTY : item;
    }

    public ItemStack getItem(int x, int y) {
        if (x < 0 || y < 0 || x >= this.width || y >= this.height) return ItemStack.EMPTY;
        return this.getItem(x + y * this.width);
    }
}
