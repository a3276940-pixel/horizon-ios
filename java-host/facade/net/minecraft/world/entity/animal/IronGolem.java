package net.minecraft.world.entity.animal;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE IronGolem: player-created flag from the snapshot. */
public class IronGolem extends AbstractGolem {
    public IronGolem(EntityType<? extends IronGolem> type, Level level) {
        super(type, level);
    }

    public boolean isPlayerCreated() {
        return this.horizon$playerCreated;
    }

    public void setPlayerCreated(boolean playerCreated) {
        this.horizon$playerCreated = playerCreated;
    }
}
