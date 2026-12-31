package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.HolderLookup;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.Container;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE HopperBlockEntity: 5 slots from the snapshot's container payload. */
public class HopperBlockEntity extends RandomizableContainerBlockEntity {
    /** Transfer cooldown (TweakerMore's info view reads this field; the snapshot does not carry it). */
    public int cooldownTime;

    public HopperBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected HopperBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected HopperBlockEntity() { super(); }
    @Override public int getContainerSize() { return this.horizonItems.isEmpty() ? 5 : this.horizonItems.size(); }

    /** Tweakeroo's MixinHopperBlockEntity wraps the ItemStack.getMaxStackSize call. */
    public boolean inventoryFull() {
        for (ItemStack stack : this.horizonItems) {
            if (stack == null) continue;
            if (!stack.isEmpty() && stack.getCount() < stack.getMaxStackSize()) return false;
        }
        return true;
    }

    /** Tweakeroo's MixinHopperBlockEntity wraps the ItemStack.getMaxStackSize call. */
    private static boolean isFullContainer(Container container, Direction direction) {
        if (container == null) return true;
        for (int i = 0; i < container.getContainerSize(); i++) {
            ItemStack stack = container.getItem(i);
            if (stack != null && !stack.isEmpty() && stack.getCount() < stack.getMaxStackSize()) return false;
        }
        return true;
    }

    /** Tweakeroo's MixinHopperBlockEntity injects at HEAD. */
    private static boolean canMergeItems(ItemStack first, ItemStack second) {
        if (first == null || second == null || first.isEmpty() || second.isEmpty()) return false;
        if (first.getItem() != second.getItem()) return false;
        if (!ItemStack.isSameItemSameComponents(first, second)) return false;
        return first.getCount() < first.getMaxStackSize() && first.getCount() + second.getCount() <= second.getMaxStackSize();
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        tag.putInt("TransferCooldown", this.cooldownTime);
    }
}
