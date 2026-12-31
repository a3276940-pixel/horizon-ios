package net.minecraft.world.item;

import com.mojang.serialization.Codec;
import com.mojang.serialization.MapCodec;
import com.mojang.serialization.codecs.RecordCodecBuilder;
import dev.horizon.facade.HorizonNbt;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.function.Consumer;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.component.DataComponentGetter;
import net.minecraft.core.component.DataComponentHolder;
import net.minecraft.core.component.DataComponentMap;
import net.minecraft.core.component.DataComponentPatch;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.component.TypedDataComponent;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.Tag;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.Mth;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.component.CustomData;
import net.minecraft.world.item.component.TooltipDisplay;
import net.minecraft.world.item.context.UseOnContext;
import net.minecraft.world.level.ItemLike;
import net.minecraft.world.level.Level;

/**
 * FACADE ItemStack: item + count, plus what Horizon knows of its components: the stack's own max stack
 * size (0: the item's), a hash of its components (0: none), damage/max damage and the sparse typed
 * component values set or parsed through the facade API.
 */
public final class ItemStack implements DataComponentHolder {
    public static final ItemStack EMPTY = new ItemStack((Void) null);
    /**
     * Vanilla's codec field bridged to the facade NBT shape ({id, count, components}), so mods that parse
     * item stacks with a codec (MaLiLib inventory/overlay reading, book/jukebox tags) resolve facade stacks.
     */
    public static final Codec<ItemStack> CODEC = CompoundTag.CODEC.xmap(
        (CompoundTag tag) -> ItemStack.parse(null, tag).orElse(EMPTY),
        (ItemStack stack) -> {
            Tag saved = stack.save(null);
            return saved instanceof CompoundTag ct ? ct : new CompoundTag();
        });
    /**
     * Vanilla's map codec field, referenced by copied vanilla classes (HoverEvent.ShowItem, so
     * ComponentSerialization can initialise) and real for the facade NBT shape
     * {@code {id, count?, components?}}.
     */
    public static final MapCodec<ItemStack> MAP_CODEC = RecordCodecBuilder.mapCodec(instance -> instance.group(
        Codec.STRING.fieldOf("id").forGetter(ItemStack::horizon$nbtId),
        Codec.INT.optionalFieldOf("count", 1).forGetter(ItemStack::getCount),
        CompoundTag.CODEC.optionalFieldOf("components", new CompoundTag()).forGetter(ItemStack::horizon$mapComponents)
    ).apply(instance, (String id, Integer count, CompoundTag components) ->
        ItemStack.horizon$fromMap(id, count == null ? 1 : count.intValue(), components)));
    private final Item item;
    private int count;
    public int horizonMaxStack;
    public int horizonComponents;
    public int horizonDamage;
    public int horizonMaxDamage;
    /** Sparse typed components set by mods or decoded from parsed NBT (identity-keyed by type). */
    private Map<DataComponentType<?>, Object> horizonComponentValues;
    /** Raw component tags parsed from NBT, keyed by component id; unknown ones are preserved on save. */
    private Map<String, Tag> horizonRawComponents;
    /** Parsed input compound (kept so unknown top-level keys survive save). */
    private CompoundTag horizonRawNbt;

    private ItemStack(Void v) { this.item = null; this.count = 0; }
    public ItemStack(ItemLike item) { this(item, 1); }
    public ItemStack(ItemLike item, int count) { this.item = item == null ? null : item.asItem(); this.count = count; }
    public ItemStack(Holder<Item> holder) { this(holder == null ? null : holder.value(), 1); }
    public ItemStack(Holder<Item> holder, int count) { this(holder == null ? null : holder.value(), count); }
    public ItemStack(Holder<Item> holder, int count, DataComponentPatch patch) {
        this(holder, count);
        this.applyComponents(patch);
    }

    public boolean isEmpty() { return this == EMPTY || this.item == null || this.count <= 0; }
    public Item getItem() { return this.isEmpty() ? null : this.item; }
    public boolean is(Item i) { return this.getItem() == i; }
    public int getCount() { return this.isEmpty() ? 0 : this.count; }
    public void setCount(int c) { this.count = c; }
    public void grow(int n) { this.setCount(this.count + n); }
    public void shrink(int n) { this.grow(-n); }
    public void limitSize(int max) { if (!this.isEmpty() && this.getCount() > max) this.setCount(max); }

    public int getMaxStackSize() {
        if (this.horizonComponentValues != null) {
            Object value = this.horizonComponentValues.get(DataComponents.MAX_STACK_SIZE);
            if (value instanceof Integer i && i.intValue() > 0) return i.intValue();
        }
        if (this.horizonMaxStack > 0) return this.horizonMaxStack;
        if (this.item == null) return 64;
        return this.item.horizonMaxStack > 0 ? this.item.horizonMaxStack : 64;
    }
    public boolean isStackable() { return this.getMaxStackSize() > 1; }

    // ---- damage / durability bar ----

    public boolean isDamageableItem() { return this.getMaxDamage() > 0; }
    public boolean isDamaged() { return this.getDamageValue() > 0; }

    public int getDamageValue() {
        if (this.horizonDamage > 0) return this.horizonDamage;
        if (this.horizonComponentValues != null) {
            Object value = this.horizonComponentValues.get(DataComponents.DAMAGE);
            if (value instanceof Integer i) return i.intValue();
        }
        return this.horizonDamage;
    }

    public void setDamageValue(int damage) {
        int max = this.getMaxDamage();
        int value = max > 0 ? Mth.clamp(damage, 0, max) : Math.max(0, damage);
        this.horizonDamage = value;
        if (this.horizonComponentValues == null) this.horizonComponentValues = new IdentityHashMap<>();
        this.horizonComponentValues.put(DataComponents.DAMAGE, Integer.valueOf(value));
        if (this.horizonRawComponents != null) this.horizonRawComponents.remove("minecraft:damage");
    }

    public int getMaxDamage() {
        if (this.horizonMaxDamage > 0) return this.horizonMaxDamage;
        if (this.horizonComponentValues != null) {
            Object value = this.horizonComponentValues.get(DataComponents.MAX_DAMAGE);
            if (value instanceof Integer i && i.intValue() > 0) return i.intValue();
        }
        if (this.item != null && this.item.horizonMaxDamage > 0) return this.item.horizonMaxDamage;
        return 0;
    }

    public boolean isBroken() {
        int max = this.getMaxDamage();
        return max > 0 && this.getDamageValue() >= max;
    }

    public boolean isBarVisible() { return this.isDamageableItem() && this.isDamaged(); }

    public int getBarWidth() {
        int max = Math.max(1, this.getMaxDamage());
        int width = Math.round(13.0F - (float) this.getDamageValue() * 13.0F / (float) max);
        return Mth.clamp(width, 0, 13);
    }

    public int getBarColor() {
        int max = this.getMaxDamage();
        if (max <= 0) return Mth.hsvToRgb(0.0F, 1.0F, 1.0F);
        float f = Math.max(0.0F, ((float) max - (float) this.getDamageValue()) / (float) max);
        return Mth.hsvToRgb(f / 3.0F, 1.0F, 1.0F);
    }

    // ---- copies ----

    public ItemStack copy() { return this.copyWithCount(this.count); }

    public ItemStack copyWithCount(int c) {
        if (this.isEmpty()) return EMPTY;
        ItemStack s = new ItemStack(this.item, c);
        s.horizonMaxStack = this.horizonMaxStack;
        s.horizonComponents = this.horizonComponents;
        s.horizonDamage = this.horizonDamage;
        s.horizonMaxDamage = this.horizonMaxDamage;
        if (this.horizonComponentValues != null) {
            s.horizonComponentValues = new IdentityHashMap<>();
            for (Map.Entry<DataComponentType<?>, Object> entry : this.horizonComponentValues.entrySet()) {
                s.horizonComponentValues.put(entry.getKey(), horizon$copyValue(entry.getValue()));
            }
        }
        if (this.horizonRawComponents != null) {
            s.horizonRawComponents = new HashMap<>();
            for (Map.Entry<String, Tag> entry : this.horizonRawComponents.entrySet()) {
                Tag value = entry.getValue();
                s.horizonRawComponents.put(entry.getKey(), value != null ? value.copy() : null);
            }
        }
        if (this.horizonRawNbt != null) s.horizonRawNbt = this.horizonRawNbt.copy();
        return s;
    }

    private static Object horizon$copyValue(Object value) {
        if (value instanceof CustomData data) return CustomData.of(data.copyTag());
        if (value instanceof Tag tag) return tag.copy();
        return value;
    }

    public void copyFrom(ItemStack other) {
        if (other == null || other == this || this == EMPTY) return;
        this.count = other == EMPTY ? 0 : other.count;
        this.horizonMaxStack = other.horizonMaxStack;
        this.horizonComponents = other.horizonComponents;
        this.horizonDamage = other.horizonDamage;
        this.horizonMaxDamage = other.horizonMaxDamage;
        this.horizonComponentValues = null;
        if (other.horizonComponentValues != null) {
            this.horizonComponentValues = new IdentityHashMap<>();
            for (Map.Entry<DataComponentType<?>, Object> entry : other.horizonComponentValues.entrySet()) {
                this.horizonComponentValues.put(entry.getKey(), horizon$copyValue(entry.getValue()));
            }
        }
        this.horizonRawComponents = null;
        if (other.horizonRawComponents != null) {
            this.horizonRawComponents = new HashMap<>();
            for (Map.Entry<String, Tag> entry : other.horizonRawComponents.entrySet()) {
                Tag value = entry.getValue();
                this.horizonRawComponents.put(entry.getKey(), value != null ? value.copy() : null);
            }
        }
        this.horizonRawNbt = other.horizonRawNbt != null ? other.horizonRawNbt.copy() : null;
    }

    public ItemStack split(int n) { int k = Math.min(n, this.getCount()); ItemStack r = this.copyWithCount(k); this.shrink(k); return r; }
    public ItemStack copyAndClear() { if (this.isEmpty()) return EMPTY; ItemStack r = this.copy(); this.setCount(0); return r; }

    // ---- components ----

    public DataComponentMap getPrototype() {
        if (this.item == null) return DataComponentMap.EMPTY;
        DataComponentMap prototype = this.item.components();
        return prototype != null ? prototype : DataComponentMap.EMPTY;
    }

    @Override
    public DataComponentMap getComponents() {
        DataComponentMap own = this.horizon$ownComponentMap();
        DataComponentMap prototype = this.getPrototype();
        if (own.isEmpty()) return prototype;
        if (prototype == null || prototype.isEmpty()) return own;
        return DataComponentMap.composite(prototype, own);
    }

    public DataComponentMap immutableComponents() {
        DataComponentMap components = this.getComponents();
        if (components == null || components.isEmpty()) return DataComponentMap.EMPTY;
        DataComponentMap.Builder builder = DataComponentMap.builder();
        builder.addAll(components);
        return builder.build();
    }

    public DataComponentPatch getComponentsPatch() {
        DataComponentPatch.Builder builder = DataComponentPatch.builder();
        if (this.horizonComponentValues != null) {
            for (Map.Entry<DataComponentType<?>, Object> entry : this.horizonComponentValues.entrySet()) {
                if (entry.getKey() != null && entry.getValue() != null) {
                    builder.setUnchecked(entry.getKey(), entry.getValue());
                }
            }
        }
        if (this.horizonDamage > 0 && (this.horizonComponentValues == null || !this.horizonComponentValues.containsKey(DataComponents.DAMAGE))) {
            builder.setUnchecked(DataComponents.DAMAGE, Integer.valueOf(this.horizonDamage));
        }
        if (this.horizonMaxDamage > 0 && (this.horizonComponentValues == null || !this.horizonComponentValues.containsKey(DataComponents.MAX_DAMAGE))) {
            builder.setUnchecked(DataComponents.MAX_DAMAGE, Integer.valueOf(this.horizonMaxDamage));
        }
        return builder.build();
    }

    @Override
    @SuppressWarnings("unchecked")
    public <T> T get(DataComponentType<? extends T> type) {
        if (type == null || this.isEmpty()) return null;
        Object key = type;
        if (key == DataComponents.DAMAGE && this.horizonDamage != 0) return (T) Integer.valueOf(this.horizonDamage);
        if (key == DataComponents.MAX_DAMAGE && this.horizonMaxDamage > 0) return (T) Integer.valueOf(this.horizonMaxDamage);
        if (key == DataComponents.MAX_STACK_SIZE && this.horizonMaxStack > 0) return (T) Integer.valueOf(this.horizonMaxStack);
        if (this.horizonComponentValues != null) {
            Object value = this.horizonComponentValues.get(type);
            if (value != null) return (T) value;
        }
        DataComponentMap prototype = this.getPrototype();
        if (prototype != null && prototype != DataComponentMap.EMPTY) {
            T value = prototype.get(type);
            if (value != null) return value;
        }
        return null;
    }

    @Override
    public <T> T getOrDefault(DataComponentType<? extends T> type, T fallback) {
        T value = this.get(type);
        return value != null ? value : fallback;
    }

    @Override
    public boolean has(DataComponentType<?> type) {
        if (type == null || this.isEmpty()) return false;
        if (this.horizonComponentValues != null && this.horizonComponentValues.containsKey(type)) return true;
        Object key = type;
        if (key == DataComponents.DAMAGE && this.horizonDamage != 0) return true;
        if (key == DataComponents.MAX_DAMAGE && this.horizonMaxDamage > 0) return true;
        if (key == DataComponents.MAX_STACK_SIZE && this.horizonMaxStack > 0) return true;
        DataComponentMap prototype = this.getPrototype();
        return prototype != null && prototype != DataComponentMap.EMPTY && prototype.has(type);
    }

    public <T> T set(DataComponentType<T> type, T value) {
        if (type == null) return null;
        T old = this.get(type);
        if (value == null) {
            this.horizon$removeRaw(type);
            return old;
        }
        this.horizon$setRaw(type, value);
        return old;
    }

    public <T> T remove(DataComponentType<T> type) {
        if (type == null) return null;
        T old = this.get(type);
        this.horizon$removeRaw(type);
        return old;
    }

    public <T> T update(DataComponentType<T> type, T defaultValue, T value, java.util.function.BiFunction<? super T, ? super T, ? extends T> updater) {
        T current = value != null ? value : this.getOrDefault(type, defaultValue);
        T updated = updater == null ? current : updater.apply(current, defaultValue);
        return this.set(type, updated);
    }

    public <T> T update(DataComponentType<T> type, T defaultValue, java.util.function.UnaryOperator<T> updater) {
        T current = this.getOrDefault(type, defaultValue);
        T updated = updater == null ? current : updater.apply(current);
        return this.set(type, updated);
    }

    public <T> void copyFrom(DataComponentType<T> type, DataComponentGetter getter) {
        if (type == null) return;
        if (getter == null) {
            this.remove(type);
            return;
        }
        T value = getter.get(type);
        if (value != null) this.set(type, value);
        else this.remove(type);
    }

    /** Raw accessors for CustomData.HorizonComponents and other erased callers. */
    @SuppressWarnings({"unchecked", "rawtypes"})
    public Object horizon$getRaw(DataComponentType<?> type) {
        if (type == null) return null;
        return this.get((DataComponentType) type);
    }

    public void horizon$setRaw(DataComponentType<?> type, Object value) {
        if (type == null) return;
        if (value == null) {
            this.horizon$removeRaw(type);
            return;
        }
        if (this.horizonComponentValues == null) this.horizonComponentValues = new IdentityHashMap<>();
        this.horizonComponentValues.put(type, value);
        String id = DataComponentType.horizon$idOf(type);
        if (id != null && this.horizonRawComponents != null) this.horizonRawComponents.remove(id);
        this.horizon$updateSnapshotField(type, value);
    }

    public Object horizon$removeRaw(DataComponentType<?> type) {
        if (type == null) return null;
        Object old = this.horizon$getRaw(type);
        if (this.horizonComponentValues != null) {
            this.horizonComponentValues.remove(type);
            if (this.horizonComponentValues.isEmpty()) this.horizonComponentValues = null;
        }
        String id = DataComponentType.horizon$idOf(type);
        if (id != null && this.horizonRawComponents != null) this.horizonRawComponents.remove(id);
        this.horizon$updateSnapshotField(type, null);
        return old;
    }

    private void horizon$updateSnapshotField(DataComponentType<?> type, Object value) {
        Object key = type;
        if (key == DataComponents.DAMAGE) this.horizonDamage = value instanceof Integer i ? i.intValue() : 0;
        else if (key == DataComponents.MAX_DAMAGE) this.horizonMaxDamage = value instanceof Integer i ? i.intValue() : 0;
        else if (key == DataComponents.MAX_STACK_SIZE) this.horizonMaxStack = value instanceof Integer i ? i.intValue() : 0;
    }

    private void horizon$syncDamageFromComponents() {
        if (this.horizonComponentValues == null) return;
        Object damage = this.horizonComponentValues.get(DataComponents.DAMAGE);
        if (damage instanceof Integer i) this.horizonDamage = i.intValue();
        Object maxDamage = this.horizonComponentValues.get(DataComponents.MAX_DAMAGE);
        if (maxDamage instanceof Integer i) this.horizonMaxDamage = i.intValue();
        Object maxStack = this.horizonComponentValues.get(DataComponents.MAX_STACK_SIZE);
        if (maxStack instanceof Integer i) this.horizonMaxStack = i.intValue();
    }

    private DataComponentMap horizon$ownComponentMap() {
        final Map<DataComponentType<?>, Object> values = new IdentityHashMap<>();
        if (this.horizonComponentValues != null) values.putAll(this.horizonComponentValues);
        if (this.horizonDamage > 0 && !values.containsKey(DataComponents.DAMAGE)) values.put(DataComponents.DAMAGE, Integer.valueOf(this.horizonDamage));
        if (this.horizonMaxDamage > 0 && !values.containsKey(DataComponents.MAX_DAMAGE)) values.put(DataComponents.MAX_DAMAGE, Integer.valueOf(this.horizonMaxDamage));
        if (this.horizonMaxStack > 0 && !values.containsKey(DataComponents.MAX_STACK_SIZE)) values.put(DataComponents.MAX_STACK_SIZE, Integer.valueOf(this.horizonMaxStack));
        if (values.isEmpty()) return DataComponentMap.EMPTY;
        return new DataComponentMap() {
            @SuppressWarnings("unchecked")
            @Override public <T> T get(DataComponentType<? extends T> type) {
                return type == null ? null : (T) values.get(type);
            }
            @Override public boolean has(DataComponentType<?> type) {
                return type != null && values.containsKey(type);
            }
            @Override public Set<DataComponentType<?>> keySet() {
                return Collections.unmodifiableSet(new LinkedHashSet<>(values.keySet()));
            }
            @Override public int size() { return values.size(); }
            @Override public boolean isEmpty() { return values.isEmpty(); }
        };
    }

    public void applyComponents(DataComponentMap components) {
        if (components == null) return;
        Map<DataComponentType<?>, Object> copy = new IdentityHashMap<>();
        for (TypedDataComponent<?> component : components) {
            if (component == null || component.type() == null || component.value() == null) continue;
            copy.put(component.type(), component.value());
        }
        this.horizonComponentValues = copy.isEmpty() ? null : copy;
        this.horizonRawComponents = null;
        this.horizon$syncDamageFromComponents();
    }

    public void applyComponents(DataComponentPatch patch) {
        if (patch == null || patch.isEmpty()) return;
        if (this.horizonComponentValues == null) this.horizonComponentValues = new IdentityHashMap<>();
        for (Map.Entry<DataComponentType<?>, Optional<?>> entry : patch.entrySet()) {
            DataComponentType<?> type = entry.getKey();
            if (type == null) continue;
            Optional<?> value = entry.getValue();
            String id = DataComponentType.horizon$idOf(type);
            if (value != null && value.isPresent()) {
                this.horizonComponentValues.put(type, value.get());
                if (id != null && this.horizonRawComponents != null) this.horizonRawComponents.remove(id);
                this.horizon$updateSnapshotField(type, value.get());
            } else {
                this.horizonComponentValues.remove(type);
                if (id != null && this.horizonRawComponents != null) this.horizonRawComponents.remove(id);
                this.horizon$updateSnapshotField(type, null);
            }
        }
        if (this.horizonComponentValues.isEmpty()) this.horizonComponentValues = null;
    }

    public void applyComponentsAndValidate(DataComponentPatch patch) {
        try {
            this.applyComponents(patch);
        } catch (Throwable ignored) {
            // best effort: never crash a mod applying a component patch
        }
    }

    public boolean is(net.minecraft.tags.TagKey<Item> tag) { return false; }
    public boolean is(java.util.function.Predicate<Holder<Item>> predicate) { return predicate.test(new Holder.Reference<>(getItem())); }
    public boolean is(Holder<Item> holder) { return holder != null && holder.value() == this.getItem(); }
    public Holder<Item> getItemHolder() { return new Holder.Reference<>(this.getItem()); }

    public Component getHoverName() {
        if (this.isEmpty()) return Component.literal("Air");
        Component custom = this.get(DataComponents.CUSTOM_NAME);
        if (custom != null) return custom;
        Component itemName = this.get(DataComponents.ITEM_NAME);
        if (itemName != null) return itemName;
        return Component.literal(this.item != null && this.item.horizonId != null ? this.item.horizonId : "air");
    }

    public Component getCustomName() {
        return this.get(DataComponents.CUSTOM_NAME);
    }

    public Component getItemName() {
        return this.get(DataComponents.ITEM_NAME);
    }

    public Component getStyledHoverName() {
        return this.getHoverName();
    }

    public InteractionResult use(Level level, Player player, InteractionHand hand) {
        return InteractionResult.PASS;
    }

    public InteractionResult useOn(UseOnContext context) {
        return InteractionResult.PASS;
    }

    public boolean hasFoil() {
        return false;
    }

    public List<Component> getTooltipLines(Item.TooltipContext context, Player player, TooltipFlag flag) {
        List<Component> lines = new ArrayList<>();
        if (!this.isEmpty()) {
            lines.add(this.getHoverName());
        }
        return lines;
    }

    @SuppressWarnings({"rawtypes", "unchecked"})
    public void addToTooltip(DataComponentType type, Item.TooltipContext context, TooltipDisplay display, Consumer<Component> consumer, TooltipFlag flag) {
        if (type == null || consumer == null) return;
    }

    /** MaLiLib wraps the Item.appendHoverText call and the addToTooltip call at vanilla's ordinal 21. */
    @SuppressWarnings({"rawtypes", "unchecked"})
    public void addDetailsToTooltip(Item.TooltipContext context, TooltipDisplay display, Player player, TooltipFlag flag, Consumer<Component> consumer) {
        Item item = this.getItem();
        if (item == null) return;
        item.appendHoverText(this, context, display, consumer, flag);
        if (consumer == null) return;
        this.addToTooltip(DataComponents.MAX_DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_STACK_SIZE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_STACK_SIZE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_STACK_SIZE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_STACK_SIZE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_STACK_SIZE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_STACK_SIZE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.DAMAGE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.MAX_STACK_SIZE, context, display, consumer, flag);
        this.addToTooltip(DataComponents.DAMAGE, context, display, consumer, flag);
    }

    // ---- NBT ({id, count, components, ...preserved top-level keys}) ----

    private String horizon$nbtId() {
        return this.item != null && this.item.horizonId != null && !this.item.horizonId.isEmpty()
            ? this.item.horizonId : "minecraft:air";
    }

    private static ItemStack horizon$fromIdCount(String id, int count) {
        CompoundTag tag = new CompoundTag();
        if (id != null) tag.putString("id", id);
        tag.putInt("count", count);
        return ItemStack.parse(null, tag).orElse(EMPTY);
    }

    private static ItemStack horizon$fromMap(String id, int count, CompoundTag components) {
        CompoundTag tag = new CompoundTag();
        if (id != null) tag.putString("id", id);
        tag.putInt("count", count);
        if (components != null && !components.isEmpty()) tag.put("components", components.copy());
        return ItemStack.parse(null, tag).orElse(EMPTY);
    }

    private CompoundTag horizon$mapComponents() {
        CompoundTag components = this.horizon$encodeOwnComponents();
        return components != null ? components : new CompoundTag();
    }

    private void horizon$putRawComponent(String key, Tag tag) {
        if (key == null || tag == null) return;
        if (this.horizonRawComponents == null) this.horizonRawComponents = new HashMap<>();
        this.horizonRawComponents.put(key, tag);
    }

    private CompoundTag horizon$encodeOwnComponents() {
        CompoundTag out = new CompoundTag();
        if (this.horizonRawComponents != null && !this.horizonRawComponents.isEmpty()) {
            for (Map.Entry<String, Tag> entry : this.horizonRawComponents.entrySet()) {
                String key = entry.getKey();
                Tag value = entry.getValue();
                if (key != null && value != null) out.put(key, value.copy());
            }
        }
        if (this.horizonComponentValues != null && !this.horizonComponentValues.isEmpty()) {
            DataComponentMap.Builder builder = DataComponentMap.builder();
            for (Map.Entry<DataComponentType<?>, Object> entry : this.horizonComponentValues.entrySet()) {
                DataComponentType<?> type = entry.getKey();
                Object value = entry.getValue();
                if (type == null || value == null) continue;
                String id = DataComponentType.horizon$idOf(type);
                if (id == null || id.isEmpty()) continue;
                if (this.horizonRawComponents != null && this.horizonRawComponents.containsKey(id)) continue;
                builder.setUnchecked(type, value);
            }
            DataComponentMap map = builder.build();
            if (!map.isEmpty()) {
                CompoundTag tmp = new CompoundTag();
                HorizonNbt.putComponents(tmp, map);
                CompoundTag encoded = tmp.getCompoundOrEmpty("components");
                if (!encoded.isEmpty()) {
                    for (String id : encoded.keySet()) {
                        Tag value = encoded.get(id);
                        if (id != null && value != null) out.put(id, value);
                    }
                }
            }
        }
        if (this.horizonDamage > 0 && !out.contains("minecraft:damage")) {
            out.putInt("minecraft:damage", this.horizonDamage);
        }
        if (this.horizonMaxDamage > 0 && !out.contains("minecraft:max_damage")) {
            out.putInt("minecraft:max_damage", this.horizonMaxDamage);
        }
        return out;
    }

    private CompoundTag horizon$writeTo(CompoundTag tag) {
        if (this.isEmpty()) return tag;
        tag.putString("id", this.horizon$nbtId());
        tag.putInt("count", this.count);
        CompoundTag components = this.horizon$encodeOwnComponents();
        if (!components.isEmpty()) tag.put("components", components);
        else tag.remove("components");
        return tag;
    }

    /** Serializes to the 1.21.5 item stack shape: {id, count, components}, preserving parsed extra keys. */
    public Tag save(HolderLookup.Provider provider) {
        CompoundTag base = this.horizonRawNbt != null ? this.horizonRawNbt.copy() : new CompoundTag();
        return this.horizon$writeTo(base);
    }

    public Tag save(HolderLookup.Provider provider, Tag prefix) {
        if (!(prefix instanceof CompoundTag ct)) return this.save(provider);
        if (!this.isEmpty() && this.horizonRawNbt != null) {
            for (String key : this.horizonRawNbt.keySet()) {
                if (key == null || key.equals("id") || key.equals("count") || key.equals("components")) continue;
                if (!ct.contains(key)) {
                    Tag value = this.horizonRawNbt.get(key);
                    if (value != null) ct.put(key, value.copy());
                }
            }
        }
        return this.horizon$writeTo(ct);
    }

    /**
     * Parses a generated item-stack compound ({id, count, components}). Unknown ids, malformed tags and
     * count <= 0 yield Optional.empty; air yields Optional.of(EMPTY). Never throws.
     */
    public static Optional<ItemStack> parse(HolderLookup.Provider provider, Tag tag) {
        if (!(tag instanceof CompoundTag ct)) return Optional.empty();
        try {
            String id = ct.getStringOr("id", "");
            if (id == null || id.isEmpty()) return Optional.empty();
            if (id.equals("minecraft:air") || id.equals("air")) return Optional.of(EMPTY);
            ResourceLocation rl = ResourceLocation.tryParse(id);
            if (rl == null) return Optional.empty();
            Object found = BuiltInRegistries.ITEM.getOptional(rl).orElse(null);
            if (!(found instanceof Item item)) return Optional.empty();
            int count = ct.contains("count") ? ct.getIntOr("count", 1) : 1;
            if (count <= 0) return Optional.empty();
            ItemStack stack = new ItemStack(item, count);
            stack.horizonRawNbt = ct.copy();
            CompoundTag components = ct.getCompoundOrEmpty("components");
            if (components != null && !components.isEmpty()) {
                stack.horizonComponents = components.hashCode();
                for (String key : components.keySet()) {
                    if (key == null) continue;
                    Tag valueTag = components.get(key);
                    if (valueTag != null) stack.horizon$putRawComponent(key, valueTag.copy());
                }
                try {
                    DataComponentMap decoded = HorizonNbt.getComponents(ct);
                    if (decoded != null && !decoded.isEmpty()) {
                        for (TypedDataComponent<?> component : decoded) {
                            if (component == null || component.type() == null || component.value() == null) continue;
                            if (stack.horizonComponentValues == null) stack.horizonComponentValues = new IdentityHashMap<>();
                            stack.horizonComponentValues.put(component.type(), component.value());
                        }
                        stack.horizon$syncDamageFromComponents();
                    }
                } catch (Throwable ignored) {
                    // keep raw component tags; decoding is best effort
                }
            }
            return Optional.of(stack);
        } catch (Throwable ignored) {
            return Optional.empty();
        }
    }

    public static boolean matches(ItemStack a, ItemStack b) { return a == b || (a.getCount() == b.getCount() && isSameItemSameComponents(a, b)); }
    public static boolean isSameItem(ItemStack a, ItemStack b) { return a.getItem() == b.getItem(); }
    public static boolean isSameItemSameComponents(ItemStack a, ItemStack b) {
        if (a == null || b == null) return a == b;
        if (a.isEmpty() || b.isEmpty()) return a.isEmpty() && b.isEmpty();
        if (a.getItem() != b.getItem()) return false;
        if (a.horizonDamage != b.horizonDamage || a.horizonMaxDamage != b.horizonMaxDamage) return false;
        boolean aRich = (a.horizonComponentValues != null && !a.horizonComponentValues.isEmpty())
            || (a.horizonRawComponents != null && !a.horizonRawComponents.isEmpty());
        boolean bRich = (b.horizonComponentValues != null && !b.horizonComponentValues.isEmpty())
            || (b.horizonRawComponents != null && !b.horizonRawComponents.isEmpty());
        if (aRich && bRich) {
            int aValues = a.horizonComponentValues == null ? 0 : a.horizonComponentValues.size();
            int bValues = b.horizonComponentValues == null ? 0 : b.horizonComponentValues.size();
            if (aValues != bValues) return false;
            if (aValues > 0) {
                for (Map.Entry<DataComponentType<?>, Object> entry : a.horizonComponentValues.entrySet()) {
                    if (!java.util.Objects.equals(entry.getValue(), b.horizonComponentValues.get(entry.getKey()))) return false;
                }
            }
            int aRaw = a.horizonRawComponents == null ? 0 : a.horizonRawComponents.size();
            int bRaw = b.horizonRawComponents == null ? 0 : b.horizonRawComponents.size();
            if (aRaw != bRaw) return false;
            if (aRaw > 0) {
                for (Map.Entry<String, Tag> entry : a.horizonRawComponents.entrySet()) {
                    if (!java.util.Objects.equals(entry.getValue(), b.horizonRawComponents.get(entry.getKey()))) return false;
                }
            }
            return true;
        }
        return a.horizonComponents == b.horizonComponents;
    }
    @Override public String toString() { return this.getCount() + " " + (this.isEmpty() ? "air" : this.item.horizonId); }
}
