package net.minecraft.world.entity.decoration;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.core.Holder;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE Painting: data-driven painting variant holder from the snapshot's painting variant key. */
public class Painting extends HangingEntity {
    public Painting(EntityType<? extends Painting> type, Level level) {
        super(type, level);
    }

    public Holder<PaintingVariant> getVariant() {
        return HorizonVariants.paintingVariant(this.horizon$variantId);
    }
}
