package net.minecraft.world.entity;

import net.minecraft.world.level.Level;

/** FACADE ExperienceOrb: carries the experience value. */
public class ExperienceOrb extends Entity {
    private int value;

    public ExperienceOrb(EntityType<? extends ExperienceOrb> type, Level level) {
        super(type, level);
    }

    public ExperienceOrb(Level level, double x, double y, double z, int value) {
        super(null, level);
        this.value = value;
        this.setPos(x, y, z);
        this.horizon$setOldPos(x, y, z);
    }

    public int getValue() {
        return this.value;
    }
}
