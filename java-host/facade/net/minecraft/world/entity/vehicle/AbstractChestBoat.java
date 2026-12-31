package net.minecraft.world.entity.vehicle;

import java.util.function.Supplier;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;

/** FACADE AbstractChestBoat: chest boat storage (27 slots); concrete in the facade so snapshots can build it. */
public class AbstractChestBoat extends AbstractBoat {
    private final ItemStack[] horizonItems = new ItemStack[27];

    public AbstractChestBoat(EntityType<? extends AbstractChestBoat> type, Level level, Supplier<Item> itemSupplier) {
        super(type, level, itemSupplier);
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
