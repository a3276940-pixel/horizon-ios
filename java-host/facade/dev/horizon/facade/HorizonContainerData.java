package dev.horizon.facade;

import net.minecraft.world.item.ItemStack;

/** Horizon-side setter for facade block entities whose data is a container slot array. */
public interface HorizonContainerData {
    void horizon$setContainer(int size, ItemStack[] items);
}
