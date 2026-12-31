package net.minecraft.world.entity.animal;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Dolphin. */
public class Dolphin extends AgeableWaterCreature {
    public Dolphin(EntityType<? extends Dolphin> type, Level level) {
        super(type, level);
    }
}
