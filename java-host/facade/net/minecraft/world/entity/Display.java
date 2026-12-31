package net.minecraft.world.entity;

import net.minecraft.world.level.Level;

/** FACADE Display: displays data gather from block/item/text display subclasses; instantiable in the facade. */
public class Display extends Entity {
    public Display(EntityType<?> type, Level level) {
        super(type, level);
    }
}
