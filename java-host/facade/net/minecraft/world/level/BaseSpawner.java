package net.minecraft.world.level;

import dev.horizon.facade.HorizonBlockEntities;
import net.minecraft.core.BlockPos;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.block.entity.BlockEntityType;

/**
 * FACADE BaseSpawner: the spawner block's inner state; the snapshot carries the spawned entity
 * type id and the facade keeps it for {@code SpawnerBlockEntity.getSpawner()} readers.
 */
public class BaseSpawner {
    private String horizonEntityId = "";

    public BaseSpawner() {}

    public String horizon$entityId() { return this.horizonEntityId; }
    public void horizon$setEntityId(String id) { this.horizonEntityId = id == null ? "" : id; }
    public void horizon$configureEntity(EntityType<?> type) {
        this.horizonEntityId = type == null ? "" : dev.horizon.facade.HorizonEntities.idOf(type);
    }
    public void setEntityId(EntityType<?> type, net.minecraft.util.RandomSource random) {
        this.horizon$configureEntity(type);
    }
    public double getSpin() { return 0.0; }
    public double getoSpin() { return 0.0; }
    public void broadcastEvent(Level level, BlockPos pos, int event) {}
}
