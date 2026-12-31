package net.minecraft.core;

import java.util.Optional;
import java.util.stream.Stream;
import net.minecraft.resources.ResourceKey;

/** FACADE RegistryAccess: an empty registry view (Horizon registries are subset-faked in BuiltInRegistries). */
public interface RegistryAccess extends HolderLookup.Provider {
    RegistryAccess.Frozen EMPTY = dev.horizon.facade.FacadeRegistryAccess.emptyFrozen();

    @Override <E> Optional<? extends HolderLookup.RegistryLookup<E>> lookup(ResourceKey<? extends Registry<? extends E>> key);

    <E> Registry<E> lookupOrThrow(ResourceKey<? extends Registry<? extends E>> key);

    @Override Stream<ResourceKey<? extends Registry<?>>> listRegistryKeys();

    @Override
    default <V> net.minecraft.resources.RegistryOps<V> createSerializationContext(com.mojang.serialization.DynamicOps<V> ops) {
        return net.minecraft.resources.RegistryOps.create(ops, this);
    }

    interface Frozen extends RegistryAccess {}
}
