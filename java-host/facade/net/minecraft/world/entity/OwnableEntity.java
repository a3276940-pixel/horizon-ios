package net.minecraft.world.entity;

import net.minecraft.world.level.Level;

/** FACADE OwnableEntity: vanilla 1.21.5 owner resolution over an EntityReference. */
public interface OwnableEntity {
    /** The owner's UUID reference, or null when unowned. */
    EntityReference<LivingEntity> getOwnerReference();

    Level level();

    default LivingEntity getOwner() {
        EntityReference<LivingEntity> ref = this.getOwnerReference();
        return ref != null ? ref.getEntity(this.level()) : null;
    }

    default LivingEntity getRootOwner() {
        LivingEntity owner = this.getOwner();
        for (int i = 0; i < 16 && owner != null; i++) {
            if (!(owner instanceof OwnableEntity ownable)) break;
            LivingEntity next = ownable.getOwner();
            if (next == null || next == owner) break;
            owner = next;
        }
        return owner;
    }
}
