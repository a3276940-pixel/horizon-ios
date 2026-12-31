package net.minecraft.world.entity.monster;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Creeper: powered (charged) flag from the snapshot. */
public class Creeper extends Monster {
    public Creeper(EntityType<? extends Creeper> type, Level level) {
        super(type, level);
    }

    public boolean isPowered() {
        return this.horizon$charged;
    }

    public void setPowered(boolean powered) {
        this.horizon$charged = powered;
    }
}
