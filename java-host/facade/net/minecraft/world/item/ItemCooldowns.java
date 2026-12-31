package net.minecraft.world.item;

import java.util.HashMap;
import java.util.Iterator;
import java.util.Map;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.Mth;

/**
 * FACADE ItemCooldowns: Horizon's per-player item cooldowns (filled from the snapshot by Bridge).
 * Groups are item registry ids; vanilla's percent/clamp/tick semantics are preserved.
 */
public class ItemCooldowns {
    private final Map<ResourceLocation, CooldownInstance> cooldowns = new HashMap<>();
    private int tickCount;

    public ItemCooldowns() {}

    public boolean isOnCooldown(ItemStack stack) {
        ResourceLocation group = this.getCooldownGroup(stack);
        return group != null && this.cooldowns.containsKey(group);
    }

    public float getCooldownPercent(ItemStack stack, float partialTick) {
        ResourceLocation group = this.getCooldownGroup(stack);
        if (group == null) return 0.0F;
        CooldownInstance instance = this.cooldowns.get(group);
        if (instance == null) return 0.0F;
        int span = instance.endTime() - instance.startTime();
        if (span <= 0) return 0.0F;
        float duration = (float) span;
        float remaining = (float) instance.endTime() - ((float) this.tickCount + partialTick);
        return Mth.clamp(remaining / duration, 0.0F, 1.0F);
    }

    public void tick() {
        ++this.tickCount;
        if (!this.cooldowns.isEmpty()) {
            Iterator<Map.Entry<ResourceLocation, CooldownInstance>> iterator = this.cooldowns.entrySet().iterator();
            while (iterator.hasNext()) {
                Map.Entry<ResourceLocation, CooldownInstance> entry = iterator.next();
                if (entry.getValue() != null && entry.getValue().endTime() <= this.tickCount) {
                    this.onCooldownEnded(entry.getKey());
                    iterator.remove();
                }
            }
        }
    }

    public ResourceLocation getCooldownGroup(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return null;
        Item item = stack.getItem();
        if (item == null || item.horizonId == null || item.horizonId.isEmpty()) return null;
        try {
            return ResourceLocation.tryParse(item.horizonId);
        } catch (Throwable ignored) {
            return null;
        }
    }

    public void addCooldown(ItemStack stack, int ticks) {
        ResourceLocation group = this.getCooldownGroup(stack);
        if (group != null) this.addCooldown(group, ticks);
    }

    public void addCooldown(ResourceLocation group, int ticks) {
        if (group == null) return;
        this.cooldowns.put(group, new CooldownInstance(this.tickCount, this.tickCount + ticks));
        this.onCooldownStarted(group, ticks);
    }

    public void removeCooldown(ResourceLocation group) {
        if (group == null) return;
        this.cooldowns.remove(group);
        this.onCooldownEnded(group);
    }

    public void removeCooldown(ItemStack stack) {
        ResourceLocation group = this.getCooldownGroup(stack);
        if (group != null) this.removeCooldown(group);
    }

    protected void onCooldownStarted(ResourceLocation group, int ticks) {}

    protected void onCooldownEnded(ResourceLocation group) {}

    /** Horizon snapshot hook: clears all cooldowns and installs the snapshot's tick counter. */
    public void horizon$reset(int tickCount) {
        this.cooldowns.clear();
        this.tickCount = tickCount;
    }

    /** Horizon snapshot hook: installs one cooldown entry directly (no callbacks). */
    public void horizon$add(ResourceLocation group, int start, int end) {
        if (group != null) this.cooldowns.put(group, new CooldownInstance(start, end));
    }

    public record CooldownInstance(int startTime, int endTime) {
    }
}
