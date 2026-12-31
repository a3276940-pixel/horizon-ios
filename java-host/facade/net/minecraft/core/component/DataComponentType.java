package net.minecraft.core.component;

import com.mojang.datafixers.util.Pair;
import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import com.mojang.serialization.DynamicOps;
import dev.horizon.facade.HorizonNbt;
import io.netty.handler.codec.DecoderException;
import io.netty.handler.codec.EncoderException;
import java.util.Collections;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.Map;
import java.util.function.Supplier;
import net.minecraft.nbt.NbtAccounter;
import net.minecraft.nbt.Tag;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.resources.ResourceLocation;

/**
 * FACADE DataComponentType: the identity, persistent codec and stream codec of one component kind.
 * Horizon registers its known vanilla component types through {@link #horizon$create(String, Codec)};
 * the identity maps here let the facade encode component maps to NBT by vanilla component id.
 */
public interface DataComponentType<T> {
    Codec<DataComponentType<?>> CODEC = DataComponentType.horizon$lazy(() -> DataComponentType.horizon$typeCodec());
    StreamCodec<RegistryFriendlyByteBuf, DataComponentType<?>> STREAM_CODEC = new TypeStreamCodec();
    Codec<DataComponentType<?>> PERSISTENT_CODEC = CODEC;
    Codec<Map<DataComponentType<?>, Object>> VALUE_MAP_CODEC = DataComponentType.horizon$lazy(ValueMapCodec::new);

    static <T> Builder<T> builder() {
        return new Builder<>();
    }

    Codec<T> codec();

    default Codec<T> codecOrThrow() {
        Codec<T> codec = this.codec();
        if (codec == null) {
            throw new IllegalStateException("Component " + this.horizon$id() + " does not have a Codec");
        }
        return codec;
    }

    default boolean isTransient() {
        return this.codec() == null;
    }

    StreamCodec<? super RegistryFriendlyByteBuf, T> streamCodec();

    default String horizon$id() {
        return HorizonIds.BY_TYPE.get(this);
    }

    static String horizon$idOf(DataComponentType<?> type) {
        return type == null ? null : HorizonIds.BY_TYPE.get(type);
    }

    static DataComponentType<?> horizon$byId(String id) {
        if (id == null || id.isEmpty()) return null;
        DataComponentType<?> type = HorizonIds.BY_ID.get(id);
        if (type != null) return type;
        if (HorizonIds.BY_ID.isEmpty()) {
            // Lazily install DataComponents' constants on the first lookup (e.g. parsing NBT before any item query).
            try {
                DataComponentType<?> registered = DataComponents.CUSTOM_DATA;
                if (registered == null) return null;
            } catch (Throwable ignored) {
                return null;
            }
            type = HorizonIds.BY_ID.get(id);
        }
        return type;
    }

    static <T> DataComponentType<T> horizon$create(String id, Codec<T> codec) {
        return horizon$create(id, codec, null);
    }

    static <T> Codec<T> horizon$lazy(Supplier<Codec<T>> supplier) {
        return new LazyCodec<>(supplier);
    }

    private static Codec<DataComponentType<?>> horizon$typeCodec() {
        return new TypeCodec();
    }

    /** Named public helpers: inner classes of remapped facade classes must be accessible across packages. */
    final class EmptyStreamCodec implements StreamCodec<RegistryFriendlyByteBuf, DataComponentType<?>> {
        public EmptyStreamCodec() {}
        @Override public DataComponentType<?> decode(RegistryFriendlyByteBuf buf) { return null; }
        @Override public void encode(RegistryFriendlyByteBuf buf, DataComponentType<?> value) {}
    }

    /** Stream codec of a component type: a varint of its facade-local numeric id. */
    final class TypeStreamCodec implements StreamCodec<RegistryFriendlyByteBuf, DataComponentType<?>> {
        public TypeStreamCodec() {}
        @Override public DataComponentType<?> decode(RegistryFriendlyByteBuf buf) {
            int id = buf.readVarInt();
            DataComponentType<?> type;
            synchronized (HorizonIds.class) {
                type = HorizonIds.BY_NUM.get(Integer.valueOf(id));
            }
            if (type == null) throw new DecoderException("Unknown component type id " + id);
            return type;
        }
        @Override public void encode(RegistryFriendlyByteBuf buf, DataComponentType<?> value) {
            int id = DataComponentType.horizon$numOf(value);
            if (id < 0) throw new EncoderException("Unregistered component type " + value);
            buf.writeVarInt(id);
        }
    }

    /** Encodes one component value through its type's stream codec. */
    @SuppressWarnings({"unchecked", "rawtypes"})
    static void horizon$encodeValue(RegistryFriendlyByteBuf buf, DataComponentType<?> type, Object value) {
        if (type == null) throw new EncoderException("Null component type");
        ((StreamCodec) type.streamCodec()).encode(buf, value);
    }

    /** Decodes one component value through its type's stream codec. */
    @SuppressWarnings({"unchecked", "rawtypes"})
    static Object horizon$decodeValue(RegistryFriendlyByteBuf buf, DataComponentType<?> type) {
        if (type == null) return null;
        return ((StreamCodec) type.streamCodec()).decode(buf);
    }

    final class ValueMapCodec implements Codec<Map<DataComponentType<?>, Object>> {
        public ValueMapCodec() {}
        @Override public <T> DataResult<Pair<Map<DataComponentType<?>, Object>, T>> decode(DynamicOps<T> ops, T input) {
            return DataResult.success(Pair.<Map<DataComponentType<?>, Object>, T>of(Collections.emptyMap(), input));
        }
        @Override public <T> DataResult<T> encode(Map<DataComponentType<?>, Object> input, DynamicOps<T> ops, T prefix) {
            return DataResult.success(prefix);
        }
    }

    final class TypeCodec implements Codec<DataComponentType<?>> {
        public TypeCodec() {}
        @Override public <T> DataResult<Pair<DataComponentType<?>, T>> decode(DynamicOps<T> ops, T input) {
            ResourceLocation id = ResourceLocation.CODEC.parse(ops, input).result().orElse(null);
            if (id == null) return DataResult.error(() -> "Invalid component type id");
            DataComponentType<?> type = horizon$byId(id.toString());
            if (type == null) return DataResult.error(() -> "Unknown component type " + id);
            return DataResult.success(Pair.<DataComponentType<?>, T>of(type, input));
        }

        @Override public <T> DataResult<T> encode(DataComponentType<?> input, DynamicOps<T> ops, T prefix) {
            String id = horizon$idOf(input);
            ResourceLocation location = id == null ? null : ResourceLocation.tryParse(id);
            if (location == null) return DataResult.error(() -> "Unknown component type");
            return ResourceLocation.CODEC.encode(location, ops, prefix);
        }
    }

    final class LazyCodec<A> implements Codec<A> {
        private final Supplier<Codec<A>> supplier;
        private volatile Codec<A> delegate;

        public LazyCodec(Supplier<Codec<A>> supplier) {
            this.supplier = supplier;
        }

        private Codec<A> delegate() {
            Codec<A> codec = this.delegate;
            if (codec != null) return codec;
            synchronized (this) {
                codec = this.delegate;
                if (codec == null) {
                    codec = this.supplier.get();
                    this.delegate = codec;
                }
            }
            return codec;
        }

        @Override public <T> DataResult<Pair<A, T>> decode(DynamicOps<T> ops, T input) {
            Codec<A> codec = this.delegate();
            return codec == null ? DataResult.error(() -> "Component codec unavailable") : codec.decode(ops, input);
        }

        @Override public <T> DataResult<T> encode(A input, DynamicOps<T> ops, T prefix) {
            Codec<A> codec = this.delegate();
            return codec == null ? DataResult.error(() -> "Component codec unavailable") : codec.encode(input, ops, prefix);
        }
    }

    static <T> DataComponentType<T> horizon$create(
            String id, Codec<T> codec, StreamCodec<? super RegistryFriendlyByteBuf, T> streamCodec) {
        Builder.SimpleType<T> type = new Builder.SimpleType<>(codec, streamCodec);
        if (id != null && !id.isEmpty()) {
            HorizonIds.BY_TYPE.put(type, id);
            HorizonIds.BY_ID.putIfAbsent(id, type);
        }
        horizon$assignNum(type);
        return type;
    }

    /** Registers a facade-local numeric id for `type` if it has none yet. */
    static void horizon$assignNum(DataComponentType<?> type) {
        horizon$numOf(type);
    }

    /** The facade-local numeric id of `type`, assigning one on first use; -1 for null. */
    static int horizon$numOf(DataComponentType<?> type) {
        if (type == null) return -1;
        synchronized (HorizonIds.class) {
            Integer id = HorizonIds.NUM_BY_TYPE.get(type);
            if (id != null) return id.intValue();
            int next = HorizonIds.NEXT_NUM++;
            HorizonIds.NUM_BY_TYPE.put(type, Integer.valueOf(next));
            HorizonIds.BY_NUM.put(Integer.valueOf(next), type);
            return next;
        }
    }

    /** Identity-keyed tables behind the horizon$ helpers (IdentityHashMap: record equality is not identity). */
    final class HorizonIds {
        private HorizonIds() {}

        public static final Map<DataComponentType<?>, String> BY_TYPE = new IdentityHashMap<>();
        public static final Map<String, DataComponentType<?>> BY_ID = new HashMap<>();
        public static final Map<DataComponentType<?>, Integer> NUM_BY_TYPE = new IdentityHashMap<>();
        public static final Map<Integer, DataComponentType<?>> BY_NUM = new HashMap<>();
        public static int NEXT_NUM;
    }

    class Builder<T> {
        private Codec<T> codec;
        private StreamCodec<? super RegistryFriendlyByteBuf, T> streamCodec;
        private boolean cacheEncoding;

        public Builder() {}

        public Builder<T> persistent(Codec<T> codec) {
            this.codec = codec;
            return this;
        }

        public Builder<T> networkSynchronized(StreamCodec<? super RegistryFriendlyByteBuf, T> streamCodec) {
            this.streamCodec = streamCodec;
            return this;
        }

        public Builder<T> cacheEncoding() {
            this.cacheEncoding = true;
            return this;
        }

        public DataComponentType<T> build() {
            SimpleType<T> type = new SimpleType<>(this.codec, this.streamCodec);
            DataComponentType.horizon$assignNum(type);
            return type;
        }

        public static final class SimpleType<T> implements DataComponentType<T> {
            private final Codec<T> codec;
            private final StreamCodec<? super RegistryFriendlyByteBuf, T> streamCodec;

            public SimpleType(Codec<T> codec, StreamCodec<? super RegistryFriendlyByteBuf, T> streamCodec) {
                this.codec = codec;
                this.streamCodec = streamCodec != null ? streamCodec : new DefaultStreamCodec<T>(this);
            }

            @Override public Codec<T> codec() { return this.codec; }
            @Override public StreamCodec<? super RegistryFriendlyByteBuf, T> streamCodec() { return this.streamCodec; }
            @Override public String toString() {
                return "DataComponentType[codec=" + this.codec + ", streamCodec=" + this.streamCodec + "]";
            }

            /**
             * Fallback stream codec for component types without an explicit one: the value's NBT
             * shape through {@link HorizonNbt}, written as one NBT tag on the buffer.
             */
            public static final class DefaultStreamCodec<T> implements StreamCodec<RegistryFriendlyByteBuf, T> {
                private final DataComponentType<T> type;

                public DefaultStreamCodec() { this(null); }
                public DefaultStreamCodec(DataComponentType<T> type) { this.type = type; }

                @Override @SuppressWarnings("unchecked")
                public T decode(RegistryFriendlyByteBuf buf) {
                    if (this.type == null) throw new DecoderException("Component type is unavailable");
                    Tag tag = buf.readNbt(NbtAccounter.unlimitedHeap());
                    if (tag == null) throw new DecoderException("Missing component NBT for " + this.type.horizon$id());
                    Object value = HorizonNbt.decodeComponent(this.type, tag);
                    if (value == null) {
                        throw new DecoderException("Unknown component value for " + this.type.horizon$id());
                    }
                    return (T) value;
                }

                @Override
                public void encode(RegistryFriendlyByteBuf buf, T value) {
                    if (this.type == null) throw new EncoderException("Component type is unavailable");
                    Tag tag = HorizonNbt.encodeComponent(this.type, value);
                    if (tag == null) {
                        throw new EncoderException("Cannot encode component " + this.type.horizon$id());
                    }
                    buf.writeNbt(tag);
                }
            }
        }
    }
}
