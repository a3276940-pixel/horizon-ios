package net.minecraft.world.entity;

import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.network.syncher.EntityDataAccessor;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.damagesource.DamageSource;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.entity.ai.Brain;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.Vec3;

/** FACADE LivingEntity: health, head/body yaw and the living flags from Horizon's snapshot. */
public abstract class LivingEntity extends Entity {
    public float yBodyRot, yBodyRotO, yHeadRot, yHeadRotO;
    public float horizonHealth = 20.0F, horizonMaxHealth = 20.0F;
    private boolean horizonBaby;
    private float horizonAbsorption;
    private final List<MobEffectInstance> horizonEffects = new ArrayList<>();
    private ItemStack horizonMainHandItem = ItemStack.EMPTY;
    private ItemStack horizonOffhandItem = ItemStack.EMPTY;
    private ItemStack horizonFeetItem = ItemStack.EMPTY;
    private ItemStack horizonLegsItem = ItemStack.EMPTY;
    private ItemStack horizonChestItem = ItemStack.EMPTY;
    private ItemStack horizonHeadItem = ItemStack.EMPTY;

    protected LivingEntity(EntityType<? extends LivingEntity> type, Level level) { super(type, level); }
    public LivingEntity() { super(); }

    public void horizon$setHealth(float health, float maxHealth) {
        this.horizonHealth = health;
        this.horizonMaxHealth = maxHealth > 0.0F ? maxHealth : 20.0F;
    }
    public float getHealth() { return this.horizonHealth; }
    public void setHealth(float health) { this.horizonHealth = health; }
    public float getMaxHealth() { return this.horizonMaxHealth; }
    public boolean isDeadOrDying() { return this.horizonHealth <= 0.0F; }
    @Override public boolean isAlive() { return !this.isRemoved() && this.horizonHealth > 0.0F; }
    public boolean isBaby() { return this.horizonBaby; }
    public void horizon$setBaby(boolean baby) { this.horizonBaby = baby; }
    @Override public float getYHeadRot() { return this.yHeadRot; }
    @Override public void setYHeadRot(float rot) { this.yHeadRot = rot; this.yHeadRotO = rot; }
    @Override public EntityDimensions getDimensions(Pose pose) {
        return new EntityDimensions(this.getBbWidth(), this.getBbHeight(), this.getEyeHeight(), null, false);
    }
    @Override public boolean isPickable() { return !this.isRemoved(); }
    @Override public boolean isPushable() { return this.isAlive() && !this.isSpectator(); }

    public ItemStack getMainHandItem() { return this.horizonMainHandItem == null ? ItemStack.EMPTY : this.horizonMainHandItem; }
    public ItemStack getOffhandItem() { return this.horizonOffhandItem == null ? ItemStack.EMPTY : this.horizonOffhandItem; }
    public ItemStack getItemInHand(InteractionHand hand) { return hand == InteractionHand.OFF_HAND ? this.getOffhandItem() : this.getMainHandItem(); }
    public ItemStack getItemBySlot(EquipmentSlot slot) {
        if (slot == null) return ItemStack.EMPTY;
        return switch (slot) {
            case MAINHAND -> this.getMainHandItem();
            case OFFHAND -> this.getOffhandItem();
            case FEET -> this.horizonFeetItem == null ? ItemStack.EMPTY : this.horizonFeetItem;
            case LEGS -> this.horizonLegsItem == null ? ItemStack.EMPTY : this.horizonLegsItem;
            case CHEST -> this.horizonChestItem == null ? ItemStack.EMPTY : this.horizonChestItem;
            case HEAD -> this.horizonHeadItem == null ? ItemStack.EMPTY : this.horizonHeadItem;
            default -> ItemStack.EMPTY;
        };
    }
    public void setItemSlot(EquipmentSlot slot, ItemStack stack) {
        if (slot == null) return;
        ItemStack value = stack == null ? ItemStack.EMPTY : stack;
        switch (slot) {
            case MAINHAND -> this.horizonMainHandItem = value;
            case OFFHAND -> this.horizonOffhandItem = value;
            case FEET -> this.horizonFeetItem = value;
            case LEGS -> this.horizonLegsItem = value;
            case CHEST -> this.horizonChestItem = value;
            case HEAD -> this.horizonHeadItem = value;
            default -> { }
        }
    }
    public void horizon$setEquipment(ItemStack mainHand, ItemStack offHand, ItemStack feet, ItemStack legs, ItemStack chest, ItemStack head) {
        this.horizonMainHandItem = mainHand == null ? ItemStack.EMPTY : mainHand;
        this.horizonOffhandItem = offHand == null ? ItemStack.EMPTY : offHand;
        this.horizonFeetItem = feet == null ? ItemStack.EMPTY : feet;
        this.horizonLegsItem = legs == null ? ItemStack.EMPTY : legs;
        this.horizonChestItem = chest == null ? ItemStack.EMPTY : chest;
        this.horizonHeadItem = head == null ? ItemStack.EMPTY : head;
    }
    public void horizon$setEquipment(EquipmentSlot slot, ItemStack stack) {
        this.setItemSlot(slot, stack);
    }
    /** Feet, legs, chest, head order (vanilla's armor slots). */
    public Iterable<ItemStack> getArmorSlots() {
        return List.of(this.getItemBySlot(EquipmentSlot.FEET), this.getItemBySlot(EquipmentSlot.LEGS),
            this.getItemBySlot(EquipmentSlot.CHEST), this.getItemBySlot(EquipmentSlot.HEAD));
    }

    public float getAbsorptionAmount() { return this.horizonAbsorption; }
    public void setAbsorptionAmount(float amount) { this.horizonAbsorption = amount > 0.0F ? amount : 0.0F; }

    public void horizon$addEffect(MobEffectInstance effect) {
        if (effect != null) this.horizonEffects.add(effect);
    }
    public void horizon$setEffects(Collection<MobEffectInstance> effects) {
        this.horizonEffects.clear();
        if (effects != null) for (MobEffectInstance effect : effects) if (effect != null) this.horizonEffects.add(effect);
    }
    public Collection<MobEffectInstance> getActiveEffects() {
        return this.horizonEffects.isEmpty() ? List.of() : Collections.unmodifiableList(new ArrayList<>(this.horizonEffects));
    }
    public Map<Holder<MobEffect>, MobEffectInstance> getActiveEffectsMap() {
        if (this.horizonEffects.isEmpty()) return Collections.emptyMap();
        Map<Holder<MobEffect>, MobEffectInstance> map = new HashMap<>();
        for (MobEffectInstance effect : this.horizonEffects) {
            if (effect == null || effect.getEffect() == null) continue;
            map.putIfAbsent(effect.getEffect(), effect);
        }
        return Collections.unmodifiableMap(map);
    }
    /**
     * Vanilla effect lookup over the snapshot's active effects. TweakerMore's fakeNightVision mixin
     * injects at this method's HEAD; keep the body present. Null holders are reported absent.
     */
    public boolean hasEffect(Holder<MobEffect> effect) { return this.getEffect(effect) != null; }
    public float getEffectBlendFactor(Holder<MobEffect> effect, float partialTick) { return 0.0F; }
    public MobEffectInstance getEffect(Holder<MobEffect> effect) {
        if (effect == null) return null;
        for (MobEffectInstance instance : this.horizonEffects) {
            if (instance == null) continue;
            if (instance.is(effect) || horizon$sameEffect(effect, instance.getEffect())) return instance;
        }
        return null;
    }
    private static boolean horizon$sameEffect(Holder<MobEffect> a, Holder<MobEffect> b) {
        if (a == null || b == null) return false;
        if (a == b) return true;
        try {
            if (a.equals(b)) return true;
        } catch (Throwable ignored) {
            // fall through to names
        }
        try {
            if (a.is(b) || b.is(a)) return true;
        } catch (Throwable ignored) {
            // fall through to names
        }
        String an = horizon$effectName(a);
        String bn = horizon$effectName(b);
        return !an.isEmpty() && an.equals(bn);
    }
    private static String horizon$effectName(Holder<MobEffect> holder) {
        if (holder == null) return "";
        try {
            String name = holder.getRegisteredName();
            if (name != null && !name.isEmpty()) return name;
        } catch (Throwable ignored) {
            // fall through
        }
        try {
            if (holder.unwrapKey().isPresent()) {
                var location = holder.unwrapKey().get().location();
                if (location != null) return location.toString();
            }
        } catch (Throwable ignored) {
            // fall through
        }
        return "";
    }
    public void swing(InteractionHand hand) {}
    public boolean isSleeping() { return false; }
    public void setSleepingPos(BlockPos pos) {}
    public double getAttributeValue(Holder<Attribute> attribute) { return 0.0; }
    public Brain<?> getBrain() { return null; }
    public boolean isFallFlying() { return false; }
    public boolean onClimbable() { return false; }
    public boolean isUsingItem() { return false; }
    public InteractionHand getUsedItemHand() { return InteractionHand.MAIN_HAND; }
    public void handleDamageEvent(DamageSource source) {}
    public void completeUsingItem() {}

    public void aiStep() {
        boolean fallFlying = this.isFallFlying();
        if (fallFlying) {
            this.fallDistance = 0.0;
        }
    }

    @SuppressWarnings("unchecked")
    protected void tickEffects() {
        SynchedEntityData data = this.getEntityData();
        if (data != null) {
            EntityDataAccessor<Object> accessor = null;
            Object value = data.get(accessor);
            if (value == null) {
                return;
            }
        }
    }

    public void travelInAir(Vec3 movement) {
        // Keep vanilla's two live float locals at the handleRelativeFrictionAndCalculateMovement call:
        // TweakerMore's flyDrag ModifyVariable (ordinal=1) modifies dragFactor here.
        float friction = 1.0F;
        float dragFactor = friction * 0.91F;
        Vec3 result = this.handleRelativeFrictionAndCalculateMovement(movement != null ? movement : Vec3.ZERO, friction);
        if (result != null) {
            this.setDeltaMovement(new Vec3(result.x * (double) dragFactor, result.y, result.z * (double) dragFactor));
        }
    }

    private Vec3 handleRelativeFrictionAndCalculateMovement(Vec3 movement, float friction) {
        return movement != null ? movement : Vec3.ZERO;
    }

    @Override public void addAdditionalSaveData(CompoundTag tag) {
        super.addAdditionalSaveData(tag);
        if (tag != null) tag.putFloat("Health", this.horizonHealth);
    }

    @Override public void readAdditionalSaveData(CompoundTag tag) {
        super.readAdditionalSaveData(tag);
        if (tag != null && tag.contains("Health")) {
            this.horizonHealth = tag.getFloatOr("Health", this.horizonHealth);
        }
    }
}
