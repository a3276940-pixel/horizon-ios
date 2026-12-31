package net.minecraft.world.entity;

import com.mojang.datafixers.util.Either;
import java.util.UUID;
import net.minecraft.core.BlockPos;

/**
 * FACADE Leashable: minimal vanilla 1.21.5 leash contract. Mobs and boats keep a LeashData
 * populated from the snapshot's leash holder id / delayed leash point.
 */
public interface Leashable {
    String LEASH_TAG = "leash";
    double LEASH_TOO_FAR_DIST = 12.0;
    double LEASH_ELASTIC_DIST = 6.0;

    LeashData getLeashData();

    void setLeashData(LeashData leashData);

    default boolean isLeashed() {
        LeashData data = this.getLeashData();
        return data != null && data.leashHolder != null;
    }

    default Entity getLeashHolder() {
        LeashData data = this.getLeashData();
        return data != null ? data.leashHolder : null;
    }

    default void setLeashedTo(Entity entity, boolean sendPacket) {
        LeashData data = this.getLeashData();
        if (data == null) {
            if (entity == null) return;
            data = new LeashData();
            this.setLeashData(data);
        }
        data.setLeashHolder(entity);
    }

    default void dropLeash(boolean sendPacket, boolean dropItem) {
        LeashData data = this.getLeashData();
        if (data != null) {
            data.leashHolder = null;
            data.delayedLeashInfo = null;
            data.delayedLeashHolderId = -1;
        }
        this.setLeashData(null);
    }

    default void removeLeash() {
        this.dropLeash(true, true);
    }

    default boolean leashableElasticity() {
        return true;
    }

    default boolean canHaveALeashAttachedTo(Entity holder) {
        return holder != null && holder != this;
    }

    class LeashData {
        public int delayedLeashHolderId = -1;
        public Entity leashHolder;
        public Either<UUID, BlockPos> delayedLeashInfo;

        public LeashData() {}

        public void setLeashHolder(Entity entity) {
            this.leashHolder = entity;
            this.delayedLeashInfo = null;
            this.delayedLeashHolderId = entity != null ? entity.getId() : -1;
        }
    }
}
