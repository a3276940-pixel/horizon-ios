package net.minecraft.world.entity.animal.horse;

import java.util.UUID;
import net.minecraft.world.entity.EntityReference;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.OwnableEntity;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.level.Level;

/** FACADE AbstractHorse: abstract horse base implementing OwnableEntity. */
public abstract class AbstractHorse extends Animal implements OwnableEntity {
    protected AbstractHorse(EntityType<? extends AbstractHorse> type, Level level) {
        super(type, level);
    }

    public boolean isTamed() {
        return this.horizon$tame;
    }

    public void setTamed(boolean tamed) {
        this.horizon$tame = tamed;
    }

    public boolean isTame() {
        return this.horizon$tame;
    }

    public boolean isSaddled() {
        return this.horizon$saddled;
    }

    public void setSaddled(boolean saddled) {
        this.horizon$saddled = saddled;
    }

    public int getInventorySize() {
        return this.horizon$size;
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
