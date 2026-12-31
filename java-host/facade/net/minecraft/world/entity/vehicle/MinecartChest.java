package net.minecraft.world.entity.vehicle;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE MinecartChest. */
public class MinecartChest extends AbstractMinecartContainer {
    public MinecartChest(EntityType<? extends MinecartChest> type, Level level) {
        super(type, level);
    }
}
