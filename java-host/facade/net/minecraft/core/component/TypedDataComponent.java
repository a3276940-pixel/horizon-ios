package net.minecraft.core.component;

import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import com.mojang.serialization.DynamicOps;
import java.util.Map;

/**
 * FACADE TypedDataComponent: vanilla's (type, value) pair/record used when iterating component maps.
 */
public record TypedDataComponent<T>(DataComponentType<T> type, T value) {
    public static final net.minecraft.network.codec.StreamCodec<net.minecraft.network.RegistryFriendlyByteBuf, TypedDataComponent<?>>
        STREAM_CODEC = new net.minecraft.network.codec.StreamCodec<net.minecraft.network.RegistryFriendlyByteBuf, TypedDataComponent<?>>() {
            @SuppressWarnings({"unchecked", "rawtypes"})
            @Override public TypedDataComponent<?> decode(net.minecraft.network.RegistryFriendlyByteBuf buf) {
                DataComponentType<?> type = DataComponentType.STREAM_CODEC.decode(buf);
                Object value = DataComponentType.horizon$decodeValue(buf, type);
                if (value == null) {
                    throw new io.netty.handler.codec.DecoderException(
                        "Unknown value for component " + DataComponentType.horizon$idOf(type));
                }
                return TypedDataComponent.createUnchecked((DataComponentType) type, value);
            }
            @Override public void encode(net.minecraft.network.RegistryFriendlyByteBuf buf, TypedDataComponent<?> value) {
                if (value == null || value.type() == null) {
                    throw new io.netty.handler.codec.EncoderException("Null typed data component");
                }
                DataComponentType.STREAM_CODEC.encode(buf, value.type());
                DataComponentType.horizon$encodeValue(buf, value.type(), value.value());
            }
        };

    @SuppressWarnings("unchecked")
    public static <T> TypedDataComponent<T> createUnchecked(DataComponentType<T> type, Object value) {
        return new TypedDataComponent<>(type, (T) value);
    }

    public static TypedDataComponent<?> fromEntryUnchecked(Map.Entry<DataComponentType<?>, Object> entry) {
        return createUnchecked(entry.getKey(), entry.getValue());
    }

    /** No-op: the facade does not expose a patched map; kept for vanilla API compatibility. */
    public void applyTo(PatchedDataComponentMap components) {
    }

    public <U> DataResult<U> encodeValue(DynamicOps<U> ops) {
        try {
            DataComponentType<T> type = this.type;
            if (type == null) return DataResult.error(() -> "component type is null");
            Codec<T> codec = type.codec();
            if (codec == null) return DataResult.error(() -> "Component " + type.horizon$id() + " has no codec");
            return codec.encodeStart(ops, this.value);
        } catch (Throwable t) {
            return DataResult.error(() -> "Failed to encode component: " + t);
        }
    }
}
