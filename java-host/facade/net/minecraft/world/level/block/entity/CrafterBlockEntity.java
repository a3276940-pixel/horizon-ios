package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.NonNullList;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE CrafterBlockEntity: 9 slots from the snapshot's container payload. */
public class CrafterBlockEntity extends RandomizableContainerBlockEntity {
    public static final int CONTAINER_WIDTH = 3;
    public static final int CONTAINER_HEIGHT = 3;
    public static final int CONTAINER_SIZE = 9;
    private int disabledSlotsMask;
    private boolean triggered;

    public CrafterBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected CrafterBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected CrafterBlockEntity() { super(); }

    @Override public int getContainerSize() {
        return this.horizonItems.isEmpty() ? CONTAINER_SIZE : this.horizonItems.size();
    }
    public boolean isSlotDisabled(int slot) {
        return slot >= 0 && slot < CONTAINER_SIZE && (this.disabledSlotsMask & (1 << slot)) != 0;
    }
    public void setSlotState(int slot, boolean enabled) {
        if (slot < 0 || slot >= CONTAINER_SIZE) return;
        if (enabled) this.disabledSlotsMask &= ~(1 << slot);
        else this.disabledSlotsMask |= (1 << slot);
    }
    public boolean isTriggered() { return this.triggered; }
    public void setTriggered(boolean triggered) { this.triggered = triggered; }
    public int getWidth() { return CONTAINER_WIDTH; }
    public int getHeight() { return CONTAINER_HEIGHT; }
    public int getRedstoneSignal() { return this.triggered ? 1 : 0; }
    public NonNullList<net.minecraft.world.item.ItemStack> getItems() { return this.horizonItems; }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag == null) return;
        if (tag.contains("triggered")) this.triggered = tag.getBooleanOr("triggered", this.triggered);
        if (tag.contains("disabled_slots")) {
            this.disabledSlotsMask = 0;
            int[] slots = tag.getIntArray("disabled_slots").orElse(new int[0]);
            for (int slot : slots) {
                if (slot >= 0 && slot < CONTAINER_SIZE) this.disabledSlotsMask |= (1 << slot);
            }
        }
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        tag.putInt("crafting_ticks_remaining", 0);
        tag.putBoolean("triggered", this.triggered);
        if (this.disabledSlotsMask != 0) {
            int count = Integer.bitCount(this.disabledSlotsMask);
            int[] slots = new int[count];
            int n = 0;
            for (int slot = 0; slot < CONTAINER_SIZE; slot++) {
                if ((this.disabledSlotsMask & (1 << slot)) != 0) slots[n++] = slot;
            }
            tag.putIntArray("disabled_slots", slots);
        }
    }
}
