package dev.horizon.facade;

import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.util.ArrayList;
import java.util.Collections;
import java.util.IdentityHashMap;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.function.Function;
import java.util.stream.Stream;
import com.mojang.datafixers.util.Pair;
import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import com.mojang.serialization.DynamicOps;
import net.minecraft.core.DefaultedRegistry;
import net.minecraft.core.Holder;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;

/**
 * A tiny registry backing the facade's BuiltInRegistries proxies. It answers the hand-full of Registry calls mods
 * make (get by id, keys, id lookup, iteration) from a normal map; Horizon fills the item registry from its own
 * item list through Bridge.setItems.
 *
 * The proxy's methods are intermediary names at runtime, so dispatch matches both the intermediary and Mojang
 * names (the latter keeps it usable if facade names ever match).
 */
public final class FacadeRegistry implements InvocationHandler {
    private final ResourceLocation registryName;
    private final ResourceLocation defaultId;
    private final Function<ResourceLocation, Object> fallback;
    private final Map<ResourceLocation, Object> byId = new LinkedHashMap<>();
    private final Map<Object, ResourceLocation> byValue = new IdentityHashMap<>();
    private final Map<Integer, Object> byIndex = new LinkedHashMap<>();
    private final Map<Object, Holder.Reference<Object>> holders = new IdentityHashMap<>();
    private final Map<ResourceLocation, Holder.Reference<Object>> fallbackHolders = new LinkedHashMap<>();
    private int nextIndex;
    private final Object proxy;

    @SuppressWarnings({"unchecked", "rawtypes"})
    public FacadeRegistry(String registry, String defaultKey) {
        this(registry, defaultKey, null);
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    public FacadeRegistry(String registry, String defaultKey, Function<ResourceLocation, Object> fallback) {
        this.registryName = ResourceLocation.fromNamespaceAndPath("minecraft", registry);
        this.defaultId = ResourceLocation.tryParse(defaultKey);
        this.fallback = fallback;
        this.proxy = Proxy.newProxyInstance(
            DefaultedRegistry.class.getClassLoader(),
            new Class<?>[]{DefaultedRegistry.class},
            this);
    }

    private Holder.Reference<Object> fallbackHolder(ResourceLocation id) {
        if (id == null || this.fallback == null) return null;
        Holder.Reference<Object> cached = this.fallbackHolders.get(id);
        if (cached != null) return cached;
        Object value = this.fallback.apply(id);
        if (value == null) return null;
        if (this.byId.get(id) == value) {
            Holder.Reference<Object> h = this.holder(value);
            if (h != null) this.fallbackHolders.put(id, h);
            return h;
        }
        Holder.Reference<Object> h = new Holder.Reference<>(keyFor(id), value);
        this.fallbackHolders.put(id, h);
        this.holders.put(value, h);
        this.byValue.put(value, id);
        return h;
    }

    private Object valueOrFallback(ResourceLocation id) {
        Object value = this.byId.get(id);
        if (value != null) return value;
        Holder.Reference<Object> fb = this.fallbackHolder(id);
        return fb != null ? fb.value() : null;
    }

    private Holder.Reference<Object> holderFor(ResourceLocation id, Object value) {
        if (value == null) return null;
        if (this.byValue.containsKey(value)) return this.holder(value);
        return id != null ? new Holder.Reference<>(keyFor(id), value) : this.holder(value);
    }

    public Object proxy() { return this.proxy; }

    public void put(ResourceLocation id, Object value) {
        if (id == null || value == null) return;
        Object old = this.byId.put(id, value);
        if (old != null) {
            this.byValue.remove(old);
            this.holders.remove(old);
        }
        this.byValue.put(value, id);
        int index;
        if (value instanceof net.minecraft.world.item.Item item && item.horizonIndex >= 0) {
            index = item.horizonIndex;
        } else {
            index = this.nextIndex++;
            while (this.byIndex.containsKey(index)) index = this.nextIndex++;
        }
        this.byIndex.put(index, value);
        this.holders.put(value, new Holder.Reference<>(keyFor(id), value));
    }

    public void clear() {
        this.byId.clear();
        this.byValue.clear();
        this.byIndex.clear();
        this.holders.clear();
        this.fallbackHolders.clear();
        this.nextIndex = 0;
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private ResourceKey keyFor(ResourceLocation id) {
        return ResourceKey.create(ResourceKey.createRegistryKey(this.registryName), id);
    }

    private Holder.Reference<Object> holder(Object value) {
        if (value == null) return null;
        return this.holders.computeIfAbsent(value, v -> {
            ResourceLocation id = this.byValue.get(v);
            if (id == null) id = this.defaultId;
            return new Holder.Reference<>(keyFor(id), v);
        });
    }

    private Object lookup(Object value) {
        if (value == null) return null;
        if (value instanceof Holder<?> ref) return ref.value();
        return value;
    }

    private Codec<Object> horizon$byNameCodec() {
        return new Codec<Object>() {
            @Override public <T> DataResult<Pair<Object, T>> decode(DynamicOps<T> ops, T input) {
                ResourceLocation id = ResourceLocation.CODEC.parse(ops, input).result().orElse(null);
                if (id == null) return DataResult.error(() -> "Invalid resource location");
                Object value = FacadeRegistry.this.valueOrFallback(id);
                if (value == null) {
                    return DataResult.error(() -> "Unknown registry key in " + FacadeRegistry.this.registryName + ": " + id);
                }
                return DataResult.success(Pair.<Object, T>of(value, input));
            }

            @Override public <T> DataResult<T> encode(Object input, DynamicOps<T> ops, T prefix) {
                ResourceLocation id = FacadeRegistry.this.byValue.get(FacadeRegistry.this.lookup(input));
                if (id == null) {
                    return DataResult.error(() -> "Unknown registry element in " + FacadeRegistry.this.registryName + ": " + input);
                }
                return ResourceLocation.CODEC.encode(id, ops, prefix);
            }
        };
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private Codec<Object> horizon$holderByNameCodec() {
        return new Codec<Object>() {
            @Override public <T> DataResult<Pair<Object, T>> decode(DynamicOps<T> ops, T input) {
                ResourceLocation id = ResourceLocation.CODEC.parse(ops, input).result().orElse(null);
                if (id == null) return DataResult.error(() -> "Invalid resource location");
                Object value = FacadeRegistry.this.valueOrFallback(id);
                if (value == null) {
                    return DataResult.error(() -> "Unknown registry key in " + FacadeRegistry.this.registryName + ": " + id);
                }
                Holder.Reference<Object> holder = FacadeRegistry.this.holderFor(id, value);
                if (holder == null) {
                    return DataResult.error(() -> "Unknown registry key in " + FacadeRegistry.this.registryName + ": " + id);
                }
                return DataResult.success(Pair.<Object, T>of(holder, input));
            }

            @Override public <T> DataResult<T> encode(Object input, DynamicOps<T> ops, T prefix) {
                ResourceLocation id = null;
                if (input instanceof Holder<?> holder) {
                    id = holder.unwrapKey().map(key -> ((ResourceKey<?>) key).location()).orElse(null);
                    if (id == null) id = FacadeRegistry.this.byValue.get(FacadeRegistry.this.lookup(holder));
                } else {
                    id = FacadeRegistry.this.byValue.get(FacadeRegistry.this.lookup(input));
                }
                if (id == null) {
                    return DataResult.error(() -> "Unknown registry element in " + FacadeRegistry.this.registryName + ": " + input);
                }
                return ResourceLocation.CODEC.encode(id, ops, prefix);
            }
        };
    }

    @Override
    public Object invoke(Object proxy, Method method, Object[] args) {
        String name = method.getName();
        // The proxy's interface is the facade (intermediary names): normalize to the Mojang names below.
        name = switch (name) {
            case "method_10223", "method_40265", "method_46746" -> "get";
            case "method_17966", "method_31189" -> "getOptional";
            case "method_63535", "method_29107", "method_31140" -> "getValue";
            case "method_10221" -> "getKey";
            case "method_29113" -> "getResourceKey";
            case "method_10137" -> "getDefaultKey";
            case "method_10250", "method_35842" -> "containsKey";
            case "method_10206" -> "getId";
            case "method_10200" -> "byId";
            case "method_10204" -> "size";
            case "method_10220" -> "stream";
            case "method_10235" -> "keySet";
            case "method_42021" -> "registryKeySet";
            case "method_29722" -> "entrySet";
            case "method_60385" -> "getAny";
            case "method_46747" -> "getOrThrow";
            case "method_47983" -> "wrapAsHolder";
            case "method_40269" -> "createIntrusiveHolder";
            case "method_40276" -> "freeze";
            case "method_46765" -> "key";
            case "method_40286" -> "getTagOrEmpty";
            case "method_40272" -> "getTags";
            case "method_42017" -> "listElements";
            case "method_46754" -> "listElementIds";
            case "method_42020" -> "listTags";
            case "method_46755" -> "listTagIds";
            case "method_10240" -> "getRandom";
            case "method_56159" -> "getRandomElementOf";
            case "method_46766" -> "registryLifecycle";
            case "method_46767" -> "canSerializeIn";
            case "method_46733" -> "getTag";
            case "method_39673" -> "byNameCodec";
            case "method_40294" -> "holderByNameCodec";
            default -> name;
        };
        int argc = args == null ? 0 : args.length;
        Object a0 = argc > 0 ? args[0] : null;
        switch (name) {
            case "equals": return proxy == a0;
            case "hashCode": return System.identityHashCode(proxy);
            case "toString": return "FacadeRegistry[" + this.registryName + "]";
            case "iterator": return new ArrayList<>(this.byId.values()).iterator();
            case "get": {
                if (a0 instanceof ResourceLocation id) return Optional.ofNullable(holderFor(id, valueOrFallback(id)));
                if (a0 instanceof Integer i) return Optional.ofNullable(holder(this.byIndex.get(i)));
                if (a0 instanceof ResourceKey<?> key) return Optional.ofNullable(holderFor(key.location(), valueOrFallback(key.location())));
                return Optional.empty();
            }
            case "getOptional": {
                if (a0 instanceof ResourceLocation id) return Optional.ofNullable(this.valueOrFallback(id));
                if (a0 instanceof ResourceKey<?> key) return Optional.ofNullable(this.valueOrFallback(key.location()));
                return Optional.empty();
            }
            case "getValue": {
                if (a0 instanceof ResourceLocation id) {
                    Object v = this.valueOrFallback(id);
                    return v != null ? v : this.byId.get(this.defaultId);
                }
                if (a0 instanceof ResourceKey<?> key) return this.valueOrFallback(key.location());
                return null;
            }
            case "getKey": {
                Object v = lookup(a0);
                ResourceLocation id = this.byValue.get(v);
                return id != null ? id : this.defaultId;
            }
            case "getResourceKey": {
                ResourceLocation id = this.byValue.get(lookup(a0));
                return id == null ? Optional.empty() : Optional.of(keyFor(id));
            }
            case "getDefaultKey": return this.defaultId;
            case "containsKey": {
                if (a0 instanceof ResourceLocation id) return this.byId.containsKey(id);
                if (a0 instanceof ResourceKey<?> key) return this.byId.containsKey(key.location());
                return false;
            }
            case "getId": {
                Object v = lookup(a0);
                if (v instanceof net.minecraft.world.item.Item item && item.horizonIndex >= 0) return item.horizonIndex;
                for (Map.Entry<Integer, Object> e : this.byIndex.entrySet()) if (e.getValue() == v) return e.getKey();
                return -1;
            }
            case "byId": return a0 instanceof Integer i ? this.byIndex.get(i) : null;
            case "size": return this.byId.size();
            case "stream": return this.byId.values().stream();
            case "keySet": return new LinkedHashSet<>(this.byId.keySet());
            case "registryKeySet": {
                Set<ResourceKey<Object>> keys = new LinkedHashSet<>();
                for (ResourceLocation id : this.byId.keySet()) keys.add(keyFor(id));
                return keys;
            }
            case "entrySet": {
                Set<Map.Entry<ResourceKey<Object>, Object>> entries = new LinkedHashSet<>();
                for (Map.Entry<ResourceLocation, Object> e : this.byId.entrySet()) {
                    entries.add(Map.entry((ResourceKey<Object>) keyFor(e.getKey()), e.getValue()));
                }
                return entries;
            }
            case "getAny": {
                for (Object v : this.byId.values()) return Optional.ofNullable(holder(v));
                return Optional.empty();
            }
            case "getOrThrow": {
                if (a0 instanceof ResourceKey<?> key) {
                    Holder.Reference<Object> h = holderFor(key.location(), valueOrFallback(key.location()));
                    if (h != null) return h;
                    throw new IllegalStateException("Missing " + this.registryName + " element " + key.location());
                }
                if (a0 instanceof ResourceLocation id) {
                    Holder.Reference<Object> h = holderFor(id, valueOrFallback(id));
                    if (h != null) return h;
                    throw new IllegalStateException("Missing " + this.registryName + " element " + id);
                }
                return null;
            }
            case "wrapAsHolder": return holder(lookup(a0));
            case "createIntrusiveHolder": return holder(lookup(a0));
            case "freeze": return proxy;
            case "key": return keyFor(this.defaultId);
            case "getTagOrEmpty": return List.of();
            case "getTag": return Optional.empty();
            case "getTags": case "listTags": case "listTagIds": return Stream.empty();
            case "listElements": return this.byId.values().stream().map(this::holder);
            case "listElementIds": return this.byId.keySet().stream().map(this::keyFor);
            case "getRandom": return this.byId.isEmpty() ? Optional.empty() : Optional.ofNullable(holder(this.byId.values().iterator().next()));
            case "getRandomElementOf": return Optional.empty();
            case "registryLifecycle": return com.mojang.serialization.Lifecycle.stable();
            case "canSerializeIn": return true;
            case "byNameCodec": return this.horizon$byNameCodec();
            case "holderByNameCodec": return this.horizon$holderByNameCodec();
        }
        // Unknown calls return a harmless default so a mod probing an unimplemented registry method does not crash.
        Class<?> rt = method.getReturnType();
        if (rt == boolean.class) return false;
        if (rt == int.class) return 0;
        if (rt == long.class) return 0L;
        if (rt == float.class) return 0F;
        if (rt == double.class) return 0D;
        if (rt == Optional.class) return Optional.empty();
        if (rt == Stream.class) return Stream.empty();
        if (rt == Set.class) return Collections.emptySet();
        if (rt == List.class) return List.of();
        if (Iterator.class.isAssignableFrom(rt)) return Collections.emptyIterator();
        return null;
    }
}
