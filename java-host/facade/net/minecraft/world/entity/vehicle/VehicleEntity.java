package net.minecraft.world.entity.vehicle;

import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE VehicleEntity: abstract vehicle entity base. */
public abstract class VehicleEntity extends Entity {
    public VehicleEntity(EntityType<?> type, Level level) {
        super(type, level);
    }
}
