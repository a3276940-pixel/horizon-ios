package net.minecraft.core.component;

import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import com.mojang.serialization.DynamicOps;
import com.mojang.datafixers.util.Pair;
import dev.horizon.facade.HorizonNbt;
import java.util.ArrayList;
import java.util.Collections;
import java.util.IdentityHashMap;
import java.util.Iterator;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Predicate;
import java.util.stream.Stream;
import net.minecraft.nbt.CompoundTag;

/**
 * FACADE DataComponentMap: an immutable-by-convention component view (prototype defaults plus overrides),
 * backed by identity-keyed component types. Vanilla 1.21.5 default methods (stream/filter/composite) are
 * implemented so mods can iterate and query components safely.
 */
public interface DataComponentMap extends DataComponentGetter, Iterable<TypedDataComponent<?>> {
    DataComponentMap EMPTY = new EmptyMap();

    /**
     * Vanilla's Codec field, lazily bridging to the facade's {@code components} NBT shape through
     * {@link HorizonNbt}. It touches no component codecs until actually used.
     */
    Codec<DataComponentMap> CODEC = new MapCodec();

    @SuppressWarnings({"unchecked", "rawtypes"})
    static Object horizon$decodeUnchecked(DataComponentType<?> type, DynamicOps ops, Object value) {
        try {
            Codec codec = type == null ? null : type.codec();
            if (codec == null) return null;
            return codec.parse(ops, value).result().orElse(null);
        } catch (Throwable ignored) {
            return null;
        }
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    static <T> T horizon$encodeUnchecked(DataComponentType<?> type, Object value, DynamicOps<T> ops) {
        try {
            Codec codec = type == null ? null : type.codec();
            if (codec == null) return null;
            Object encoded = codec.encodeStart(ops, value).result().orElse(null);
            return (T) encoded;
        } catch (Throwable ignored) {
            return null;
        }
    }

    static Codec<DataComponentMap> makeCodec(Codec<DataComponentType<?>> typeCodec) {
        return CODEC;
    }

    static Codec<DataComponentMap> makeCodecFromMap(Codec<? extends Map<? extends DataComponentType<?>, ?>> mapCodec) {
        return CODEC;
    }

    static DataComponentMap composite(DataComponentMap prototype, DataComponentMap overrides) {
        DataComponentMap base = prototype != null ? prototype : EMPTY;
        DataComponentMap over = overrides != null ? overrides : EMPTY;
        if (over.isEmpty()) return base;
        if (base.isEmpty()) return over;
        return new CompositeMap(base, over);
    }

    static Builder builder() {
        return new Builder();
    }

    <T> T get(DataComponentType<? extends T> type);

    Set<DataComponentType<?>> keySet();

    default boolean has(DataComponentType<?> type) {
        return type != null && this.get(type) != null;
    }

    @Override
    default Iterator<TypedDataComponent<?>> iterator() {
        return new MapIterator(this, this.keySet().iterator());
    }

    default Stream<TypedDataComponent<?>> stream() {
        List<TypedDataComponent<?>> list = new ArrayList<>();
        for (TypedDataComponent<?> component : this) {
            if (component != null && component.value() != null) list.add(component);
        }
        return list.stream();
    }

    default int size() {
        return this.keySet().size();
    }

    default boolean isEmpty() {
        return this.size() == 0;
    }

    default DataComponentMap filter(Predicate<DataComponentType<?>> predicate) {
        if (predicate == null) return this;
        if (this.isEmpty()) return EMPTY;
        return new FilteredMap(this, predicate);
    }

    final class Builder {
        private final Map<DataComponentType<?>, Object> map = new IdentityHashMap<>();

        public Builder() {}

        public <T> Builder set(DataComponentType<T> type, T value) {
            if (type == null) return this;
            if (value == null) this.map.remove(type);
            else this.map.put(type, value);
            return this;
        }

        public Builder setUnchecked(DataComponentType<?> type, Object value) {
            if (type == null) return this;
            if (value == null) this.map.remove(type);
            else this.map.put(type, value);
            return this;
        }

        public Builder addAll(DataComponentMap components) {
            if (components != null) {
                for (TypedDataComponent<?> component : components) {
                    if (component != null && component.type() != null && component.value() != null) {
                        this.setUnchecked(component.type(), component.value());
                    }
                }
            }
            return this;
        }

        public DataComponentMap build() {
            if (this.map.isEmpty()) return EMPTY;
            Map<DataComponentType<?>, Object> snapshot = new IdentityHashMap<>(this.map);
            return new BuiltMap(snapshot);
        }
    }

    // Named public helpers: inner classes of remapped facade classes must be accessible across packages.
    final class EmptyMap implements DataComponentMap {
        public EmptyMap() {}
        @Override public <T> T get(DataComponentType<? extends T> type) { return null; }
        @Override public Set<DataComponentType<?>> keySet() { return Set.of(); }
        @Override public Iterator<TypedDataComponent<?>> iterator() { return Collections.emptyIterator(); }
        @Override public Stream<TypedDataComponent<?>> stream() { return Stream.empty(); }
        @Override public boolean has(DataComponentType<?> type) { return false; }
        @Override public int size() { return 0; }
        @Override public boolean isEmpty() { return true; }
    }

    final class MapCodec implements Codec<DataComponentMap> {
        public MapCodec() {}

        @Override
        public <T> DataResult<Pair<DataComponentMap, T>> decode(DynamicOps<T> ops, T input) {
            try {
                if (!(input instanceof CompoundTag tag)) {
                    if (input instanceof net.minecraft.nbt.Tag) {
                        return DataResult.success(Pair.<DataComponentMap, T>of(DataComponentMap.EMPTY, input));
                    }
                    return DataResult.error(() -> "Expected an NBT compound for a component map");
                }
                CompoundTag wrapper = new CompoundTag();
                if (tag.contains("components")) {
                    return DataResult.success(Pair.<DataComponentMap, T>of(HorizonNbt.getComponents(tag), input));
                }
                wrapper.put("components", tag);
                return DataResult.success(Pair.<DataComponentMap, T>of(HorizonNbt.getComponents(wrapper), input));
            } catch (Throwable t) {
                return DataResult.error(() -> "Failed to decode components: " + t);
            }
        }

        @SuppressWarnings("unchecked")
        @Override
        public <T> DataResult<T> encode(DataComponentMap input, DynamicOps<T> ops, T prefix) {
            try {
                CompoundTag tag = new CompoundTag();
                HorizonNbt.putComponents(tag, input);
                CompoundTag components = tag.getCompoundOrEmpty("components");
                return DataResult.success((T) (Object) components);
            } catch (Throwable t) {
                return DataResult.error(() -> "Failed to encode components: " + t);
            }
        }
    }

    final class CompositeMap implements DataComponentMap {
        private final DataComponentMap base;
        private final DataComponentMap over;

        public CompositeMap(DataComponentMap base, DataComponentMap over) {
            this.base = base;
            this.over = over;
        }

        @Override
        public <T> T get(DataComponentType<? extends T> type) {
            if (type == null) return null;
            T value = this.over.get(type);
            return value != null ? value : this.base.get(type);
        }

        @Override
        public boolean has(DataComponentType<?> type) {
            return type != null && (this.over.has(type) || this.base.has(type));
        }

        @Override
        public Set<DataComponentType<?>> keySet() {
            Set<DataComponentType<?>> keys = Collections.newSetFromMap(new IdentityHashMap<DataComponentType<?>, Boolean>());
            keys.addAll(this.base.keySet());
            keys.addAll(this.over.keySet());
            return Collections.unmodifiableSet(keys);
        }
    }

    final class MapIterator implements Iterator<TypedDataComponent<?>> {
        private final DataComponentMap map;
        private final Iterator<DataComponentType<?>> iterator;

        public MapIterator(DataComponentMap map, Iterator<DataComponentType<?>> iterator) {
            this.map = map;
            this.iterator = iterator;
        }

        @Override public boolean hasNext() { return this.iterator.hasNext(); }

        @Override
        public TypedDataComponent<?> next() {
            DataComponentType<?> type = this.iterator.next();
            Object value = this.map.get(type);
            return TypedDataComponent.createUnchecked(type, value);
        }
    }

    final class FilteredMap implements DataComponentMap {
        private final DataComponentMap map;
        private final Predicate<DataComponentType<?>> predicate;

        public FilteredMap(DataComponentMap map, Predicate<DataComponentType<?>> predicate) {
            this.map = map;
            this.predicate = predicate;
        }

        @Override
        public <T> T get(DataComponentType<? extends T> type) {
            return type != null && this.predicate.test(type) ? this.map.get(type) : null;
        }

        @Override
        public Set<DataComponentType<?>> keySet() {
            Set<DataComponentType<?>> keys = Collections.newSetFromMap(new IdentityHashMap<DataComponentType<?>, Boolean>());
            for (DataComponentType<?> type : this.map.keySet()) {
                if (type != null && this.predicate.test(type)) keys.add(type);
            }
            return Collections.unmodifiableSet(keys);
        }
    }

    final class BuiltMap implements DataComponentMap {
        private final Map<DataComponentType<?>, Object> snapshot;

        public BuiltMap(Map<DataComponentType<?>, Object> snapshot) {
            this.snapshot = snapshot;
        }

        @SuppressWarnings("unchecked")
        @Override
        public <T> T get(DataComponentType<? extends T> type) {
            return type == null ? null : (T) this.snapshot.get(type);
        }

        @Override
        public boolean has(DataComponentType<?> type) {
            return type != null && this.snapshot.containsKey(type);
        }

        @Override
        public Set<DataComponentType<?>> keySet() {
            return Collections.unmodifiableSet(new LinkedHashSet<>(this.snapshot.keySet()));
        }

        @Override
        public int size() {
            return this.snapshot.size();
        }

        @Override
        public boolean isEmpty() {
            return this.snapshot.isEmpty();
        }

        @Override
        public String toString() {
            return "DataComponentMap" + this.snapshot;
        }
    }
}
