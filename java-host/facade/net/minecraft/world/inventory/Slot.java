package net.minecraft.world.inventory;

import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;

/** FACADE Slot (vanilla logic, small). */
public class Slot {
    private final int slot;
    public final Container container;
    public int index;
    public final int x;
    public final int y;

    public Slot(Container container, int slot, int x, int y) { this.container = container; this.slot = slot; this.x = x; this.y = y; }

    public ItemStack getItem() { return this.container.getItem(this.slot); }
    public boolean hasItem() { return !this.getItem().isEmpty(); }
    public void set(ItemStack s) { this.container.setItem(this.slot, s); this.setChanged(); }
    public void setByPlayer(ItemStack s) { this.set(s); }
    public void setChanged() { this.container.setChanged(); }
    public int getMaxStackSize() { return this.container.getMaxStackSize(); }
    public int getMaxStackSize(ItemStack s) { return Math.min(this.getMaxStackSize(), s.getMaxStackSize()); }
    public ItemStack remove(int n) { return this.container.removeItem(this.slot, n); }
    public boolean mayPlace(ItemStack s) { return true; }
    public boolean mayPickup(Player p) { return true; }
    public void onTake(Player p, ItemStack s) { this.setChanged(); }
    public boolean isActive() { return true; }
    public int getContainerSlot() { return this.slot; }
    public ItemStack safeInsert(ItemStack s) { return this.safeInsert(s, s.getCount()); }
    public ItemStack safeInsert(ItemStack s, int n) {
        if (!s.isEmpty() && this.mayPlace(s)) {
            ItemStack cur = this.getItem();
            int k = Math.min(Math.min(n, s.getCount()), this.getMaxStackSize(s) - cur.getCount());
            if (k <= 0) return s;
            if (cur.isEmpty()) this.setByPlayer(s.split(k));
            else if (ItemStack.isSameItemSameComponents(cur, s)) { s.shrink(k); cur.grow(k); this.setByPlayer(cur); }
        }
        return s;
    }
}
