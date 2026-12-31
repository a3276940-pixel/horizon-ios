package net.minecraft.world.entity.vehicle;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE MinecartHopper. */
public class MinecartHopper extends AbstractMinecartContainer {
    public MinecartHopper(EntityType<? extends MinecartHopper> type, Level level) {
        super(type, level);
    }
}
