package net.minecraft.world.entity.player;

import net.minecraft.core.NonNullList;
import net.minecraft.world.Container;
import net.minecraft.world.entity.EntityEquipment;
import net.minecraft.world.item.ItemStack;

/** FACADE Inventory: 36 main/hotbar slots + 5 equipment slots (36-39 armor feet..head, 40 offhand), mirrored from Horizon. */
public class Inventory implements Container {
    public final Player player;
    private final NonNullList<ItemStack> items = NonNullList.withSize(36, ItemStack.EMPTY);
    private final NonNullList<ItemStack> horizonEquipment = NonNullList.withSize(5, ItemStack.EMPTY);
    private int selected;

    public Inventory(Player player, EntityEquipment equipment) { this.player = player; }

    public int getSelectedSlot() { return this.selected; }
    public void setSelectedSlot(int s) { this.selected = s; }
    public static int getSelectionSize() { return 9; }
    public static boolean isHotbarSlot(int s) { return s >= 0 && s < 9; }
    public ItemStack getSelectedItem() { return this.items.get(this.selected); }
    public NonNullList<ItemStack> getNonEquipmentItems() { return this.items; }

    @Override public int getContainerSize() { return 41; }
    @Override public boolean isEmpty() { for (ItemStack s : items) if (!s.isEmpty()) return false; for (ItemStack s : horizonEquipment) if (!s.isEmpty()) return false; return true; }
    @Override public ItemStack getItem(int i) { return i < 36 ? this.items.get(i) : this.horizonEquipment.get(i - 36); }
    @Override public ItemStack removeItem(int i, int n) { ItemStack s = this.getItem(i); return s.isEmpty() ? ItemStack.EMPTY : s.split(n); }
    @Override public ItemStack removeItemNoUpdate(int i) { ItemStack s = this.getItem(i); this.setItem(i, ItemStack.EMPTY); return s; }
    @Override public void setItem(int i, ItemStack s) { if (i < 36) this.items.set(i, s); else this.horizonEquipment.set(i - 36, s); }
    @Override public void setChanged() {}
    @Override public int getMaxStackSize() { return 99; }
    @Override public boolean stillValid(Player p) { return true; }
    @Override public void clearContent() { this.items.clear(); this.horizonEquipment.clear(); }
}
