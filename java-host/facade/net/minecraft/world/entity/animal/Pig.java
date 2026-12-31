package net.minecraft.world.entity.animal;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.core.Holder;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Pig: data-driven pig variant holder. */
public class Pig extends Animal {
    public Pig(EntityType<? extends Pig> type, Level level) {
        super(type, level);
    }

    public Holder<PigVariant> getVariant() {
        String id = this.horizon$variantId;
        if (id != null && !id.trim().isEmpty()) return HorizonVariants.pigVariant(id, 0);
        return HorizonVariants.pigVariantById(this.horizon$variant);
    }
}
