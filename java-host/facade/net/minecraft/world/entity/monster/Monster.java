package net.minecraft.world.entity.monster;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.PathfinderMob;
import net.minecraft.world.level.Level;

/** FACADE Monster: abstract monster base. */
public abstract class Monster extends PathfinderMob {
    protected Monster(EntityType<? extends Monster> type, Level level) {
        super(type, level);
    }
}
