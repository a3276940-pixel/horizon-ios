package net.minecraft.resources;

import com.mojang.serialization.DynamicOps;
import java.util.Optional;
import net.minecraft.core.HolderGetter;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.Registry;

/** FACADE RegistryOps: delegates all DynamicOps operations to its parent (vanilla codecs don't need registry context here). */
public class RegistryOps<T> extends DelegatingOps<T> {
    private final HolderLookup.Provider registries;

    public RegistryOps(DynamicOps<T> delegate, HolderLookup.Provider registries) {
        super(delegate);
        this.registries = registries;
    }

    public static <T> RegistryOps<T> create(DynamicOps<T> delegate, HolderLookup.Provider registries) {
        return new RegistryOps<>(delegate, registries);
    }

    public <U> RegistryOps<U> withParent(DynamicOps<U> delegate) {
        return new RegistryOps<>(delegate, this.registries);
    }

    public <E> Optional<HolderGetter<E>> getter(ResourceKey<? extends Registry<? extends E>> key) {
        return Optional.empty();
    }
}
