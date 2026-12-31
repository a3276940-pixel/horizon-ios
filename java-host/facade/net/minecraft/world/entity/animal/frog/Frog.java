package net.minecraft.world.entity.animal.frog;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.core.Holder;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.level.Level;

/** FACADE Frog: data-driven frog variant holder. */
public class Frog extends Animal {
    public Frog(EntityType<? extends Frog> type, Level level) {
        super(type, level);
    }

    public Holder<FrogVariant> getVariant() {
        String id = this.horizon$variantId;
        if (id != null && !id.trim().isEmpty()) return HorizonVariants.frogVariant(id, 0);
        return HorizonVariants.frogVariantById(this.horizon$variant);
    }
}
