package net.minecraft.world.item;

import net.minecraft.network.chat.Component;
import net.minecraft.world.level.ItemLike;

/**
 * FACADE ItemStack: item + count, plus what Horizon knows of its components: the stack's own max stack size
 * (0: the item's) and a hash of its components (0: none), so stacks that differ only in components do not merge.
 */
public final class ItemStack {
    public static final ItemStack EMPTY = new ItemStack((Void) null);
    private final Item item;
    private int count;
    public int horizonMaxStack;
    public int horizonComponents;

    private ItemStack(Void v) { this.item = null; this.count = 0; }
    public ItemStack(ItemLike item) { this(item, 1); }
    public ItemStack(ItemLike item, int count) { this.item = item == null ? null : item.asItem(); this.count = count; }

    public boolean isEmpty() { return this == EMPTY || this.item == null || this.count <= 0; }
    public Item getItem() { return this.isEmpty() ? null : this.item; }
    public boolean is(Item i) { return this.getItem() == i; }
    public int getCount() { return this.isEmpty() ? 0 : this.count; }
    public void setCount(int c) { this.count = c; }
    public void grow(int n) { this.setCount(this.count + n); }
    public void shrink(int n) { this.grow(-n); }
    public void limitSize(int max) { if (!this.isEmpty() && this.getCount() > max) this.setCount(max); }
    public int getMaxStackSize() { return this.horizonMaxStack > 0 ? this.horizonMaxStack : this.item == null ? 64 : this.item.horizonMaxStack; }
    public boolean isStackable() { return this.getMaxStackSize() > 1; }
    public ItemStack copy() { return this.copyWithCount(this.count); }
    public ItemStack copyWithCount(int c) {
        if (this.isEmpty()) return EMPTY;
        ItemStack s = new ItemStack(this.item, c);
        s.horizonMaxStack = this.horizonMaxStack; s.horizonComponents = this.horizonComponents;
        return s;
    }
    public ItemStack split(int n) { int k = Math.min(n, this.getCount()); ItemStack r = this.copyWithCount(k); this.shrink(k); return r; }
    public ItemStack copyAndClear() { if (this.isEmpty()) return EMPTY; ItemStack r = this.copy(); this.setCount(0); return r; }
    public boolean isDamageableItem() { return false; }
    public boolean isDamaged() { return false; }
    public net.minecraft.core.component.DataComponentMap getComponents() { return net.minecraft.core.component.DataComponentMap.EMPTY; }
    public Component getHoverName() { return Component.literal(this.isEmpty() ? "Air" : this.item.horizonId); }

    public static boolean matches(ItemStack a, ItemStack b) { return a == b || (a.getCount() == b.getCount() && isSameItemSameComponents(a, b)); }
    public static boolean isSameItem(ItemStack a, ItemStack b) { return a.getItem() == b.getItem(); }
    public static boolean isSameItemSameComponents(ItemStack a, ItemStack b) {
        if (a.isEmpty() || b.isEmpty()) return a.isEmpty() && b.isEmpty();
        return a.getItem() == b.getItem() && a.horizonComponents == b.horizonComponents;
    }
    @Override public String toString() { return this.getCount() + " " + (this.isEmpty() ? "air" : this.item.horizonId); }
}
