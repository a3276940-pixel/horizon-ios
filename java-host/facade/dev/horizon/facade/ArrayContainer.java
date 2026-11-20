package dev.horizon.facade;

import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;

/** Small fixed-size Container (crafting grid/result stand-ins). */
public class ArrayContainer implements Container {
    private final ItemStack[] items;
    public ArrayContainer(int n) { items = new ItemStack[n]; java.util.Arrays.fill(items, ItemStack.EMPTY); }
    @Override public int getContainerSize() { return items.length; }
    @Override public boolean isEmpty() { for (ItemStack s : items) if (!s.isEmpty()) return false; return true; }
    @Override public ItemStack getItem(int i) { return items[i]; }
    @Override public ItemStack removeItem(int i, int n) { ItemStack s = items[i]; if (s.isEmpty()) return ItemStack.EMPTY; ItemStack r = s.split(n); return r; }
    @Override public ItemStack removeItemNoUpdate(int i) { ItemStack s = items[i]; items[i] = ItemStack.EMPTY; return s; }
    @Override public void setItem(int i, ItemStack s) { items[i] = s; }
    @Override public void setChanged() {}
    @Override public int getMaxStackSize() { return 99; }
    @Override public boolean stillValid(Player p) { return true; }
    @Override public void clearContent() { java.util.Arrays.fill(items, ItemStack.EMPTY); }
}
