package net.minecraft.commands;

import java.util.Optional;
import java.util.stream.Stream;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.Registry;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.flag.FeatureFlagSet;

/**
 * FACADE CommandBuildContext: vanilla's command-building registry view. Fabric's client command
 * registration API calls {@link #simple(HolderLookup.Provider, FeatureFlagSet)} during login; the
 * facade returns a non-null context whose registry queries are safe even when the underlying provider
 * is absent.
 */
public interface CommandBuildContext extends HolderLookup.Provider {
    FeatureFlagSet enabledFeatures();

    static CommandBuildContext simple(HolderLookup.Provider access, FeatureFlagSet enabledFeatures) {
        return new HorizonSimple(access, enabledFeatures);
    }

    /** Horizon: safe CommandBuildContext implementation; avoids the facade's stubbed provider calls. */
    final class HorizonSimple implements CommandBuildContext {
        private final HolderLookup.Provider access;
        private final FeatureFlagSet enabledFeatures;

        public HorizonSimple(HolderLookup.Provider access, FeatureFlagSet enabledFeatures) {
            this.access = access;
            this.enabledFeatures = enabledFeatures;
        }

        @Override public FeatureFlagSet enabledFeatures() {
            return this.enabledFeatures;
        }

        @Override public Stream<ResourceKey<? extends Registry<?>>> listRegistryKeys() {
            HolderLookup.Provider provider = this.access;
            if (provider != null) {
                try {
                    Stream<ResourceKey<? extends Registry<?>>> keys = provider.listRegistryKeys();
                    if (keys != null) return keys;
                } catch (Throwable ignored) {
                }
            }
            return Stream.empty();
        }

        @Override public <T> Optional<? extends HolderLookup.RegistryLookup<T>> lookup(ResourceKey<? extends Registry<? extends T>> key) {
            HolderLookup.Provider provider = this.access;
            if (provider != null) {
                try {
                    Optional<? extends HolderLookup.RegistryLookup<T>> found = provider.lookup(key);
                    if (found != null) return found;
                } catch (Throwable ignored) {
                }
            }
            return Optional.empty();
        }
    }
}
