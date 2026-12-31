package net.minecraft.world.entity.player;

import net.minecraft.nbt.CompoundTag;

/** FACADE Abilities: vanilla's player ability flags and speeds. */
public class Abilities {
    public boolean invulnerable;
    public boolean flying;
    public boolean mayfly;
    public boolean instabuild;
    public boolean mayBuild = true;
    private float flyingSpeed = 0.05F;
    private float walkingSpeed = 0.1F;

    public float getFlyingSpeed() {
        return this.flyingSpeed;
    }

    public void setFlyingSpeed(float flyingSpeed) {
        this.flyingSpeed = flyingSpeed;
    }

    public float getWalkingSpeed() {
        return this.walkingSpeed;
    }

    public void setWalkingSpeed(float walkingSpeed) {
        this.walkingSpeed = walkingSpeed;
    }

    public void addSaveData(CompoundTag tag) {
        if (tag == null) return;
        tag.putBoolean("flying", this.flying);
        tag.putBoolean("mayfly", this.mayfly);
        tag.putBoolean("instabuild", this.instabuild);
        tag.putBoolean("invulnerable", this.invulnerable);
        tag.putBoolean("mayBuild", this.mayBuild);
        tag.putFloat("flyingSpeed", this.flyingSpeed);
        tag.putFloat("walkingSpeed", this.walkingSpeed);
    }

    public void loadSaveData(CompoundTag tag) {
        if (tag == null) return;
        this.flying = tag.getBooleanOr("flying", this.flying);
        this.mayfly = tag.getBooleanOr("mayfly", this.mayfly);
        this.instabuild = tag.getBooleanOr("instabuild", this.instabuild);
        this.invulnerable = tag.getBooleanOr("invulnerable", this.invulnerable);
        this.mayBuild = tag.getBooleanOr("mayBuild", this.mayBuild);
        this.flyingSpeed = tag.getFloatOr("flyingSpeed", this.flyingSpeed);
        this.walkingSpeed = tag.getFloatOr("walkingSpeed", this.walkingSpeed);
    }
}
