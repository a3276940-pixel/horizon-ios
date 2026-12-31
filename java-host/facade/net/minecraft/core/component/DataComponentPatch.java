package net.minecraft.core.component;

import com.mojang.datafixers.util.Pair;
import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import com.mojang.serialization.DynamicOps;
import com.mojang.serialization.MapLike;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import io.netty.handler.codec.DecoderException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.IdentityHashMap;
import java.util.Iterator;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.function.Predicate;
import net.minecraft.core.RegistryAccess;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.codec.StreamCodec;

/**
 * FACADE DataComponentPatch: a sparse set of component changes (set or removed) relative to a
 * prototype. Backed by an identity map, like the facade's other component stores.
 */
public final class DataComponentPatch {
    public static final DataComponentPatch EMPTY = new DataComponentPatch(new IdentityHashMap<>());
    public static final Codec<DataComponentPatch> CODEC = DataComponentType.horizon$lazy(() -> DataComponentPatch.horizon$patchCodec());
    public static final StreamCodec<RegistryFriendlyByteBuf, DataComponentPatch> STREAM_CODEC =
        new StreamCodec<RegistryFriendlyByteBuf, DataComponentPatch>() {
            @Override public DataComponentPatch decode(RegistryFriendlyByteBuf buf) {
                return decodePatch(buf, false);
            }
            @Override public void encode(RegistryFriendlyByteBuf buf, DataComponentPatch value) {
                encodePatch(buf, value, false);
            }
        };
    public static final StreamCodec<RegistryFriendlyByteBuf, DataComponentPatch> DELIMITED_STREAM_CODEC =
        new StreamCodec<RegistryFriendlyByteBuf, DataComponentPatch>() {
            @Override public DataComponentPatch decode(RegistryFriendlyByteBuf buf) {
                return decodePatch(buf, true);
            }
            @Override public void encode(RegistryFriendlyByteBuf buf, DataComponentPatch value) {
                encodePatch(buf, value, true);
            }
        };
    public static final String REMOVED_PREFIX = "!";

    // Public: nested classes are merged over generated stubs without NestHost, so they cannot use
    // nestmate access. Builder calls the constructor, and the anonymous Codec below reads this field.
    public final Map<DataComponentType<?>, Optional<?>> map;

    public DataComponentPatch(Map<DataComponentType<?>, Optional<?>> map) {
        this.map = map != null ? map : new IdentityHashMap<>();
    }

    // Vanilla's component patch stream format: varint present count, varint absent count, then each
    // present entry's type id and value, then each absent entry's type id. The delimited variant
    // length-prefixes each present value (varint byte length + the value's own encoding).
    // Public: called by the anonymous STREAM_CODEC and DELIMITED_STREAM_CODEC classes (no NestHost).
    public static void encodePatch(RegistryFriendlyByteBuf buf, DataComponentPatch patch, boolean delimited) {
        if (patch == null) patch = EMPTY;
        List<Map.Entry<DataComponentType<?>, Optional<?>>> present = new ArrayList<>();
        List<DataComponentType<?>> absent = new ArrayList<>();
        for (Map.Entry<DataComponentType<?>, Optional<?>> entry : patch.entrySet()) {
            DataComponentType<?> type = entry.getKey();
            if (type == null) continue;
            Optional<?> value = entry.getValue();
            if (value != null && value.isPresent()) present.add(entry);
            else absent.add(type);
        }
        buf.writeVarInt(present.size());
        buf.writeVarInt(absent.size());
        for (Map.Entry<DataComponentType<?>, Optional<?>> entry : present) {
            DataComponentType<?> type = entry.getKey();
            Object value = entry.getValue().get();
            DataComponentType.STREAM_CODEC.encode(buf, type);
            if (delimited) encodeDelimitedValue(buf, type, value);
            else DataComponentType.horizon$encodeValue(buf, type, value);
        }
        for (DataComponentType<?> type : absent) {
            DataComponentType.STREAM_CODEC.encode(buf, type);
        }
    }

    // Public: called by the anonymous STREAM_CODEC and DELIMITED_STREAM_CODEC classes (no NestHost).
    public static DataComponentPatch decodePatch(RegistryFriendlyByteBuf buf, boolean delimited) {
        int present = buf.readVarInt();
        int absent = buf.readVarInt();
        if (present < 0 || absent < 0 || (long) present + (long) absent > (long) buf.readableBytes()) {
            throw new DecoderException("Invalid component patch counts " + present + "/" + absent);
        }
        DataComponentPatch.Builder builder = DataComponentPatch.builder();
        for (int i = 0; i < present; i++) {
            DataComponentType<?> type = DataComponentType.STREAM_CODEC.decode(buf);
            Object value = delimited ? decodeDelimitedValue(buf, type) : DataComponentType.horizon$decodeValue(buf, type);
            if (value == null) {
                throw new DecoderException("Failed to decode component " + DataComponentType.horizon$idOf(type));
            }
            builder.setUnchecked(type, value);
        }
        for (int i = 0; i < absent; i++) {
            DataComponentType<?> type = DataComponentType.STREAM_CODEC.decode(buf);
            builder.remove(type);
        }
        return builder.build();
    }

    private static void encodeDelimitedValue(RegistryFriendlyByteBuf out, DataComponentType<?> type, Object value) {
        ByteBuf tmp = Unpooled.buffer();
        try {
            RegistryFriendlyByteBuf inner = new RegistryFriendlyByteBuf(tmp, RegistryAccess.EMPTY);
            DataComponentType.horizon$encodeValue(inner, type, value);
            int len = tmp.readableBytes();
            out.writeVarInt(len);
            out.writeBytes(tmp, tmp.readerIndex(), len);
        } finally {
            tmp.release();
        }
    }

    private static Object decodeDelimitedValue(RegistryFriendlyByteBuf buf, DataComponentType<?> type) {
        int len = buf.readVarInt();
        if (len < 0 || len > buf.readableBytes()) {
            throw new DecoderException("Invalid delimited component length " + len);
        }
        ByteBuf slice = buf.readSlice(len);
        RegistryFriendlyByteBuf inner = new RegistryFriendlyByteBuf(slice, RegistryAccess.EMPTY);
        return DataComponentType.horizon$decodeValue(inner, type);
    }

    public static Builder builder() {
        return new Builder();
    }

    public static DataComponentPatch fromMap(Map<DataComponentType<?>, Optional<?>> map) {
        if (map == null || map.isEmpty()) return EMPTY;
        return new DataComponentPatch(new IdentityHashMap<>(map));
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static Codec<DataComponentPatch> horizon$patchCodec() {
        return new Codec<DataComponentPatch>() {
            @Override public <T> DataResult<Pair<DataComponentPatch, T>> decode(DynamicOps<T> ops, T input) {
                try {
                    MapLike<T> map = ops.getMap(input).result().orElse(null);
                    if (map == null) return DataResult.error(() -> "Expected a component patch");
                    Builder builder = builder();
                    Iterator<Pair<T, T>> iterator = map.entries().iterator();
                    while (iterator.hasNext()) {
                        Pair<T, T> entry = iterator.next();
                        String id = ops.getStringValue(entry.getFirst()).result().orElse(null);
                        if (id == null) continue;
                        boolean removed = id.startsWith(REMOVED_PREFIX);
                        String rawId = removed ? id.substring(REMOVED_PREFIX.length()) : id;
                        DataComponentType<?> type = DataComponentType.horizon$byId(rawId);
                        if (type == null) continue;
                        if (removed) {
                            builder.remove(type);
                        } else if (type.codec() != null) {
                            Object value = DataComponentMap.horizon$decodeUnchecked(type, ops, entry.getSecond());
                            if (value != null) builder.setUnchecked(type, value);
                        }
                    }
                    return DataResult.success(Pair.<DataComponentPatch, T>of(builder.build(), input));
                } catch (Throwable t) {
                    return DataResult.error(() -> "Could not decode component patch: " + t);
                }
            }

            @Override public <T> DataResult<T> encode(DataComponentPatch input, DynamicOps<T> ops, T prefix) {
                try {
                    List<Pair<T, T>> pairs = new ArrayList<>();
                    for (Map.Entry<DataComponentType<?>, Optional<?>> entry : input.map.entrySet()) {
                        String id = DataComponentType.horizon$idOf(entry.getKey());
                        if (id == null) continue;
                        if (entry.getValue() == null || entry.getValue().isEmpty()) {
                            pairs.add(Pair.of(ops.createString(REMOVED_PREFIX + id), ops.createMap(java.util.stream.Stream.<Pair<T, T>>empty())));
                        } else if (entry.getKey().codec() != null) {
                            T encoded = DataComponentMap.horizon$encodeUnchecked(entry.getKey(), entry.getValue().get(), ops);
                            if (encoded != null) pairs.add(Pair.of(ops.createString(id), encoded));
                        }
                    }
                    return DataResult.success(ops.createMap(pairs.stream()));
                } catch (Throwable t) {
                    return DataResult.error(() -> "Could not encode component patch: " + t);
                }
            }
        };
    }

    @SuppressWarnings("unchecked")
    public <T> Optional<? extends T> get(DataComponentType<? extends T> type) {
        if (type == null) return Optional.empty();
        Optional<?> value = this.map.get(type);
        return value == null ? Optional.empty() : (Optional<? extends T>) value;
    }

    public Set<Map.Entry<DataComponentType<?>, Optional<?>>> entrySet() {
        return Collections.unmodifiableSet(this.map.entrySet());
    }

    public int size() {
        return this.map.size();
    }

    public boolean isEmpty() {
        return this.map.isEmpty();
    }

    public DataComponentPatch forget(Predicate<DataComponentType<?>> predicate) {
        if (predicate == null || this.map.isEmpty()) return this;
        Map<DataComponentType<?>, Optional<?>> kept = new IdentityHashMap<>();
        for (Map.Entry<DataComponentType<?>, Optional<?>> entry : this.map.entrySet()) {
            if (entry.getKey() != null && !predicate.test(entry.getKey())) {
                kept.put(entry.getKey(), entry.getValue());
            }
        }
        return kept.isEmpty() ? EMPTY : new DataComponentPatch(kept);
    }

    public SplitResult split() {
        if (this.map.isEmpty()) return SplitResult.EMPTY;
        DataComponentMap.Builder added = DataComponentMap.builder();
        Set<DataComponentType<?>> removed = new LinkedHashSet<>();
        for (Map.Entry<DataComponentType<?>, Optional<?>> entry : this.map.entrySet()) {
            DataComponentType<?> type = entry.getKey();
            if (type == null) continue;
            Optional<?> value = entry.getValue();
            if (value != null && value.isPresent()) added.setUnchecked(type, value.get());
            else removed.add(type);
        }
        return new SplitResult(added.build(), Collections.unmodifiableSet(removed));
    }

    @Override
    public String toString() {
        return "DataComponentPatch" + this.map;
    }

    public static final class Builder {
        private final Map<DataComponentType<?>, Optional<?>> map = new IdentityHashMap<>();

        public Builder() {}

        public <T> Builder set(DataComponentType<T> type, T value) {
            if (type == null) return this;
            if (value == null) this.map.remove(type);
            else this.map.put(type, Optional.of(value));
            return this;
        }

        public Builder setUnchecked(DataComponentType<?> type, Object value) {
            if (type == null) return this;
            if (value == null) this.map.remove(type);
            else this.map.put(type, Optional.of(value));
            return this;
        }

        public Builder remove(DataComponentType<?> type) {
            if (type != null) this.map.put(type, Optional.empty());
            return this;
        }

        public Builder set(TypedDataComponent<?> component) {
            if (component != null && component.type() != null) {
                if (component.value() == null) this.map.remove(component.type());
                else this.map.put(component.type(), Optional.of(component.value()));
            }
            return this;
        }

        public DataComponentPatch build() {
            return this.map.isEmpty() ? EMPTY : new DataComponentPatch(new IdentityHashMap<>(this.map));
        }
    }

    public record SplitResult(DataComponentMap added, Set<DataComponentType<?>> removed) {
        public static final SplitResult EMPTY = new SplitResult(DataComponentMap.EMPTY, Set.of());
    }
}
