package net.minecraft.world.entity.vehicle;

import java.util.function.Supplier;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.item.Item;
import net.minecraft.world.level.Level;

/** FACADE Boat: plain boat. */
public class Boat extends AbstractBoat {
    public Boat(EntityType<? extends Boat> type, Level level) {
        this(type, level, () -> null);
    }

    public Boat(EntityType<? extends Boat> type, Level level, Supplier<Item> itemSupplier) {
        super(type, level, itemSupplier);
    }
}
