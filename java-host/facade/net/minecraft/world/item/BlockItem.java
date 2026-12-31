package net.minecraft.world.item;

import net.minecraft.core.BlockPos;
import net.minecraft.core.component.DataComponentMap;
import net.minecraft.core.component.DataComponents;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.component.CustomData;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.BlockEntityType;

/**
 * FACADE BlockItem: an item that places a block. Only the block identity and the vanilla static
 * block-entity-data helpers are implemented (placement itself is handled by Horizon).
 */
public class BlockItem extends Item {
    private final Block block;

    public BlockItem(Block block, Item.Properties properties) {
        super(properties);
        this.block = block;
    }

    public Block getBlock() {
        return this.block;
    }

    /** Vanilla's static helper: stamps the block entity type id into the tag and stores it as BLOCK_ENTITY_DATA. */
    public static void setBlockEntityData(ItemStack stack, BlockEntityType<?> type, CompoundTag tag) {
        if (stack == null || type == null || tag == null) return;
        tag.remove("id");
        if (tag.isEmpty()) {
            stack.remove(DataComponents.BLOCK_ENTITY_DATA);
        } else {
            BlockEntity.addEntityType(tag, type);
            stack.set(DataComponents.BLOCK_ENTITY_DATA, CustomData.of(tag));
        }
    }

    /** Best-effort: applies the stack's BLOCK_ENTITY_DATA compound to the block entity at pos. */
    public static boolean updateCustomBlockEntityTag(Level level, Player player, BlockPos pos, ItemStack stack) {
        if (level == null || pos == null || stack == null) return false;
        try {
            CustomData data = stack.getOrDefault(DataComponents.BLOCK_ENTITY_DATA, CustomData.EMPTY);
            if (data == null || data.isEmpty()) return false;
            BlockEntity blockEntity = level.getBlockEntity(pos);
            if (blockEntity == null) return false;
            return data.loadInto(blockEntity, level.registryAccess());
        } catch (Throwable ignored) {
            return false;
        }
    }

    protected boolean updateCustomBlockEntityTag(BlockPos pos, Level level, Player player, ItemStack stack, net.minecraft.world.level.block.state.BlockState state) {
        return updateCustomBlockEntityTag(level, player, pos, stack);
    }

    /** Best-effort: copies the stack's components (except BLOCK_ENTITY_DATA) onto the placed block entity. */
    public static void updateBlockEntityComponents(Level level, BlockPos pos, ItemStack stack) {
        if (level == null || pos == null || stack == null) return;
        try {
            BlockEntity blockEntity = level.getBlockEntity(pos);
            if (blockEntity == null) return;
            DataComponentMap components = stack.getComponents();
            if (components == null || components.isEmpty()) return;
            DataComponentMap filtered = components.filter(type -> (Object) type != (Object) DataComponents.BLOCK_ENTITY_DATA);
            blockEntity.setComponents(filtered);
            blockEntity.setChanged();
        } catch (Throwable ignored) {
        }
    }
}
