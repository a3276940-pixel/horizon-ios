package net.minecraft.world.entity;

import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;

/** FACADE LivingEntity (only what the hierarchy needs; everything else stays a generated stub). */
public abstract class LivingEntity extends Entity {
    public float horizonHealth = 20.0F, horizonMaxHealth = 20.0F;
    protected LivingEntity(EntityType<? extends LivingEntity> type, Level level) { super(type, level); }
    public LivingEntity() { super(); }
    public float getHealth() { return this.horizonHealth; }
    public float getMaxHealth() { return this.horizonMaxHealth; }
    public ItemStack getMainHandItem() { return ItemStack.EMPTY; }
}
