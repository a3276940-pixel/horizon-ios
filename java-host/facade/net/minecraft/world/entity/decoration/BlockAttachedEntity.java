package net.minecraft.world.entity.decoration;

import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE BlockAttachedEntity: abstract block-attached entity base. */
public abstract class BlockAttachedEntity extends Entity {
    protected BlockAttachedEntity(EntityType<? extends BlockAttachedEntity> type, Level level) {
        super(type, level);
    }
}
