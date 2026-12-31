package net.minecraft.core;

import com.mojang.datafixers.util.Either;
import java.util.Collection;
import java.util.Collections;
import java.util.LinkedHashSet;
import java.util.Optional;
import java.util.Set;
import java.util.function.Predicate;
import java.util.stream.Stream;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.tags.TagKey;

/**
 * FACADE Holder: a value or a named reference to one. The facade's item registry returns working References so
 * MaLiLib's ItemStack parsing and Litematica's config loading see real items.
 */
public interface Holder<T> {
    T value();
    boolean isBound();
    boolean is(ResourceLocation id);
    boolean is(ResourceKey<T> key);
    default boolean is(Predicate<ResourceKey<T>> predicate) { return false; }
    boolean is(TagKey<T> tag);
    default boolean is(Holder<T> holder) { return holder != null && this.value() == holder.value(); }
    default Stream<TagKey<T>> tags() { return Stream.empty(); }
    default Either<ResourceKey<T>, T> unwrap() {
        Optional<ResourceKey<T>> key = this.unwrapKey();
        return key.isPresent() ? Either.left(key.get()) : Either.right(this.value());
    }
    Optional<ResourceKey<T>> unwrapKey();
    default Kind kind() { return Kind.REFERENCE; }
    default boolean canSerializeIn(HolderOwner<T> owner) { return true; }
    String getRegisteredName();

    static <T> Holder<T> direct(T value) { return new Reference<>(null, value); }

    enum Kind { REFERENCE, DIRECT }

    record Direct<T>(T value) implements Holder<T> {
        @Override public boolean isBound() { return true; }
        @Override public boolean is(ResourceLocation id) { return false; }
        @Override public boolean is(ResourceKey<T> key) { return false; }
        @Override public boolean is(TagKey<T> tag) { return false; }
        @Override public boolean is(Holder<T> holder) { return holder != null && holder.value() == this.value; }
        @Override public Either<ResourceKey<T>, T> unwrap() { return Either.right(this.value); }
        @Override public Optional<ResourceKey<T>> unwrapKey() { return Optional.empty(); }
        @Override public Kind kind() { return Kind.DIRECT; }
        @Override public boolean canSerializeIn(HolderOwner<T> owner) { return false; }
        @Override public String getRegisteredName() { return ""; }
    }

    class Reference<T> implements Holder<T> {
        private ResourceKey<T> key;
        private T value;
        private Set<TagKey<T>> tags = Collections.emptySet();

        public Reference(ResourceKey<T> key, T value) { this.key = key; this.value = value; }
        public Reference(T value) { this(null, value); }

        public static <T> Reference<T> createStandAlone(HolderOwner<T> owner, ResourceKey<T> key) {
            return new Reference<>(key, null);
        }

        public static <T> Reference<T> createIntrusive(HolderOwner<T> owner, T value) {
            return new Reference<>(null, value);
        }

        public ResourceKey<T> key() { return this.key; }
        @Override public T value() { return this.value; }
        @Override public boolean isBound() { return this.value != null; }
        @Override public boolean is(ResourceLocation id) { return this.key != null && this.key.location().equals(id); }
        @Override public boolean is(ResourceKey<T> key) { return this.key != null && this.key.equals(key); }
        @Override public boolean is(Predicate<ResourceKey<T>> predicate) { return this.key != null && predicate != null && predicate.test(this.key); }
        @Override public boolean is(TagKey<T> tag) { return tag != null && this.tags.contains(tag); }
        @Override public boolean is(Holder<T> holder) {
            if (holder == null) return false;
            if (this.key != null && holder.unwrapKey().map(other -> other.equals(this.key)).orElse(false)) return true;
            return this.value != null && this.value == holder.value();
        }
        @Override public Stream<TagKey<T>> tags() { return this.tags.stream(); }
        public Set<TagKey<T>> boundTags() { return Collections.unmodifiableSet(this.tags); }
        public void bindTags(Collection<TagKey<T>> tags) {
            this.tags = tags == null || tags.isEmpty() ? Collections.emptySet() : Collections.unmodifiableSet(new LinkedHashSet<>(tags));
        }
        @Override public Either<ResourceKey<T>, T> unwrap() {
            return this.key != null ? Either.left(this.key) : Either.right(this.value);
        }
        @Override public Optional<ResourceKey<T>> unwrapKey() { return Optional.ofNullable(this.key); }
        @Override public Kind kind() { return Kind.REFERENCE; }
        @Override public boolean canSerializeIn(HolderOwner<T> owner) { return true; }
        public void bindKey(ResourceKey<T> key) { this.key = key; }
        public void bindValue(T value) { this.value = value; }
        @Override public String getRegisteredName() { return this.key == null ? "" : this.key.location().toString(); }
        @Override public String toString() { return "Reference[" + this.getRegisteredName() + "]"; }
        @Override public boolean equals(Object o) {
            return o instanceof Reference<?> r && this.key != null && this.key.equals(r.key) && this.value == r.value;
        }
        @Override public int hashCode() { return this.key == null ? System.identityHashCode(this.value) : this.key.hashCode(); }
    }
}
