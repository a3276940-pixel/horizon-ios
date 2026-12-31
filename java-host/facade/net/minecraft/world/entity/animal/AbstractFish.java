package net.minecraft.world.entity.animal;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE AbstractFish: abstract fish base. */
public abstract class AbstractFish extends WaterAnimal {
    protected AbstractFish(EntityType<? extends AbstractFish> type, Level level) {
        super(type, level);
    }
}
