package net.minecraft.core.component;

import java.util.Iterator;
import java.util.Set;

/** FACADE DataComponentMap: Horizon-backed component view; the spike only has the empty map. */
public interface DataComponentMap extends Iterable<TypedDataComponent<?>> {
    DataComponentMap EMPTY = new DataComponentMap() {
        @Override public <T> T get(DataComponentType<? extends T> type) { return null; }
        @Override public Set<DataComponentType<?>> keySet() { return Set.of(); }
        @Override public Iterator<TypedDataComponent<?>> iterator() { return java.util.Collections.emptyIterator(); }
    };
    <T> T get(DataComponentType<? extends T> type);
    Set<DataComponentType<?>> keySet();
    default boolean has(DataComponentType<?> type) { return this.get(type) != null; }
    default int size() { return this.keySet().size(); }
    default boolean isEmpty() { return this.size() == 0; }
}
