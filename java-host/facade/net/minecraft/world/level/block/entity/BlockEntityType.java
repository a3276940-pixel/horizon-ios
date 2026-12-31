package net.minecraft.world.level.block.entity;

import dev.horizon.facade.HorizonBlockEntities;
import dev.horizon.facade.HorizonNbt;
import net.minecraft.core.BlockPos;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.block.state.BlockState;

/**
 * FACADE BlockEntityType: one canonical type per registry id, shared by the snapshot payloads,
 * {@code BlockEntityType.*} constants (filled by {@link HorizonBlockEntities}) and
 * {@code BuiltInRegistries.BLOCK_ENTITY_TYPE}.
 */
public class BlockEntityType<T extends BlockEntity> {
    private String horizonId = "minecraft:unknown";

    public BlockEntityType() {}
    public BlockEntityType(String id) { this.horizonId = id == null ? "minecraft:unknown" : id; }

    public String horizon$id() { return this.horizonId; }

    public static ResourceLocation getKey(BlockEntityType<?> type) {
        return type == null ? null : ResourceLocation.tryParse(type.horizonId);
    }

    public boolean isValid(BlockState state) {
        return state != null && state.hasBlockEntity();
    }

    public boolean onlyOpCanSetNbt() { return false; }

    @SuppressWarnings("unchecked")
    public T create(BlockPos pos, BlockState state) {
        return (T) HorizonNbt.createBlockEntity(this, pos, state);
    }

    @SuppressWarnings("unchecked")
    public T getBlockEntity(BlockGetter level, BlockPos pos) {
        if (!(level instanceof net.minecraft.world.level.Level l) || pos == null) return null;
        BlockEntity e = l.getBlockEntity(pos);
        return e != null && e.getType() == this ? (T) e : null;
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    public net.minecraft.core.Holder.Reference<BlockEntityType<?>> builtInRegistryHolder() {
        Object h = net.minecraft.core.registries.BuiltInRegistries.BLOCK_ENTITY_TYPE.wrapAsHolder(this);
        return (net.minecraft.core.Holder.Reference<BlockEntityType<?>>) h;
    }

    @Override public String toString() { return "BlockEntityType[" + this.horizonId + "]"; }
}
