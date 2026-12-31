package net.minecraft.world.entity.animal;

import dev.horizon.facade.HorizonVariants;
import net.minecraft.core.Holder;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.TamableAnimal;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.level.Level;

/** FACADE Cat: data-driven variant holder, collar colour and tamable flags. */
public class Cat extends TamableAnimal {
    public Cat(EntityType<? extends Cat> type, Level level) {
        super(type, level);
    }

    public Holder<CatVariant> getVariant() {
        String id = this.horizon$variantId;
        if (id != null && !id.trim().isEmpty()) return HorizonVariants.catVariant(id);
        return HorizonVariants.catVariantById(this.horizon$variant);
    }

    public DyeColor getCollarColor() {
        return DyeColor.byId(this.horizon$color & 15);
    }

    public void setCollarColor(DyeColor color) {
        this.horizon$color = color != null ? color.getId() : 0;
    }
}
