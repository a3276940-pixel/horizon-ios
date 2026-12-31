package net.minecraft.world.entity.animal;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE AbstractSchoolingFish: abstract schooling fish base. */
public abstract class AbstractSchoolingFish extends AbstractFish {
    protected AbstractSchoolingFish(EntityType<? extends AbstractSchoolingFish> type, Level level) {
        super(type, level);
    }
}
