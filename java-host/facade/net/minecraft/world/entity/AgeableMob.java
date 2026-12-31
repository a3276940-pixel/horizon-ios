package net.minecraft.world.entity;

import net.minecraft.world.level.Level;

/** FACADE AgeableMob: abstract ageable mob base. */
public abstract class AgeableMob extends PathfinderMob {
    protected AgeableMob(EntityType<? extends AgeableMob> type, Level level) {
        super(type, level);
    }

    public int getAge() {
        return this.isBaby() ? -24000 : 0;
    }

    public void setAge(int age) {
    }
}
