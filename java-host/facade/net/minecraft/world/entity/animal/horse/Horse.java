package net.minecraft.world.entity.animal.horse;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Horse: coat variant (top-level enum) and markings from the snapshot. */
public class Horse extends AbstractHorse {
    public Horse(EntityType<? extends Horse> type, Level level) {
        super(type, level);
    }

    public Variant getVariant() {
        Variant[] values = Variant.values();
        int id = this.horizon$variant;
        if (id < 0 || id >= values.length) id = 0;
        return values[id];
    }

    public void setVariant(Variant variant) {
        this.horizon$variant = variant != null ? variant.ordinal() : 0;
    }

    public Markings getMarkings() {
        Markings[] values = Markings.values();
        int id = this.horizon$variant2;
        if (id < 0 || id >= values.length) id = 0;
        return values[id];
    }

    public void setMarkings(Markings markings) {
        this.horizon$variant2 = markings != null ? markings.ordinal() : 0;
    }
}
