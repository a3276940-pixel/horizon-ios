package net.minecraft.world.level.block.state.properties;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import java.util.function.Function;
import net.minecraft.util.StringRepresentable;

/**
 * FACADE EnumProperty: the enum-valued properties in the world snapshot. Values are parsed to the real
 * facade enum constant when its class is known (the BlockStateProperties constants and the common
 * {@code facing}/{@code axis}/{@code half}/{@code face}/{@code type} properties); otherwise values stay
 * strings and callers should treat properties as approximated (see docs/java-mod-host.md).
 */
public class EnumProperty extends Property {
    private final List<Comparable<?>> values;
    private final Map<String, Comparable<?>> byName;
    private final Function<String, Comparable<?>> parser;

    private EnumProperty(String name, List<Comparable<?>> values, Class<?> valueClass,
                         Function<String, Comparable<?>> parser) {
        super(name, (Class) (valueClass != null ? valueClass : Comparable.class));
        this.values = List.copyOf(values);
        this.byName = new LinkedHashMap<>();
        for (Comparable<?> v : values) {
            this.byName.put(nameOf(v), v);
            if (v instanceof Enum<?> e) this.byName.putIfAbsent(e.name(), v);
        }
        this.parser = parser;
    }

    private static String nameOf(Object value) {
        if (value instanceof StringRepresentable sr) return sr.getSerializedName();
        if (value instanceof Enum<?> e) return e.name().toLowerCase(Locale.ROOT);
        return String.valueOf(value);
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    public static EnumProperty create(String name, Class enumClass) {
        return create(name, enumClass, (java.util.function.Predicate) null);
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    public static EnumProperty create(String name, Class enumClass, java.util.function.Predicate allowed) {
        List<Comparable<?>> values = new ArrayList<>();
        if (enumClass != null && enumClass.isEnum()) {
            for (Object c : enumClass.getEnumConstants()) {
                if (allowed == null || allowed.test(c)) values.add((Comparable<?>) c);
            }
        }
        Function<String, Comparable<?>> parser = raw -> {
            for (Comparable<?> v : values) {
                if (nameOf(v).equals(raw)) return v;
            }
            return raw;
        };
        return new EnumProperty(name, values, enumClass, parser);
    }

    public static EnumProperty create(String name, Class enumClass, Object... allowed) {
        return create(name, enumClass, List.of(allowed));
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    public static EnumProperty create(String name, Class enumClass, List allowed) {
        return new EnumProperty(name, (List) allowed, enumClass, null);
    }

    /** Horizon: an enum-valued property with a value parser (possibly returning strings). */
    public static EnumProperty fromParser(String name, List<?> possible,
                                          Function<String, Comparable<?>> parser) {
        Class<?> cls = null;
        for (Object v : possible) {
            if (v != null) {
                cls = v.getClass();
                break;
            }
        }
        return new EnumProperty(name, new ArrayList<>((List) possible), cls, parser);
    }

    @Override
    public List getPossibleValues() {
        return this.values;
    }

    @Override
    public String getName(Comparable value) {
        return nameOf(value);
    }

    @Override
    public Optional getValue(String raw) {
        Comparable<?> v = lookup(raw);
        return Optional.ofNullable(v);
    }

    private Comparable<?> lookup(String raw) {
        if (raw == null) return null;
        Comparable<?> exact = this.byName.get(raw);
        if (exact != null) return exact;
        if (this.parser != null) return this.parser.apply(raw);
        return raw;
    }

    @Override
    public int getInternalIndex(Comparable value) {
        return this.values.indexOf(value);
    }

    @Override
    public Comparable<?> horizonParse(String raw) {
        return lookup(raw);
    }

    @Override
    public boolean equals(Object o) {
        return o instanceof EnumProperty other && super.equals(o)
            && this.values.equals(other.values);
    }

    @Override
    public int generateHashCode() {
        return super.hashCode() * 31 + this.values.hashCode();
    }
}
