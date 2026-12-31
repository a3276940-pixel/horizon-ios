package net.minecraft.world;

import java.util.Iterator;
import java.util.Set;
import java.util.function.Predicate;
import net.minecraft.world.Clearable;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.entity.BlockEntity;

/** FACADE Container: the vanilla container interface over the snapshot's slot array. */
public interface Container extends Clearable, Iterable<ItemStack> {
    float DEFAULT_DISTANCE_BUFFER = 4.0F;

    int getContainerSize();
    boolean isEmpty();
    ItemStack getItem(int slot);
    ItemStack removeItem(int slot, int amount);
    ItemStack removeItemNoUpdate(int slot);
    void setItem(int slot, ItemStack stack);
    void setChanged();
    boolean stillValid(Player player);

    default int getMaxStackSize() { return 64; }
    default int getMaxStackSize(ItemStack stack) {
        return stack == null ? 64 : Math.min(getMaxStackSize(), stack.getMaxStackSize());
    }
    default void startOpen(Player player) {}
    default void stopOpen(Player player) {}
    default boolean canPlaceItem(int slot, ItemStack stack) { return true; }
    default boolean canTakeItem(Container target, int slot, ItemStack stack) { return true; }

    default int countItem(Item item) {
        int count = 0;
        for (ItemStack stack : this) {
            if (stack != null && stack.is(item)) count += stack.getCount();
        }
        return count;
    }

    default boolean hasAnyOf(Set<Item> items) {
        return items != null && hasAnyMatching(stack -> stack != null && items.contains(stack.getItem()));
    }

    default boolean hasAnyMatching(Predicate<ItemStack> predicate) {
        if (predicate == null) return false;
        for (ItemStack stack : this) if (predicate.test(stack)) return true;
        return false;
    }

    static boolean stillValidBlockEntity(BlockEntity entity, Player player) { return true; }
    static boolean stillValidBlockEntity(BlockEntity entity, Player player, float distance) { return true; }

    @Override default Iterator<ItemStack> iterator() {
        return new ContainerIterator(this, getContainerSize());
    }

    /** Named public helper: inner classes of remapped facade classes must be accessible across packages. */
    final class ContainerIterator implements Iterator<ItemStack> {
        private final Container container;
        private final int size;
        private int next;

        public ContainerIterator(Container container, int size) {
            this.container = container;
            this.size = size;
        }

        @Override public boolean hasNext() { return this.next < this.size; }
        @Override public ItemStack next() { return this.container.getItem(this.next++); }
    }
}
