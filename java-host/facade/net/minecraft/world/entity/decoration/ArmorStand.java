package net.minecraft.world.entity.decoration;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.level.Level;

/** FACADE ArmorStand. */
public class ArmorStand extends LivingEntity {
    public ArmorStand(EntityType<? extends ArmorStand> type, Level level) {
        super(type, level);
    }

    public ArmorStand(Level level, double x, double y, double z) {
        super(null, level);
        this.setPos(x, y, z);
    }
}
