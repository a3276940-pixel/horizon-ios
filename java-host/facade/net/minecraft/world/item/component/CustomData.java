package net.minecraft.world.item.component;

import com.mojang.datafixers.util.Pair;
import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import com.mojang.serialization.DynamicOps;
import com.mojang.serialization.MapDecoder;
import com.mojang.serialization.MapEncoder;
import com.mojang.serialization.MapLike;
import java.util.Optional;
import java.util.Set;
import java.util.UUID;
import java.util.function.Consumer;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.Registry;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.entity.BlockEntity;

/**
 * FACADE CustomData: vanilla's opaque compound-tag item component (used for entity data, block entity
 * data and custom_data). Copies are defensive like vanilla, so modifiers that copy custom data never
 * receive a null tag.
 */
public final class CustomData {
    public static final CustomData EMPTY = new CustomData(new CompoundTag());
    public static final Codec<CustomData> CODEC = CompoundTag.CODEC.xmap(CustomData::of, CustomData::copyTag);
    public static final Codec<CustomData> CODEC_WITH_ID = CompoundTag.CODEC.xmap(CustomData::of, CustomData::copyTag);
    public static final String TYPE_TAG = "id";
    public static final StreamCodec<RegistryFriendlyByteBuf, CustomData> STREAM_CODEC = new EmptyStreamCodec();

    /** Named public helper: inner classes of remapped facade classes must be accessible across packages. */
    public static final class EmptyStreamCodec implements StreamCodec<RegistryFriendlyByteBuf, CustomData> {
        public EmptyStreamCodec() {}
        @Override public CustomData decode(RegistryFriendlyByteBuf buf) { return EMPTY; }
        @Override public void encode(RegistryFriendlyByteBuf buf, CustomData value) {}
    }
    private final CompoundTag tag;

    private CustomData(CompoundTag tag) {
        this.tag = tag != null ? tag : new CompoundTag();
    }

    public static CustomData of(CompoundTag tag) {
        return tag == null || tag.isEmpty() ? EMPTY : new CustomData(tag.copy());
    }

    public static void update(DataComponentType<CustomData> type, ItemStack stack, Consumer<CompoundTag> updater) {
        if (stack == null || type == null) return;
        CustomData current = stack.getOrDefault(type, EMPTY);
        CustomData data = current != null ? current : EMPTY;
        CustomData updated = data.update(updater);
        if (updated.tag.isEmpty()) stack.remove(type);
        else stack.set(type, updated);
    }

    public static void set(DataComponentType<CustomData> type, ItemStack stack, CompoundTag tag) {
        if (stack == null || type == null) return;
        if (tag == null || tag.isEmpty()) stack.remove(type);
        else stack.set(type, of(tag));
    }

    public CustomData update(Consumer<CompoundTag> updater) {
        CompoundTag copy = this.tag.copy();
        if (updater != null) updater.accept(copy);
        return new CustomData(copy);
    }

    public boolean matchedBy(CompoundTag tag) {
        if (tag == null) return false;
        return horizon$matches(this.tag, tag);
    }

    public ResourceLocation parseEntityId() {
        String id = this.tag.getStringOr("id", "");
        if (id == null || id.isEmpty()) return null;
        try {
            return ResourceLocation.tryParse(id);
        } catch (Throwable ignored) {
            return null;
        }
    }

    /** Vanilla lookup: resolves the id tag to a registry value (null when unavailable in the facade). */
    @SuppressWarnings({"unchecked", "rawtypes"})
    public <T> T parseEntityType(HolderLookup.Provider provider, ResourceKey<? extends Registry<T>> registryKey) {
        if (provider == null || registryKey == null) return null;
        try {
            ResourceLocation id = this.parseEntityId();
            if (id == null) return null;
            Object lookup = provider.lookup((ResourceKey) registryKey);
            Object registry = lookup instanceof Optional<?> optional ? optional.orElse(null) : lookup;
            if (registry == null) return null;
            Object holder = ((HolderLookup.RegistryLookup) registry).get(ResourceKey.create((ResourceKey) registryKey, id));
            if (holder instanceof Optional<?> optional) holder = optional.orElse(null);
            if (holder == null) return null;
            Object value = holder instanceof Holder<?> h ? h.value() : holder;
            return value != null ? (T) value : null;
        } catch (Throwable ignored) {
            return null;
        }
    }

    public void loadInto(Entity entity) {
        if (entity == null || this.tag.isEmpty()) return;
        try {
            CompoundTag saved = entity.saveWithoutId(new CompoundTag());
            if (saved == null) saved = new CompoundTag();
            CompoundTag merged = horizon$merge(saved, this.tag);
            UUID uuid = entity.getUUID();
            entity.load(merged);
            if (uuid != null) entity.setUUID(uuid);
        } catch (Throwable ignored) {
            // best effort
        }
    }

    public boolean loadInto(BlockEntity blockEntity, HolderLookup.Provider provider) {
        if (blockEntity == null || this.tag.isEmpty()) return false;
        try {
            CompoundTag before = blockEntity.saveCustomOnly(provider);
            if (before == null) before = new CompoundTag();
            CompoundTag merged = horizon$merge(before.copy(), this.tag);
            if (!horizon$matches(before, merged)) {
                blockEntity.loadCustomOnly(merged, provider);
                blockEntity.setChanged();
                return true;
            }
            return false;
        } catch (Throwable ignored) {
            return false;
        }
    }

    private static CompoundTag horizon$merge(CompoundTag base, CompoundTag overlay) {
        if (base == null) base = new CompoundTag();
        if (overlay == null) return base;
        for (String key : overlay.keySet()) {
            if (key == null) continue;
            Tag value = overlay.get(key);
            if (value != null) base.put(key, value);
        }
        return base;
    }

    private static boolean horizon$matches(Tag a, Tag b) {
        if (a == b) return true;
        if (a == null || b == null) return false;
        if (a instanceof CompoundTag ca && b instanceof CompoundTag cb) {
            Set<String> keys = ca.keySet();
            if (keys.size() != cb.size()) return false;
            for (String key : keys) {
                if (!cb.contains(key)) return false;
                if (!horizon$matches(ca.get(key), cb.get(key))) return false;
            }
            return true;
        }
        if (a instanceof ListTag la && b instanceof ListTag lb) {
            int size = la.size();
            if (size != lb.size()) return false;
            for (int i = 0; i < size; i++) {
                if (!horizon$matches(la.get(i), lb.get(i))) return false;
            }
            return true;
        }
        return a.equals(b);
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    public <T> DataResult<CustomData> update(DynamicOps<Tag> ops, MapEncoder<T> encoder, T value) {
        if (encoder == null) return DataResult.error(() -> "Missing map encoder");
        try {
            if (ops == null) return DataResult.error(() -> "Missing dynamic ops");
            DataResult<Tag> result = ((MapEncoder) encoder).encode(value, ops, ops.mapBuilder()).build(this.tag);
            if (result == null) return DataResult.error(() -> "Encoded custom data is not a compound tag");
            return result.flatMap(tag -> tag instanceof CompoundTag compound
                ? DataResult.success(new CustomData(compound))
                : DataResult.error(() -> "Encoded custom data is not a compound tag"));
        } catch (Throwable t) {
            return DataResult.error(() -> "Could not update custom data: " + t);
        }
    }

    public <T> DataResult<T> read(MapDecoder<T> decoder) {
        return this.read(NbtOps.INSTANCE, decoder);
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    public <T> DataResult<T> read(DynamicOps<Tag> ops, MapDecoder<T> decoder) {
        if (decoder == null) return DataResult.error(() -> "Missing map decoder");
        try {
            MapLike<Tag> map = ops.getMap(this.tag).result().orElse(null);
            if (map == null) return DataResult.error(() -> "Expected a compound tag");
            return (DataResult<T>) ((MapDecoder) decoder).decode(ops, map);
        } catch (Throwable t) {
            return DataResult.error(() -> "Could not read custom data: " + t);
        }
    }

    public boolean isEmpty() {
        return this.tag.isEmpty();
    }

    public CompoundTag copyTag() {
        return this.tag.copy();
    }

    public CompoundTag getUnsafe() {
        return this.tag;
    }

    public boolean contains(String key) {
        return this.tag.contains(key);
    }

    public int size() {
        return this.tag.size();
    }

    @Override public boolean equals(Object other) {
        return this == other || (other instanceof CustomData data && this.tag.equals(data.tag));
    }

    @Override public int hashCode() {
        return this.tag.hashCode();
    }

    @Override public String toString() {
        return this.tag.toString();
    }

    /** Compatibility helper: delegates straight to the ItemStack component API now that stacks store components. */
    public static final class HorizonComponents {
        private HorizonComponents() {}

        public static Object get(ItemStack stack, DataComponentType<?> type) {
            if (stack == null || type == null) return null;
            Object value = stack.horizon$getRaw(type);
            return value != null ? value : EMPTY;
        }

        public static void set(ItemStack stack, DataComponentType<?> type, Object value) {
            if (stack == null || type == null) return;
            stack.horizon$setRaw(type, value);
        }

        public static void remove(ItemStack stack, DataComponentType<?> type) {
            if (stack == null || type == null) return;
            stack.horizon$removeRaw(type);
        }
    }
}
