package net.minecraft.util.context;

import java.util.Map;

/**
 * FACADE ContextMap: a small parameter bag used by recipe displays (SlotDisplayContext.fromLevel returns one and
 * RecipeDisplayEntry.resultItems receives one). The facade recipe displays resolve without needing parameters, so
 * an empty map is enough; the getters mirror vanilla for mods that inspect them.
 */
public class ContextMap {
    private final Map<?, ?> params;

    public ContextMap(Map<?, ?> params) {
        this.params = params == null ? Map.of() : params;
    }

    public boolean has(ContextKey key) {
        return this.params.containsKey(key);
    }

    public Object getOrThrow(ContextKey key) {
        Object value = this.params.get(key);
        if (value == null) throw new IllegalStateException("Missing context value");
        return value;
    }

    public Object getOptional(ContextKey key) {
        return this.params.get(key);
    }

    public Object getOrDefault(ContextKey key, Object defaultValue) {
        Object value = this.params.get(key);
        return value != null ? value : defaultValue;
    }
}
