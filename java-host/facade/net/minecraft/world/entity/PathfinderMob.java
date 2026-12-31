package net.minecraft.world.entity;

import net.minecraft.world.level.Level;

/** FACADE PathfinderMob: abstract mob base. */
public abstract class PathfinderMob extends Mob {
    protected PathfinderMob(EntityType<? extends PathfinderMob> type, Level level) {
        super(type, level);
    }
}
