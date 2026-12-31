package net.minecraft.world.level.block.entity;

import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.world.level.BaseSpawner;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE SpawnerBlockEntity: its spawned entity type id from the snapshot payload. */
public class SpawnerBlockEntity extends BlockEntity {
    private final BaseSpawner spawner = new BaseSpawner();

    public SpawnerBlockEntity(BlockPos pos, BlockState state) { super(null, pos, state); }
    protected SpawnerBlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) { super(type, pos, state); }
    protected SpawnerBlockEntity() { super(); }

    public BaseSpawner getSpawner() { return this.spawner; }
    public String horizon$spawnedEntityId() { return this.spawner.horizon$entityId(); }
    public void horizon$configure(String entityId) { this.spawner.horizon$setEntityId(entityId); }

    @Override protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.loadAdditional(tag, provider);
        if (tag == null || !tag.contains("SpawnData")) return;
        CompoundTag spawnData = tag.getCompoundOrEmpty("SpawnData");
        String id = spawnData.getCompoundOrEmpty("entity").getStringOr("id", "");
        if (id.isEmpty()) id = spawnData.getStringOr("entity", "");
        if (id.isEmpty()) id = spawnData.getStringOr("id", "");
        if (!id.isEmpty()) this.spawner.horizon$setEntityId(id);
    }

    @Override protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {
        super.saveAdditional(tag, provider);
        // Vanilla BaseSpawner.save shape, with the defaults a fresh spawner has.
        tag.putShort("Delay", (short) 0);
        tag.putShort("MinSpawnDelay", (short) 200);
        tag.putShort("MaxSpawnDelay", (short) 800);
        tag.putShort("SpawnCount", (short) 4);
        tag.putShort("MaxNearbyEntities", (short) 6);
        tag.putShort("RequiredPlayerRange", (short) 16);
        tag.putShort("SpawnRange", (short) 4);
        String entityId = this.spawner.horizon$entityId();
        if (entityId != null && !entityId.isEmpty()) {
            CompoundTag entity = new CompoundTag();
            entity.putString("id", entityId);
            CompoundTag spawnData = new CompoundTag();
            spawnData.put("entity", entity);
            tag.put("SpawnData", spawnData);
        }
        tag.put("SpawnPotentials", new ListTag());
    }
}
