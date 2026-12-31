package dev.horizon.facade;

import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.level.Level;

/** Concrete facade living entity for mobs in Horizon's snapshot. */
public class WorldLivingEntity extends LivingEntity {
    @SuppressWarnings("unchecked")
    public WorldLivingEntity(EntityType<?> type, Level level) {
        super((EntityType<? extends LivingEntity>) type, level);
    }
}
