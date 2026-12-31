package net.minecraft.world.entity.monster.piglin;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.monster.Monster;
import net.minecraft.world.level.Level;

/** FACADE AbstractPiglin: abstract piglin base (vanilla package monster.piglin). */
public abstract class AbstractPiglin extends Monster {
    protected AbstractPiglin(EntityType<? extends AbstractPiglin> type, Level level) {
        super(type, level);
    }
}
