package net.minecraft.world.food;

import net.minecraft.nbt.CompoundTag;

/** FACADE FoodData: vanilla's hunger, saturation and exhaustion values. */
public class FoodData {
    private int foodLevel = 20;
    private float saturationLevel = 5.0F;
    private float exhaustionLevel;
    private int tickTimer;

    public int getFoodLevel() {
        return this.foodLevel;
    }

    public boolean needsFood() {
        return this.foodLevel < 20;
    }

    public void addExhaustion(float exhaustion) {
        if (exhaustion > 0.0F) {
            this.exhaustionLevel = Math.min(this.exhaustionLevel + exhaustion, 40.0F);
        }
    }

    public float getSaturationLevel() {
        return this.saturationLevel;
    }

    public void setFoodLevel(int foodLevel) {
        this.foodLevel = Math.max(0, Math.min(20, foodLevel));
    }

    public void setSaturation(float saturationLevel) {
        this.saturationLevel = Math.max(0.0F, Math.min(20.0F, saturationLevel));
    }

    public void eat(int nutrition, float saturationModifier) {
        this.foodLevel = Math.max(0, Math.min(20, this.foodLevel + nutrition));
        this.saturationLevel = Math.max(0.0F, Math.min(20.0F, this.saturationLevel + nutrition * saturationModifier * 2.0F));
    }

    public void readAdditionalSaveData(CompoundTag tag) {
        if (tag == null) return;
        if (tag.contains("foodLevel")) this.setFoodLevel(tag.getIntOr("foodLevel", this.foodLevel));
        if (tag.contains("foodSaturationLevel")) this.setSaturation(tag.getFloatOr("foodSaturationLevel", this.saturationLevel));
        if (tag.contains("foodExhaustionLevel")) this.exhaustionLevel = tag.getFloatOr("foodExhaustionLevel", this.exhaustionLevel);
        if (tag.contains("foodTickTimer")) this.tickTimer = tag.getIntOr("foodTickTimer", this.tickTimer);
    }

    public void addAdditionalSaveData(CompoundTag tag) {
        if (tag == null) return;
        tag.putInt("foodLevel", this.foodLevel);
        tag.putFloat("foodSaturationLevel", this.saturationLevel);
        tag.putFloat("foodExhaustionLevel", this.exhaustionLevel);
        tag.putInt("foodTickTimer", this.tickTimer);
    }
}
