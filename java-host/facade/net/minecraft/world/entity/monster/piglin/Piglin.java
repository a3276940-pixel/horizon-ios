package net.minecraft.world.entity.monster.piglin;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Piglin. */
public class Piglin extends AbstractPiglin {
    public Piglin(EntityType<? extends AbstractPiglin> type, Level level) {
        super(type, level);
    }
}
