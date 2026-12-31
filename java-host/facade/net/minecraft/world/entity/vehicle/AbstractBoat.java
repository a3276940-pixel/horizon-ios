package net.minecraft.world.entity.vehicle;

import com.mojang.datafixers.util.Either;
import java.util.UUID;
import java.util.function.Supplier;
import net.minecraft.core.BlockPos;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.Leashable;
import net.minecraft.world.item.Item;
import net.minecraft.world.level.Level;

/** FACADE AbstractBoat: abstract boat base implementing Leashable. */
public abstract class AbstractBoat extends VehicleEntity implements Leashable {
    private Leashable.LeashData horizon$leashData;

    public AbstractBoat(EntityType<? extends AbstractBoat> type, Level level, Supplier<Item> itemSupplier) {
        super(type, level);
    }

    @Override
    public Leashable.LeashData getLeashData() {
        Leashable.LeashData data = this.horizon$leashData;
        if (data == null && (this.horizon$leashHolder >= 0 || this.horizon$hasDelayedLeash)) {
            data = new Leashable.LeashData();
            data.delayedLeashHolderId = this.horizon$leashHolder;
            if (this.horizon$hasDelayedLeash) {
                data.delayedLeashInfo = Either.<UUID, BlockPos>right(new BlockPos(
                    Mth.floor(this.horizon$leashX), Mth.floor(this.horizon$leashY), Mth.floor(this.horizon$leashZ)));
            }
            this.horizon$leashData = data;
        }
        return data;
    }

    @Override
    public void setLeashData(Leashable.LeashData data) {
        this.horizon$leashData = data;
    }

    @Override
    public boolean isLeashed() {
        Leashable.LeashData data = this.horizon$leashData;
        if (data != null && data.leashHolder != null) return true;
        return this.horizon$leashHolder >= 0;
    }

    @Override
    public Entity getLeashHolder() {
        Leashable.LeashData data = this.horizon$leashData;
        if (data != null && data.leashHolder != null) return data.leashHolder;
        int id = data != null && data.delayedLeashHolderId >= 0 ? data.delayedLeashHolderId : this.horizon$leashHolder;
        if (id >= 0 && this.level() != null) {
            Entity holder = this.level().getEntity(id);
            if (holder != null) {
                if (data == null) {
                    data = new Leashable.LeashData();
                    this.horizon$leashData = data;
                }
                data.delayedLeashHolderId = id;
                data.leashHolder = holder;
                return holder;
            }
        }
        return null;
    }

    @Override
    public void setLeashedTo(Entity holder, boolean sendPacket) {
        Leashable.LeashData data = this.horizon$leashData;
        if (data == null) {
            data = new Leashable.LeashData();
            this.horizon$leashData = data;
        }
        data.setLeashHolder(holder);
        this.horizon$leashHolder = holder != null ? holder.getId() : -1;
        this.horizon$hasDelayedLeash = false;
    }

    @Override
    public void dropLeash(boolean sendPacket, boolean dropItem) {
        Leashable.LeashData data = this.horizon$leashData;
        if (data != null) {
            data.leashHolder = null;
            data.delayedLeashInfo = null;
            data.delayedLeashHolderId = -1;
        }
        this.horizon$leashData = null;
        this.horizon$leashHolder = -1;
        this.horizon$hasDelayedLeash = false;
    }
}
