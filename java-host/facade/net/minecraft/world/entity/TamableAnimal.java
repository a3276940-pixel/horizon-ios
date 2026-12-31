package net.minecraft.world.entity;

import java.util.UUID;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.level.Level;

/** FACADE TamableAnimal: abstract tamable animal base implementing OwnableEntity. */
public abstract class TamableAnimal extends Animal implements OwnableEntity {
    protected TamableAnimal(EntityType<? extends TamableAnimal> type, Level level) {
        super(type, level);
    }

    public boolean isTame() {
        return this.horizon$tame;
    }

    public void setTame(boolean tame) {
        this.horizon$tame = tame;
    }

    public boolean isSitting() {
        return this.horizon$sitting;
    }

    public void setSitting(boolean sitting) {
        this.horizon$sitting = sitting;
    }

    public boolean isInSittingPose() {
        return this.horizon$sitting;
    }

    @Override
    public EntityReference<LivingEntity> getOwnerReference() {
        return this.horizon$owner != null ? new EntityReference<>(this.horizon$owner) : null;
    }

    public UUID getOwnerUUID() {
        return this.horizon$owner;
    }

    public void setOwnerUUID(UUID owner) {
        this.horizon$owner = owner;
    }

    public void setOwner(LivingEntity owner) {
        this.horizon$owner = owner != null ? owner.getUUID() : null;
    }
}
