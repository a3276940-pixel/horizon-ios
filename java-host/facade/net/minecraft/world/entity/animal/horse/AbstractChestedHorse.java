package net.minecraft.world.entity.animal.horse;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE AbstractChestedHorse: abstract chested horse base. */
public abstract class AbstractChestedHorse extends AbstractHorse {
    protected AbstractChestedHorse(EntityType<? extends AbstractChestedHorse> type, Level level) {
        super(type, level);
    }

    public boolean hasChest() {
        return this.horizon$chested;
    }

    public boolean isChested() {
        return this.horizon$chested;
    }

    public void setChested(boolean chested) {
        this.horizon$chested = chested;
    }
}
