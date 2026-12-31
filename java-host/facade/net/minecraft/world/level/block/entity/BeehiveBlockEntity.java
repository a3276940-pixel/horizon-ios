package net.minecraft.world.level.block.entity;

import dev.horizon.facade.HorizonNbt;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE BeehiveBlockEntity: the occupant count from the snapshot payload. */
public class BeehiveBlockEntity extends BlockEntity {
    public static final int MAX_OCCUPANTS = 3;
    private int occupants;

    static {
        HorizonNbt.installBeeOccupantCodec();
    }

    public BeehiveBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected BeehiveBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected BeehiveBlockEntity() { super(); }

    public int getOccupantCount() { return this.occupants; }
    public boolean isEmpty() { return this.occupants == 0; }
    public boolean isFull() { return this.occupants >= MAX_OCCUPANTS; }
    public boolean isFireNearby() { return false; }
    public boolean isSedated() { return false; }
    public void horizon$configure(int occupants) { this.occupants = Math.max(0, Math.min(MAX_OCCUPANTS, occupants)); }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag != null && tag.contains("bees")) {
            this.occupants = Math.max(0, Math.min(MAX_OCCUPANTS, tag.getListOrEmpty("bees").size()));
        }
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        ListTag bees = new ListTag();
        for (int i = 0; i < this.occupants; i++) {
            // Minimal 1.21.5 Occupant entry: {entity_data:{id:"minecraft:bee"}, ticks_in_hive, min_ticks_in_hive}
            CompoundTag entityData = new CompoundTag();
            entityData.putString("id", "minecraft:bee");
            CompoundTag bee = new CompoundTag();
            bee.put("entity_data", entityData);
            bee.putInt("ticks_in_hive", 0);
            bee.putInt("min_ticks_in_hive", 0);
            bees.add(bee);
        }
        tag.put("bees", bees);
    }
}
