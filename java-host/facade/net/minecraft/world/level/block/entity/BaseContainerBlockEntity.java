package net.minecraft.world.level.block.entity;

import dev.horizon.facade.HorizonContainerData;
import dev.horizon.facade.HorizonNbt;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.NonNullList;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.network.chat.Component;
import net.minecraft.world.Container;
import net.minecraft.world.MenuProvider;
import net.minecraft.world.Nameable;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE BaseContainerBlockEntity: a container block entity's slots from the snapshot payload. */
public abstract class BaseContainerBlockEntity extends BlockEntity
        implements Container, MenuProvider, Nameable, HorizonContainerData {
    protected NonNullList<ItemStack> horizonItems = NonNullList.withSize(0, ItemStack.EMPTY);
    private Component horizonCustomName;

    protected BaseContainerBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) {
        super(type, pos, state);
    }
    protected BaseContainerBlockEntity() { super(); }

    @Override public void horizon$setContainer(int size, ItemStack[] items) {
        NonNullList<ItemStack> list = NonNullList.withSize(Math.max(0, size), ItemStack.EMPTY);
        if (items != null) {
            for (int i = 0; i < Math.min(size, items.length); i++) {
                list.set(i, items[i] != null ? items[i] : ItemStack.EMPTY);
            }
        }
        this.horizonItems = list;
    }

    protected NonNullList<ItemStack> getItems() { return this.horizonItems; }
    protected void setItems(NonNullList<ItemStack> items) {
        this.horizonItems = items != null ? items : NonNullList.withSize(0, ItemStack.EMPTY);
    }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag == null) return;
        if (tag.contains("Items")) {
            try {
                this.horizonItems = HorizonNbt.readItems(tag, "Items", this.getContainerSize());
            } catch (Throwable ignored) {
                // keep the current slots
            }
        }
        if (tag.contains("CustomName")) {
            Component name = HorizonNbt.parseCustomName(tag.get("CustomName"));
            if (name != null) this.horizonCustomName = name;
        }
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        HorizonNbt.putItems(tag, "Items", this.horizonItems);
        Component customName = this.getCustomName();
        if (customName != null) HorizonNbt.putComponent(tag, "CustomName", customName);
    }

    @Override public int getContainerSize() { return this.horizonItems.size(); }
    @Override public boolean isEmpty() {
        for (ItemStack s : this.horizonItems) if (!s.isEmpty()) return false;
        return true;
    }
    @Override public ItemStack getItem(int slot) {
        return slot >= 0 && slot < this.horizonItems.size() ? this.horizonItems.get(slot) : ItemStack.EMPTY;
    }
    @Override public ItemStack removeItem(int slot, int amount) {
        ItemStack s = getItem(slot);
        if (s.isEmpty()) return ItemStack.EMPTY;
        ItemStack taken = s.split(amount);
        if (s.isEmpty()) this.setItem(slot, ItemStack.EMPTY);
        return taken;
    }
    @Override public ItemStack removeItemNoUpdate(int slot) {
        ItemStack s = getItem(slot);
        this.setItem(slot, ItemStack.EMPTY);
        return s;
    }
    @Override public void setItem(int slot, ItemStack stack) {
        if (slot >= 0 && slot < this.horizonItems.size()) {
            this.horizonItems.set(slot, stack != null ? stack : ItemStack.EMPTY);
        }
    }
    @Override public boolean stillValid(Player player) { return true; }
    @Override public void clearContent() {
        for (int i = 0; i < this.horizonItems.size(); i++) this.horizonItems.set(i, ItemStack.EMPTY);
    }
    @Override public void setChanged() {}

    protected Component getDefaultName() { return Component.literal("Container"); }
    @Override public Component getName() { return this.horizonCustomName != null ? this.horizonCustomName : getDefaultName(); }
    @Override public Component getDisplayName() { return getName(); }
    @Override public Component getCustomName() { return this.horizonCustomName; }
    public void setCustomName(Component name) { this.horizonCustomName = name; }

    public AbstractContainerMenu createMenu(int id, Inventory inventory, Player player) { return null; }
    protected AbstractContainerMenu createMenu(int id, Inventory inventory) { return null; }
}
