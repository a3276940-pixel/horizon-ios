package net.minecraft.world.entity.monster;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.level.Level;

/** FACADE Slime: size from the snapshot (0/unset reads as 1). */
public class Slime extends Mob {
    public Slime(EntityType<? extends Slime> type, Level level) {
        super(type, level);
    }

    public int getSize() {
        return this.horizon$size > 0 ? this.horizon$size : 1;
    }

    public void setSize(int size) {
        this.horizon$size = Math.max(1, size);
    }
}
