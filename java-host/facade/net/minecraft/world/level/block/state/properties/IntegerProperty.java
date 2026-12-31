package net.minecraft.world.level.block.state.properties;

import java.util.ArrayList;
import java.util.List;
import java.util.Optional;

/** FACADE IntegerProperty: a named integer property carried by the world snapshot. */
public final class IntegerProperty extends Property<Integer> {
    private final int min;
    private final int max;

    private IntegerProperty(String name, int min, int max) {
        super(name, Integer.class);
        this.min = min;
        this.max = max;
    }

    public static IntegerProperty create(String name, int min, int max) {
        return new IntegerProperty(name, min, max);
    }

    @Override
    public List<Integer> getPossibleValues() {
        List<Integer> values = new ArrayList<>(Math.max(0, this.max - this.min + 1));
        for (int i = this.min; i <= this.max; i++) values.add(i);
        return values;
    }

    @Override
    public String getName(Integer value) {
        return Integer.toString(value);
    }

    @Override
    public Optional<Integer> getValue(String name) {
        try {
            int v = Integer.parseInt(name);
            return v < this.min || v > this.max ? Optional.empty() : Optional.of(v);
        } catch (NumberFormatException e) {
            return Optional.empty();
        }
    }

    @Override
    public int getInternalIndex(Integer value) {
        return value - this.min;
    }

    @Override
    public Comparable<?> horizonParse(String raw) {
        try {
            return Integer.valueOf(raw.trim());
        } catch (NumberFormatException e) {
            return raw;
        }
    }

    @Override
    public boolean equals(Object o) {
        return o instanceof IntegerProperty other && super.equals(o)
            && this.min == other.min && this.max == other.max;
    }

    @Override
    public int generateHashCode() {
        return super.hashCode() * 31 + this.min * 17 + this.max;
    }
}
