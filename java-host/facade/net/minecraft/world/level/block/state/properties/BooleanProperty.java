package net.minecraft.world.level.block.state.properties;

import java.util.List;
import java.util.Optional;

/** FACADE BooleanProperty: a named boolean property carried by the world snapshot. */
public final class BooleanProperty extends Property<Boolean> {
    public static final BooleanProperty TRUE = new BooleanProperty("true");
    public static final BooleanProperty FALSE = new BooleanProperty("false");

    private BooleanProperty(String name) {
        super(name, Boolean.class);
    }

    public static BooleanProperty create(String name) {
        return new BooleanProperty(name);
    }

    @Override
    public List<Boolean> getPossibleValues() {
        return List.of(Boolean.FALSE, Boolean.TRUE);
    }

    @Override
    public String getName(Boolean value) {
        return value ? "true" : "false";
    }

    @Override
    public Optional<Boolean> getValue(String name) {
        if (name.equalsIgnoreCase("true")) return Optional.of(Boolean.TRUE);
        if (name.equalsIgnoreCase("false")) return Optional.of(Boolean.FALSE);
        return Optional.empty();
    }

    @Override
    public int getInternalIndex(Boolean value) {
        return value ? 1 : 0;
    }

    @Override
    public Comparable<?> horizonParse(String raw) {
        return Boolean.valueOf("true".equalsIgnoreCase(raw));
    }
}
