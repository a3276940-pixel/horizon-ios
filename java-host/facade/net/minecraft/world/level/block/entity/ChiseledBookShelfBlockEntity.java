package net.minecraft.world.level.block.entity;

import dev.horizon.facade.HorizonContainerData;
import dev.horizon.facade.HorizonNbt;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.NonNullList;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE ChiseledBookShelfBlockEntity: 6 single-book slots from the snapshot payload. */
public class ChiseledBookShelfBlockEntity extends BlockEntity implements Container, HorizonContainerData {
    public static final int MAX_BOOKS_IN_STORAGE = 6;
    private NonNullList<ItemStack> horizonItems = NonNullList.withSize(6, ItemStack.EMPTY);
    private int lastInteractedSlot = -1;

    public ChiseledBookShelfBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected ChiseledBookShelfBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected ChiseledBookShelfBlockEntity() { super(); }

    @Override public void horizon$setContainer(int size, ItemStack[] items) {
        NonNullList<ItemStack> list = NonNullList.withSize(Math.max(0, size), ItemStack.EMPTY);
        if (items != null) for (int i = 0; i < Math.min(size, items.length); i++) list.set(i, items[i] != null ? items[i] : ItemStack.EMPTY);
        this.horizonItems = list;
    }
    public int count() { int n = 0; for (ItemStack s : this.horizonItems) if (!s.isEmpty()) n++; return n; }
    @Override public int getContainerSize() { return this.horizonItems.size(); }
    @Override public boolean isEmpty() { return count() == 0; }
    @Override public ItemStack getItem(int slot) {
        return slot >= 0 && slot < this.horizonItems.size() ? this.horizonItems.get(slot) : ItemStack.EMPTY;
    }
    @Override public ItemStack removeItem(int slot, int amount) {
        ItemStack s = getItem(slot);
        if (s.isEmpty()) return ItemStack.EMPTY;
        setItem(slot, ItemStack.EMPTY);
        return s;
    }
    @Override public ItemStack removeItemNoUpdate(int slot) { return removeItem(slot, 64); }
    @Override public void setItem(int slot, ItemStack stack) {
        if (slot >= 0 && slot < this.horizonItems.size()) this.horizonItems.set(slot, stack != null ? stack : ItemStack.EMPTY);
    }
    @Override public boolean stillValid(Player player) { return true; }
    @Override public void setChanged() {}
    @Override public void clearContent() { for (int i = 0; i < this.horizonItems.size(); i++) this.horizonItems.set(i, ItemStack.EMPTY); }
    public int getLastInteractedSlot() { return this.lastInteractedSlot; }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag == null) return;
        if (tag.contains("Items")) {
            try {
                this.horizonItems = HorizonNbt.readItems(tag, "Items", MAX_BOOKS_IN_STORAGE);
            } catch (Throwable ignored) {
                // keep current slots
            }
        }
        if (tag.contains("last_interacted_slot")) {
            this.lastInteractedSlot = tag.getIntOr("last_interacted_slot", this.lastInteractedSlot);
        }
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        HorizonNbt.putItems(tag, "Items", this.horizonItems);
        if (this.lastInteractedSlot != -1) tag.putInt("last_interacted_slot", this.lastInteractedSlot);
    }
}
