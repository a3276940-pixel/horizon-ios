package net.minecraft.world.entity.monster.warden;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.monster.Monster;
import net.minecraft.world.level.Level;

/** FACADE Warden. */
public class Warden extends Monster {
    public Warden(EntityType<? extends Warden> type, Level level) {
        super(type, level);
    }
}
