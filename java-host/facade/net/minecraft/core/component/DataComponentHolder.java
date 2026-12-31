package net.minecraft.core.component;

import java.util.stream.Stream;

/**
 * FACADE DataComponentHolder: a holder backed by a {@link DataComponentMap}, as vanilla's ItemStack,
 * BlockEntity and Entity implementations are.
 */
public interface DataComponentHolder extends DataComponentGetter {
    DataComponentMap getComponents();

    @Override
    default <T> T get(DataComponentType<? extends T> type) {
        DataComponentMap components = this.getComponents();
        return components == null ? null : components.get(type);
    }

    @Override
    default <T> T getOrDefault(DataComponentType<? extends T> type, T fallback) {
        T value = this.get(type);
        return value != null ? value : fallback;
    }

    @SuppressWarnings("unchecked")
    default <T> Stream<T> getAllOfType(Class<? extends T> type) {
        DataComponentMap components = this.getComponents();
        if (components == null || type == null) return Stream.empty();
        return components.stream()
            .map(component -> component.value())
            .filter(value -> type.isInstance(value))
            .map(value -> (T) type.cast(value));
    }

    default boolean has(DataComponentType<?> type) {
        DataComponentMap components = this.getComponents();
        return components != null && components.has(type);
    }
}
