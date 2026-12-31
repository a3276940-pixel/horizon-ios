package net.minecraft.world.entity;

import com.mojang.datafixers.util.Either;
import java.util.UUID;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.Level;

/**
 * FACADE EntityReference: vanilla 1.21.5 is a record {@code (Either<UUID, BlockPos> entity)} whose
 * usual form stores the entity UUID. OwnableEntity returns {@code EntityReference<LivingEntity>}.
 */
public record EntityReference<T extends Entity>(Either<UUID, BlockPos> entity) {
    public EntityReference(UUID uuid) {
        this(uuid != null ? Either.<UUID, BlockPos>left(uuid) : null);
    }

    public static <T extends Entity> EntityReference<T> of(T entity) {
        return new EntityReference<>(entity != null ? entity.getUUID() : null);
    }

    public UUID getUUID() {
        if (this.entity == null) return null;
        return this.entity.left().orElse(null);
    }

    /** Resolves the referenced entity in {@code level}, or null when it is not present. */
    @SuppressWarnings("unchecked")
    public T getEntity(Level level) {
        UUID uuid = this.getUUID();
        if (uuid == null || level == null) return null;
        try {
            Entity entity = level.getEntity(uuid);
            if (entity != null) return (T) entity;
        } catch (Throwable ignored) {
            // fall through to the linear lookups
        }
        try {
            for (Entity entity : level.getAllEntities()) {
                if (entity != null && uuid.equals(entity.getUUID())) return (T) entity;
            }
        } catch (Throwable ignored) {
            // fall through to the player list
        }
        try {
            for (Entity player : level.players()) {
                if (player != null && uuid.equals(player.getUUID())) return (T) player;
            }
        } catch (Throwable ignored) {
            // no player list available
        }
        return null;
    }

    @Override
    public String toString() {
        return "EntityReference[" + this.getUUID() + "]";
    }
}
