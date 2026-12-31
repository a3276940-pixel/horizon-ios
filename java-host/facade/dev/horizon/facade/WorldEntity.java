package dev.horizon.facade;

import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** Concrete facade entity for a non-living entity in Horizon's snapshot. */
public class WorldEntity extends Entity {
    public WorldEntity(EntityType<?> type, Level level) { super(type, level); }
}
