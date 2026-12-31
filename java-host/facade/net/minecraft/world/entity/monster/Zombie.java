package net.minecraft.world.entity.monster;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Zombie. */
public class Zombie extends Monster {
    public Zombie(EntityType<? extends Zombie> type, Level level) {
        super(type, level);
    }
}
