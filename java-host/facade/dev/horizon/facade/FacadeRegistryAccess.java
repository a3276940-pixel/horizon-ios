package dev.horizon.facade;

import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.util.Collections;
import java.util.Iterator;
import java.util.List;
import java.util.Optional;
import java.util.Set;
import java.util.stream.Stream;
import net.minecraft.core.RegistryAccess;

/** Empty RegistryAccess for RegistryAccess.EMPTY (mods compare against it during init, e.g. Litematica). */
public final class FacadeRegistryAccess implements InvocationHandler {
    private static final FacadeRegistryAccess HANDLER = new FacadeRegistryAccess();
    private static final Object EMPTY = Proxy.newProxyInstance(
        RegistryAccess.class.getClassLoader(),
        new Class<?>[]{RegistryAccess.Frozen.class},
        HANDLER);
    private static final Object EMPTY_REGISTRY = new FacadeRegistry("dimension_type", "minecraft:overworld").proxy();
    private static final Object DIMENSION_TYPE_REGISTRY = new FacadeRegistry("dimension_type", "minecraft:overworld",
        id -> new net.minecraft.world.level.dimension.DimensionType()).proxy();
    private static final net.minecraft.resources.ResourceLocation BIOME_ID =
        net.minecraft.resources.ResourceLocation.withDefaultNamespace("worldgen/biome");
    private static final net.minecraft.resources.ResourceLocation DIMENSION_TYPE_ID =
        net.minecraft.resources.ResourceLocation.withDefaultNamespace("dimension_type");

    private FacadeRegistryAccess() {}

    public static RegistryAccess.Frozen emptyFrozen() { return (RegistryAccess.Frozen) EMPTY; }

    @Override
    public Object invoke(Object proxy, Method method, Object[] args) {
        String name = method.getName();
        Object a0 = args != null && args.length > 0 ? args[0] : null;
        switch (name) {
            case "equals": return proxy == a0;
            case "hashCode": return System.identityHashCode(proxy);
            case "toString": return "HorizonRegistryAccess(empty)";
            case "freeze": return proxy;
            case "lookup": case "method_46759":
            case "get": case "method_58561":
                if (a0 instanceof net.minecraft.resources.ResourceKey<?> key) {
                    if (BIOME_ID.equals(key.location())) {
                        return Optional.of(net.minecraft.core.registries.BuiltInRegistries.BIOME);
                    }
                    if (DIMENSION_TYPE_ID.equals(key.location())) {
                        return Optional.of(DIMENSION_TYPE_REGISTRY);
                    }
                }
                return Optional.empty();
            case "lookupOrThrow": case "method_30530": case "method_46762": case "method_46751":
                if (a0 instanceof net.minecraft.resources.ResourceKey<?> key) {
                    if (BIOME_ID.equals(key.location())) {
                        return net.minecraft.core.registries.BuiltInRegistries.BIOME;
                    }
                    if (DIMENSION_TYPE_ID.equals(key.location())) {
                        return DIMENSION_TYPE_REGISTRY;
                    }
                }
                return EMPTY_REGISTRY;
            case "getOrThrow": case "method_66874": case "method_46747":
                return null;
            case "listElements": case "method_42017":
            case "listTags": case "method_42020":
            case "listRegistryKeys": case "method_55282":
            case "registries": case "method_40311":
            case "listRegistries": case "method_62678":
            case "listElementIds": case "method_46754":
            case "listTagIds": case "method_46755":
                return Stream.empty();
            case "canSerializeIn": case "method_46767": return true;
            case "createSerializationContext": case "method_57093":
                if (a0 instanceof com.mojang.serialization.DynamicOps<?> ops) {
                    return net.minecraft.resources.RegistryOps.create(ops, (net.minecraft.core.HolderLookup.Provider) proxy);
                }
                return null;
        }
        Class<?> rt = method.getReturnType();
        if (rt == boolean.class) return false;
        if (rt == int.class) return 0;
        if (rt == Optional.class) return Optional.empty();
        if (rt == Stream.class) return Stream.empty();
        if (rt == Set.class) return Collections.emptySet();
        if (rt == List.class) return List.of();
        if (Iterator.class.isAssignableFrom(rt)) return Collections.emptyIterator();
        return null;
    }
}
