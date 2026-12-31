package net.minecraft.world.entity.animal;

import net.minecraft.world.entity.AgeableMob;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Animal: abstract animal base. */
public abstract class Animal extends AgeableMob {
    protected Animal(EntityType<? extends Animal> type, Level level) {
        super(type, level);
    }
}
