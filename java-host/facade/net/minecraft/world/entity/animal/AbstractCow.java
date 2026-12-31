package net.minecraft.world.entity.animal;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE AbstractCow: abstract cow base. */
public abstract class AbstractCow extends Animal {
    protected AbstractCow(EntityType<? extends AbstractCow> type, Level level) {
        super(type, level);
    }
}
