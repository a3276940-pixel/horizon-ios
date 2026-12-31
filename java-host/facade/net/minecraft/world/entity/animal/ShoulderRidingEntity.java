package net.minecraft.world.entity.animal;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.TamableAnimal;
import net.minecraft.world.level.Level;

/** FACADE ShoulderRidingEntity: abstract shoulder-riding tamable animal base. */
public abstract class ShoulderRidingEntity extends TamableAnimal {
    protected ShoulderRidingEntity(EntityType<? extends ShoulderRidingEntity> type, Level level) {
        super(type, level);
    }
}
