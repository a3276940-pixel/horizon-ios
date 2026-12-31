package net.minecraft.world.level.block.state;

import com.mojang.serialization.MapCodec;
import it.unimi.dsi.fastutil.objects.Reference2ObjectArrayMap;
import java.util.Collection;
import java.util.Map;
import java.util.Optional;
import net.minecraft.world.level.block.state.properties.Property;

/**
 * FACADE StateHolder: the owner + property map base of BlockState/FluidState. BlockStateBase and
 * FluidState carry the real data on their own subclasses; this base keeps the generic API and a
 * usable equals/hashCode (vanilla's equals compares owner and values, and validates the state).
 */
public abstract class StateHolder<O, S> {
    protected final O owner;
    protected final Reference2ObjectArrayMap<Property<?>, Comparable<?>> values;
    protected final MapCodec<S> propertyCodec;

    protected StateHolder(O owner, Reference2ObjectArrayMap<Property<?>, Comparable<?>> values, MapCodec<S> propertyCodec) {
        this.owner = owner;
        this.values = values != null ? values : new Reference2ObjectArrayMap<>();
        this.propertyCodec = propertyCodec;
    }

    protected StateHolder() {
        this.owner = null;
        this.values = new Reference2ObjectArrayMap<>();
        this.propertyCodec = null;
    }

    public Collection<Property<?>> getProperties() {
        return this.values.keySet();
    }

    public boolean hasProperty(Property<?> property) {
        return property != null && this.values.containsKey(property);
    }

    @SuppressWarnings("unchecked")
    public <T extends Comparable<T>> T getValue(Property<T> property) {
        Comparable<?> v = this.values.get(property);
        return v != null ? (T) v : null;
    }

    public <T extends Comparable<T>> Optional<T> getOptionalValue(Property<T> property) {
        return Optional.ofNullable(this.getValue(property));
    }

    public <T extends Comparable<T>> T getValueOrElse(Property<T> property, T fallback) {
        T v = this.getValue(property);
        return v != null ? v : fallback;
    }

    @SuppressWarnings("unchecked")
    public <T extends Comparable<T>, V extends T> S setValue(Property<T> property, V value) {
        return (S) this;
    }

    public Map<Property<?>, Comparable<?>> getValues() {
        return this.values;
    }

    @Override public boolean equals(Object o) {
        if (this == o) return true;
        if (!(o instanceof StateHolder<?, ?> other)) return false;
        return java.util.Objects.equals(this.owner, other.owner) && this.values.equals(other.values);
    }

    @Override public int hashCode() {
        return java.util.Objects.hashCode(this.owner) * 31 + this.values.hashCode();
    }

    @Override public String toString() {
        return String.valueOf(this.owner) + this.values;
    }
}
