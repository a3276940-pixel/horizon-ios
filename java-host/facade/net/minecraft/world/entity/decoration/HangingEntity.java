package net.minecraft.world.entity.decoration;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE HangingEntity: abstract hanging entity base. */
public abstract class HangingEntity extends BlockAttachedEntity {
    protected HangingEntity(EntityType<? extends HangingEntity> type, Level level) {
        super(type, level);
    }
}
