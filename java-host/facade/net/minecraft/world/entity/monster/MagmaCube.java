package net.minecraft.world.entity.monster;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE MagmaCube: size from the snapshot (inherits Slime.getSize). */
public class MagmaCube extends Slime {
    public MagmaCube(EntityType<? extends MagmaCube> type, Level level) {
        super(type, level);
    }
}
