package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.registries.Registries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.storage.loot.LootTable;

/** FACADE RandomizableContainerBlockEntity: a container whose loot table was already resolved. */
public abstract class RandomizableContainerBlockEntity extends BaseContainerBlockEntity {
    protected ResourceKey<LootTable> lootTable;
    protected long lootTableSeed;

    protected RandomizableContainerBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) {
        super(type, pos, state);
    }
    protected RandomizableContainerBlockEntity() { super(); }

    public ResourceKey<LootTable> getLootTable() { return this.lootTable; }
    public void setLootTable(ResourceKey<LootTable> table) { this.lootTable = table; }
    public long getLootTableSeed() { return this.lootTableSeed; }
    public void setLootTableSeed(long seed) { this.lootTableSeed = seed; }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag == null) return;
        try {
            if (tag.contains("LootTable")) {
                String id = tag.getStringOr("LootTable", "");
                ResourceLocation rl = id != null && !id.isEmpty() ? ResourceLocation.tryParse(id) : null;
                if (rl != null) this.lootTable = ResourceKey.create(Registries.LOOT_TABLE, rl);
            }
            if (tag.contains("LootTableSeed")) {
                this.lootTableSeed = tag.getLongOr("LootTableSeed", this.lootTableSeed);
            }
        } catch (Throwable ignored) {
            // keep the current loot table/seed on malformed data
        }
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        if (this.lootTable != null) {
            try {
                tag.putString("LootTable", this.lootTable.location().toString());
                tag.putLong("LootTableSeed", this.lootTableSeed);
            } catch (Throwable ignored) {
                // unregistered loot table key: leave it out
            }
        }
    }
    @Override public ItemStack removeItem(int slot, int amount) { return super.removeItem(slot, amount); }
    @Override public ItemStack removeItemNoUpdate(int slot) { return super.removeItemNoUpdate(slot); }
    @Override public void setItem(int slot, ItemStack stack) { super.setItem(slot, stack); }
}
