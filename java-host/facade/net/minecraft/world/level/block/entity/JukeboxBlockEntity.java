package net.minecraft.world.level.block.entity;

import dev.horizon.facade.HorizonContainerData;
import dev.horizon.facade.HorizonNbt;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.NonNullList;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE JukeboxBlockEntity: its one record slot from the snapshot's container payload. */
public class JukeboxBlockEntity extends BlockEntity implements HorizonContainerData {
    private final ItemStack[] horizonItems = new ItemStack[]{ItemStack.EMPTY};

    public JukeboxBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected JukeboxBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected JukeboxBlockEntity() { super(); }

    @Override public void horizon$setContainer(int size, ItemStack[] items) {
        this.horizonItems[0] = items != null && items.length > 0 && items[0] != null ? items[0] : ItemStack.EMPTY;
    }
    public ItemStack getTheItem() { return this.horizonItems[0]; }
    public void setTheItem(ItemStack stack) { this.horizonItems[0] = stack != null ? stack : ItemStack.EMPTY; }
    public ItemStack splitTheItem(int amount) {
        ItemStack stack = this.horizonItems[0];
        if (stack.isEmpty()) return ItemStack.EMPTY;
        ItemStack taken = stack.split(amount);
        if (stack.isEmpty()) this.horizonItems[0] = ItemStack.EMPTY;
        return taken;
    }
    public int getContainerSize() { return 1; }
    public int getMaxStackSize() { return 1; }
    public boolean isEmpty() { return this.horizonItems[0].isEmpty(); }
    public BlockEntity getContainerBlockEntity() { return this; }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag == null) return;
        if (tag.contains("RecordItem")) {
            try {
                this.setTheItem(ItemStack.parse(null, tag.getCompoundOrEmpty("RecordItem")).orElse(ItemStack.EMPTY));
            } catch (Throwable ignored) {
                // keep current record
            }
        }
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        ItemStack item = this.getTheItem();
        if (item != null && !item.isEmpty()) HorizonNbt.putItem(tag, "RecordItem", item);
    }
}
