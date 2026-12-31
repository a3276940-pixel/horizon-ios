package net.minecraft.world.effect;

import java.util.Objects;
import net.minecraft.core.Holder;

/**
 * FACADE MobEffectInstance: a snapshot-backed mob effect on a facade LivingEntity. The generated
 * facade stub only had a default constructor and no-arg returns, so this hand-written version keeps
 * the effect holder, duration, amplifier and visibility flags the world snapshot carries.
 */
public class MobEffectInstance implements Comparable<MobEffectInstance> {
    private final Holder<MobEffect> horizonEffect;
    private int horizonDuration;
    private int horizonAmplifier;
    private boolean horizonAmbient;
    private boolean horizonVisible;
    private boolean horizonShowIcon;

    public MobEffectInstance(Holder<MobEffect> effect) {
        this(effect, 0, 0, false, true, true);
    }

    public MobEffectInstance(Holder<MobEffect> effect, int duration) {
        this(effect, duration, 0, false, true, true);
    }

    public MobEffectInstance(Holder<MobEffect> effect, int duration, int amplifier) {
        this(effect, duration, amplifier, false, true, true);
    }

    public MobEffectInstance(Holder<MobEffect> effect, int duration, int amplifier, boolean ambient, boolean visible) {
        this(effect, duration, amplifier, ambient, visible, visible);
    }

    public MobEffectInstance(Holder<MobEffect> effect, int duration, int amplifier, boolean ambient, boolean visible, boolean showIcon) {
        this.horizonEffect = effect;
        this.horizonDuration = duration;
        this.horizonAmplifier = amplifier;
        this.horizonAmbient = ambient;
        this.horizonVisible = visible;
        this.horizonShowIcon = showIcon;
    }

    public MobEffectInstance(Holder<MobEffect> effect, int duration, int amplifier, boolean ambient, boolean visible, boolean showIcon, MobEffectInstance hidden) {
        this(effect, duration, amplifier, ambient, visible, showIcon);
    }

    public MobEffectInstance(MobEffectInstance other) {
        this(other == null ? null : other.horizonEffect, other == null ? 0 : other.horizonDuration,
            other == null ? 0 : other.horizonAmplifier, other != null && other.horizonAmbient,
            other == null || other.horizonVisible, other == null || other.horizonShowIcon);
    }

    public Holder<MobEffect> getEffect() { return this.horizonEffect; }
    public int getDuration() { return this.horizonDuration; }
    public int getAmplifier() { return this.horizonAmplifier; }
    public boolean isAmbient() { return this.horizonAmbient; }
    public boolean isVisible() { return this.horizonVisible; }
    public boolean showIcon() { return this.horizonShowIcon; }

    public boolean isInfiniteDuration() { return this.horizonDuration == -1; }

    public boolean endsWithin(int duration) {
        return this.horizonDuration != -1 && this.horizonDuration <= duration;
    }

    public boolean update(MobEffectInstance other) {
        if (other == null) return false;
        if (other.horizonAmplifier > this.horizonAmplifier
                || (other.horizonAmplifier == this.horizonAmplifier && other.horizonDuration > this.horizonDuration)) {
            this.horizonDuration = other.horizonDuration;
            this.horizonAmplifier = other.horizonAmplifier;
            this.horizonAmbient = other.horizonAmbient;
            this.horizonVisible = other.horizonVisible;
            this.horizonShowIcon = other.horizonShowIcon;
            return true;
        }
        return false;
    }

    public boolean is(Holder<MobEffect> other) {
        if (this.horizonEffect == null || other == null) return false;
        if (this.horizonEffect == other) return true;
        try {
            if (this.horizonEffect.equals(other)) return true;
        } catch (Throwable ignored) {
            // fall through to names
        }
        try {
            if (this.horizonEffect.is(other) || other.is(this.horizonEffect)) return true;
        } catch (Throwable ignored) {
            // fall through to names
        }
        String mine = horizon$effectName(this.horizonEffect);
        String theirs = horizon$effectName(other);
        return !mine.isEmpty() && mine.equals(theirs);
    }

    public String getDescriptionId() {
        String name = horizon$effectName(this.horizonEffect);
        return name.isEmpty() ? "effect.unknown" : "effect." + name.replace(':', '.');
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

    @Override
    public int compareTo(MobEffectInstance other) {
        if (other == null) return 0;
        int byAmplifier = Integer.compare(this.horizonAmplifier, other.horizonAmplifier);
        if (byAmplifier != 0) return byAmplifier;
        return Integer.compare(this.horizonDuration, other.horizonDuration);
    }

    @Override
    public boolean equals(Object o) {
        if (this == o) return true;
        if (!(o instanceof MobEffectInstance other)) return false;
        return this.horizonDuration == other.horizonDuration
            && this.horizonAmplifier == other.horizonAmplifier
            && this.horizonAmbient == other.horizonAmbient
            && this.horizonVisible == other.horizonVisible
            && this.horizonShowIcon == other.horizonShowIcon
            && Objects.equals(horizon$effectName(this.horizonEffect), horizon$effectName(other.horizonEffect));
    }

    @Override
    public int hashCode() {
        return Objects.hash(horizon$effectName(this.horizonEffect), this.horizonDuration,
            this.horizonAmplifier, this.horizonAmbient, this.horizonVisible, this.horizonShowIcon);
    }

    @Override
    public String toString() {
        return "MobEffectInstance[effect=" + horizon$effectName(this.horizonEffect)
            + ",duration=" + this.horizonDuration + ",amplifier=" + this.horizonAmplifier
            + ",ambient=" + this.horizonAmbient + ",visible=" + this.horizonVisible
            + ",showIcon=" + this.horizonShowIcon + "]";
    }
}
