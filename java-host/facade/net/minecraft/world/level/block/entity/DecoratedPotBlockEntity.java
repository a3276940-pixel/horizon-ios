package net.minecraft.world.level.block.entity;

import dev.horizon.facade.HorizonNbt;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.Tag;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.state.BlockState;

/**
 * FACADE DecoratedPotBlockEntity: the pot's raw decorations (`sherds`), stored item, loot table
 * and the rest of its raw NBT (unknown keys are kept by {@link BlockEntity}).
 */
public class DecoratedPotBlockEntity extends BlockEntity {
    private Tag sherds;
    private ItemStack item = ItemStack.EMPTY;
    private String lootTable;
    private long lootTableSeed;

    public DecoratedPotBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected DecoratedPotBlockEntity() { super(); }

    public Tag getSherds() { return this.sherds; }
    public ItemStack getTheItem() { return this.item; }
    public void setTheItem(ItemStack stack) { this.item = stack != null ? stack : ItemStack.EMPTY; }

    public ItemStack splitTheItem(int amount) {
        ItemStack split = this.item.split(amount);
        if (this.item.isEmpty()) this.item = ItemStack.EMPTY;
        return split;
    }

    // BlockEntity has no getUpdateTag in the facade, so this is a subclass helper rather than an override.
    public CompoundTag getUpdateTag(HolderLookup.Provider provider) {
        return this.saveCustomOnly(provider);
    }

    @Override public void removeComponentsFromTag(CompoundTag tag) {
        super.removeComponentsFromTag(tag);
        if (tag != null) {
            tag.remove("sherds");
            tag.remove("item");
        }
    }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag == null) return;
        if (tag.contains("sherds")) {
            Tag raw = tag.get("sherds");
            this.sherds = raw != null ? raw.copy() : null;
        }
        this.item = ItemStack.EMPTY;
        if (tag.contains("item")) {
            try {
                this.item = ItemStack.parse(null, tag.getCompoundOrEmpty("item"))
                    .orElse(ItemStack.EMPTY);
            } catch (Throwable ignored) {
                this.item = ItemStack.EMPTY;
            }
        }
        if (tag.contains("LootTable")) this.lootTable = tag.getStringOr("LootTable", "");
        if (tag.contains("LootTableSeed")) {
            this.lootTableSeed = tag.getLongOr("LootTableSeed", 0L);
        }
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        if (this.sherds != null) tag.put("sherds", this.sherds.copy());
        if (this.item != null && !this.item.isEmpty()) HorizonNbt.putItem(tag, "item", this.item);
        if (this.lootTable != null && !this.lootTable.isEmpty()) {
            tag.putString("LootTable", this.lootTable);
        }
        if (this.lootTableSeed != 0L) tag.putLong("LootTableSeed", this.lootTableSeed);
    }
}
