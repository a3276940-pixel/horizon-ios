package net.minecraft.world.level.block.entity;

import dev.horizon.facade.HorizonNbt;
import dev.horizon.facade.HorizonWorld;
import java.util.Set;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.component.DataComponentMap;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.Tag;
import net.minecraft.network.chat.Component;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.state.BlockState;

/**
 * FACADE BlockEntity: the data Horizon's world snapshot carries for one block entity in the
 * local 3×3 chunk region. Concrete subclasses mirror the vanilla block entity classes mods read
 * (signs, containers, banners, spawners, ...); all else uses dev.horizon.facade.WorldBlockEntity.
 */
public abstract class BlockEntity {
    protected Level level;
    protected final BlockPos worldPosition;
    protected boolean remove;
    private BlockEntityType<?> type;
    private BlockState blockState;
    /** Raw NBT the block entity was loaded from; unknown keys are preserved on save. */
    private CompoundTag horizonRawNbt;
    /** Data components carried by the block entity. */
    private DataComponentMap horizonComponents = DataComponentMap.EMPTY;
    /** Keys owned by the facade's known block-entity payloads; never restored from raw NBT. */
    private static final Set<String> HORIZON_KNOWN_KEYS = Set.of(
        "id", "x", "y", "z", "keepPacked", "components",
        "Items", "CustomName",
        "LootTable", "LootTableSeed", "lock",
        "front_text", "back_text", "is_waxed",
        "Base", "Patterns", "patterns",
        "Command", "SuccessCount", "TrackOutput", "LastOutput",
        "powered", "conditionMet", "auto",
        "SpawnData", "SpawnPotentials", "Delay", "MinSpawnDelay", "MaxSpawnDelay",
        "SpawnCount", "MaxNearbyEntities", "RequiredPlayerRange", "SpawnRange",
        "bees", "Book", "Page", "RecordItem",
        "cooking_time_spent", "cooking_total_time", "lit_time_remaining", "lit_total_time",
        "RecipesUsed", "TransferCooldown", "last_interacted_slot",
        "crafting_ticks_remaining", "triggered", "disabled_slots",
        "CookingTimes", "CookingTotalTimes"
    );

    public BlockEntity(BlockEntityType<?> type, BlockPos pos, BlockState state) {
        this.type = type;
        this.worldPosition = pos != null ? pos : BlockPos.ZERO;
        this.blockState = state;
    }

    /** Used by generated stub subclasses and concrete facade classes whose type/position are set later. */
    protected BlockEntity() {
        this(null, BlockPos.ZERO, null);
    }

    public boolean isValidBlockState(BlockState state) {
        return this.type != null && state != null && this.type.isValid(state);
    }

    public Level getLevel() { return this.level; }
    public void setLevel(Level level) { this.level = level; }
    public boolean hasLevel() { return this.level != null; }
    public BlockPos getBlockPos() { return this.worldPosition; }
    public BlockState getBlockState() {
        if (this.blockState != null) return this.blockState;
        return this.level != null ? this.level.getBlockState(this.worldPosition)
            : HorizonWorld.getBlockState(this.worldPosition);
    }
    public void setBlockState(BlockState state) { this.blockState = state; }
    public BlockEntityType<?> getType() { return this.type; }
    public void horizon$setType(BlockEntityType<?> type) { this.type = type; }
    public boolean isRemoved() { return this.remove; }
    public void setRemoved() { this.remove = true; }
    public void clearRemoved() { this.remove = false; }
    public void setChanged() {}
    public boolean triggerEvent(int id, int param) { return false; }

    // ---- NBT backing + components ----

    /** Hook for subclass payload keys; nothing to load into read-only facade block entities. */
    protected void loadAdditional(CompoundTag tag, HolderLookup.Provider provider) {}

    private void horizon$captureRaw(CompoundTag tag) {
        if (tag == null) {
            this.horizonRawNbt = null;
            this.horizonComponents = DataComponentMap.EMPTY;
            return;
        }
        this.horizonRawNbt = tag.copy();
        this.horizonComponents = HorizonNbt.getComponents(tag);
    }

    public void loadWithComponents(CompoundTag tag, HolderLookup.Provider provider) {
        this.horizon$captureRaw(tag);
        if (tag != null) this.loadAdditional(tag, provider);
    }

    public void loadCustomOnly(CompoundTag tag, HolderLookup.Provider provider) {
        this.horizon$captureRaw(tag);
        if (tag != null) this.loadAdditional(tag, provider);
    }

    /** Hook for subclass payload keys. */
    protected void saveAdditional(CompoundTag tag, HolderLookup.Provider provider) {}

    public CompoundTag saveWithoutMetadata(HolderLookup.Provider provider) {
        CompoundTag tag = new CompoundTag();
        this.saveAdditional(tag, provider);
        if (this.horizonRawNbt != null) {
            for (String key : this.horizonRawNbt.keySet()) {
                if (key == null || HORIZON_KNOWN_KEYS.contains(key) || tag.contains(key)) continue;
                Tag value = this.horizonRawNbt.get(key);
                if (value != null) tag.put(key, value.copy());
            }
        }
        if (this.horizonComponents != null && !this.horizonComponents.isEmpty()) {
            HorizonNbt.putComponents(tag, this.horizonComponents);
        }
        if (!tag.contains("components") && this.horizonRawNbt != null) {
            CompoundTag rawComponents = this.horizonRawNbt.getCompoundOrEmpty("components");
            if (!rawComponents.isEmpty()) tag.put("components", rawComponents.copy());
        }
        return tag;
    }

    public CompoundTag saveWithId(HolderLookup.Provider provider) {
        CompoundTag tag = this.saveWithoutMetadata(provider);
        addEntityType(tag, this.getType());
        return tag;
    }

    public CompoundTag saveWithFullMetadata(HolderLookup.Provider provider) {
        CompoundTag tag = this.saveWithId(provider);
        horizon$writePosition(tag);
        return tag;
    }

    public CompoundTag saveCustomOnly(HolderLookup.Provider provider) {
        return this.saveWithoutMetadata(provider);
    }

    public CompoundTag saveCustomAndMetadata(HolderLookup.Provider provider) {
        CompoundTag tag = this.saveCustomOnly(provider);
        addEntityType(tag, this.getType());
        horizon$writePosition(tag);
        return tag;
    }

    private void horizon$writePosition(CompoundTag tag) {
        tag.putInt("x", this.worldPosition.getX());
        tag.putInt("y", this.worldPosition.getY());
        tag.putInt("z", this.worldPosition.getZ());
    }

    public static void addEntityType(CompoundTag tag, BlockEntityType<?> type) {
        if (tag != null) tag.putString("id", HorizonNbt.blockEntityId(type));
    }

    public static Component parseCustomNameSafe(Tag tag, HolderLookup.Provider provider) {
        return HorizonNbt.parseCustomName(tag);
    }

    public DataComponentMap collectComponents() {
        return this.horizonComponents != null ? this.horizonComponents : DataComponentMap.EMPTY;
    }
    public DataComponentMap components() { return this.collectComponents(); }
    public void setComponents(DataComponentMap components) {
        this.horizonComponents = components != null ? components : DataComponentMap.EMPTY;
    }
    public void applyComponents(DataComponentMap components) {
        if (components == null || components.isEmpty()) return;
        DataComponentMap.Builder builder = DataComponentMap.builder();
        builder.addAll(this.collectComponents());
        builder.addAll(components);
        this.horizonComponents = builder.build();
    }
    public void applyComponentsFromItemStack(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return;
        try {
            DataComponentMap stackComponents = stack.getComponents();
            if (stackComponents == null || stackComponents.isEmpty()) return;
            DataComponentMap.Builder builder = DataComponentMap.builder();
            builder.addAll(this.collectComponents());
            for (DataComponentType<?> type : stackComponents.keySet()) {
                if (type == null) continue;
                Object value = stackComponents.get(type);
                if (value != null) builder.setUnchecked(type, value);
            }
            this.horizonComponents = builder.build();
        } catch (Throwable ignored) {
            // best effort: components are advisory data from the item
        }
    }
    public void removeComponentsFromTag(CompoundTag tag) {
        if (tag != null) tag.remove("components");
    }

    public void horizon$configure(BlockEntityType<?> type, BlockPos pos, BlockState state, Level level) {
        this.type = type;
        this.blockState = state;
        this.level = level;
    }
    @Override public String toString() {
        return getClass().getSimpleName() + "[" + (this.type != null ? this.type.horizon$id() : "?")
            + "@" + this.worldPosition + "]";
    }
}
