package net.minecraft.core.component;

/**
 * FACADE DataComponentGetter: read access to a component holder. Mirrors vanilla 1.21.5's interface so
 * generic mod code can read components through stacks, block entities or maps.
 */
public interface DataComponentGetter {
    <T> T get(DataComponentType<? extends T> type);

    default <T> T getOrDefault(DataComponentType<? extends T> type, T fallback) {
        T value = this.get(type);
        return value != null ? value : fallback;
    }

    default <T> TypedDataComponent<T> getTyped(DataComponentType<T> type) {
        T value = this.get(type);
        return value != null ? TypedDataComponent.createUnchecked(type, value) : null;
    }
}
