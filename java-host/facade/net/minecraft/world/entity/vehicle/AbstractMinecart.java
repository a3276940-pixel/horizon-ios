package net.minecraft.world.entity.vehicle;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE AbstractMinecart: abstract minecart base. */
public abstract class AbstractMinecart extends VehicleEntity {
    protected AbstractMinecart(EntityType<?> type, Level level) {
        super(type, level);
    }

    protected AbstractMinecart(EntityType<?> type, Level level, double x, double y, double z) {
        super(type, level);
        this.setPos(x, y, z);
    }
}
