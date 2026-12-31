package net.minecraft.world.entity.vehicle;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Minecart: plain rideable minecart. */
public class Minecart extends AbstractMinecart {
    public Minecart(EntityType<? extends Minecart> type, Level level) {
        super(type, level);
    }
}
