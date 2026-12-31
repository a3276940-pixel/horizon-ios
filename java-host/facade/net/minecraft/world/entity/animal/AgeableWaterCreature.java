package net.minecraft.world.entity.animal;

import net.minecraft.world.entity.AgeableMob;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE AgeableWaterCreature: abstract ageable water creature base. */
public abstract class AgeableWaterCreature extends AgeableMob {
    protected AgeableWaterCreature(EntityType<? extends AgeableWaterCreature> type, Level level) {
        super(type, level);
    }
}
