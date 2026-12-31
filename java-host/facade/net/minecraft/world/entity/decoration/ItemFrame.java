package net.minecraft.world.entity.decoration;

import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;

/** FACADE ItemFrame: stores the displayed item and its wall placement. */
public class ItemFrame extends HangingEntity {
    private ItemStack item = ItemStack.EMPTY;
    private BlockPos blockPos = BlockPos.ZERO;
    private Direction direction = Direction.NORTH;

    public ItemFrame(EntityType<? extends ItemFrame> type, Level level) {
        super(type, level);
    }

    public ItemFrame(Level level, BlockPos pos, Direction direction) {
        super(null, level);
        this.horizon$setPlacement(pos, direction);
    }

    public ItemFrame(EntityType<? extends ItemFrame> type, Level level, BlockPos pos, Direction direction) {
        super(type, level);
        this.horizon$setPlacement(pos, direction);
    }

    private void horizon$setPlacement(BlockPos pos, Direction direction) {
        if (pos != null) {
            this.blockPos = pos;
            this.setPos(pos.getX(), pos.getY(), pos.getZ());
        }
        if (direction != null) {
            this.direction = direction;
        }
    }

    public ItemStack getItem() {
        return this.item != null ? this.item : ItemStack.EMPTY;
    }

    public void setItem(ItemStack stack) {
        this.setItem(stack, false);
    }

    public void setItem(ItemStack stack, boolean updateNeighbours) {
        this.item = stack == null ? ItemStack.EMPTY : stack;
    }
}
