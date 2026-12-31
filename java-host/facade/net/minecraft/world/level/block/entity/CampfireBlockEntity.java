package net.minecraft.world.level.block.entity;

import dev.horizon.facade.HorizonContainerData;
import dev.horizon.facade.HorizonNbt;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.NonNullList;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE CampfireBlockEntity: its four cooking slots from the snapshot payload. */
public class CampfireBlockEntity extends BlockEntity implements HorizonContainerData {
    private NonNullList<ItemStack> horizonItems = NonNullList.withSize(4, ItemStack.EMPTY);

    public CampfireBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected CampfireBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected CampfireBlockEntity() { super(); }

    @Override public void horizon$setContainer(int size, ItemStack[] items) {
        NonNullList<ItemStack> list = NonNullList.withSize(Math.max(0, size), ItemStack.EMPTY);
        if (items != null) for (int i = 0; i < Math.min(size, items.length); i++) list.set(i, items[i] != null ? items[i] : ItemStack.EMPTY);
        this.horizonItems = list;
    }
    public NonNullList<ItemStack> getItems() { return this.horizonItems; }
    public void clearContent() { for (int i = 0; i < this.horizonItems.size(); i++) this.horizonItems.set(i, ItemStack.EMPTY); }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag == null) return;
        if (tag.contains("Items")) {
            try {
                this.horizonItems = HorizonNbt.readItems(tag, "Items", 4);
            } catch (Throwable ignored) {
                // keep current slots
            }
        }
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        HorizonNbt.putItems(tag, "Items", this.horizonItems);
        tag.putIntArray("CookingTimes", new int[]{0, 0, 0, 0});
        tag.putIntArray("CookingTotalTimes", new int[]{0, 0, 0, 0});
    }
}
