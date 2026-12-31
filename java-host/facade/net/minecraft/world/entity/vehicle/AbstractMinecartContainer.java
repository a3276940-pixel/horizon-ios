package net.minecraft.world.entity.vehicle;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;

/** FACADE AbstractMinecartContainer: abstract container minecart base with 27 slots. */
public abstract class AbstractMinecartContainer extends AbstractMinecart {
    private final ItemStack[] horizonItems = new ItemStack[27];

    protected AbstractMinecartContainer(EntityType<?> type, Level level) {
        super(type, level);
    }

    protected AbstractMinecartContainer(EntityType<?> type, Level level, double x, double y, double z) {
        super(type, level, x, y, z);
    }

    public int getContainerSize() {
        return this.horizonItems.length;
    }

    public ItemStack getItem(int slot) {
        if (slot < 0 || slot >= this.horizonItems.length) return ItemStack.EMPTY;
        ItemStack stack = this.horizonItems[slot];
        return stack != null ? stack : ItemStack.EMPTY;
    }

    public void setItem(int slot, ItemStack stack) {
        if (slot < 0 || slot >= this.horizonItems.length) return;
        this.horizonItems[slot] = stack == null ? ItemStack.EMPTY : stack;
    }
}
