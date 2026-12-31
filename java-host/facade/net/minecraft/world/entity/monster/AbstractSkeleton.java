package net.minecraft.world.entity.monster;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE AbstractSkeleton: abstract skeleton base. */
public abstract class AbstractSkeleton extends Monster {
    protected AbstractSkeleton(EntityType<? extends AbstractSkeleton> type, Level level) {
        super(type, level);
    }
}
