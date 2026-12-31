package net.minecraft.world.entity.animal;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.core.Holder;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Cow: data-driven cow variant holder. */
public class Cow extends AbstractCow {
    public Cow(EntityType<? extends Cow> type, Level level) {
        super(type, level);
    }

    public Holder<CowVariant> getVariant() {
        String id = this.horizon$variantId;
        if (id != null && !id.trim().isEmpty()) return HorizonVariants.cowVariant(id, 0);
        return HorizonVariants.cowVariantById(this.horizon$variant);
    }
}
