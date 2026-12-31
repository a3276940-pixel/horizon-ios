package net.minecraft.world.entity.animal.sheep;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.level.Level;

/** FACADE Sheep: wool colour and sheared flag from the snapshot. */
public class Sheep extends Animal {
    public Sheep(EntityType<? extends Sheep> type, Level level) {
        super(type, level);
    }

    public DyeColor getColor() {
        return DyeColor.byId(this.horizon$color & 15);
    }

    public void setColor(DyeColor color) {
        this.horizon$color = color != null ? color.getId() : 0;
    }

    public boolean isSheared() {
        return this.horizon$sheared;
    }

    public void setSheared(boolean sheared) {
        this.horizon$sheared = sheared;
    }

    public static DyeColor getColor(DyeColor color) {
        return color == null ? DyeColor.WHITE : color;
    }
}
