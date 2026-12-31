package net.minecraft.world.entity.animal;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.core.Holder;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Chicken: data-driven chicken variant holder. */
public class Chicken extends Animal {
    public Chicken(EntityType<? extends Chicken> type, Level level) {
        super(type, level);
    }

    public Holder<ChickenVariant> getVariant() {
        String id = this.horizon$variantId;
        if (id != null && !id.trim().isEmpty()) return HorizonVariants.chickenVariant(id, 0);
        return HorizonVariants.chickenVariantById(this.horizon$variant);
    }
}
