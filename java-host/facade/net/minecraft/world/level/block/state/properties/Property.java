package net.minecraft.world.level.block.state.properties;

import java.util.List;
import java.util.Optional;
import java.util.stream.Stream;
import net.minecraft.world.level.block.state.StateHolder;

/**
 * FACADE Property: the property metadata carried by the facade's world snapshot states. Presence, name
 * and typed values (boolean/integer/enum names) are backed; codecs are not. Extra {@code horizon*}
 * methods are facade-only helpers.
 */
public abstract class Property<T extends Comparable<T>> {
    private final String name;
    private final Class<T> valueClass;

    protected Property(String name, Class<T> valueClass) {
        this.name = name;
        this.valueClass = valueClass;
    }

    public Value<T> value(T value) {
        return new Value<>(this, value);
    }

    public Value<T> value(StateHolder<?, ?> holder) {
        return new Value<>(this, holder.getValue(this));
    }

    public Stream<Value<T>> getAllValues() {
        return this.getPossibleValues().stream().map(this::value);
    }

    public String getName() {
        return this.name;
    }

    public Class<T> getValueClass() {
        return this.valueClass;
    }

    public abstract List<T> getPossibleValues();

    public abstract String getName(T value);

    public abstract Optional<T> getValue(String name);

    public abstract int getInternalIndex(T value);

    /** Horizon: the typed value of a serialized property string. */
    public Comparable<?> horizonParse(String raw) {
        return raw;
    }

    @Override
    public String toString() {
        return this.name + "=" + this.getPossibleValues();
    }

    @Override
    public boolean equals(Object o) {
        return o instanceof Property<?> other && this.name.equals(other.name)
            && this.valueClass == other.valueClass;
    }

    @Override
    public int hashCode() {
        return this.name.hashCode() * 31 + this.valueClass.hashCode();
    }

    public int generateHashCode() {
        return this.hashCode();
    }

    /** Property.Value (a vanilla record): one property's value. */
    public record Value<T extends Comparable<T>>(Property<T> property, T value) {
        @Override
        public String toString() {
            return this.property.getName() + "=" + this.property.getName(this.value);
        }
    }
}
