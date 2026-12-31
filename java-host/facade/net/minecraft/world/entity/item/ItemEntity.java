package net.minecraft.world.entity.item;

import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.Vec3;

/** FACADE ItemEntity: stores the dropped item stack and its motion. */
public class ItemEntity extends Entity {
    private ItemStack item = ItemStack.EMPTY;

    public ItemEntity(EntityType<? extends ItemEntity> type, Level level) {
        super(type, level);
    }

    public ItemEntity(Level level, double x, double y, double z, ItemStack stack) {
        this(level, x, y, z, stack, 0.0, 0.0, 0.0);
    }

    public ItemEntity(Level level, double x, double y, double z, ItemStack stack,
                      double deltaX, double deltaY, double deltaZ) {
        super(null, level);
        this.setPos(x, y, z);
        this.horizon$setOldPos(x, y, z);
        this.setDeltaMovement(new Vec3(deltaX, deltaY, deltaZ));
        this.setItem(stack);
    }

    public ItemStack getItem() {
        return this.item != null ? this.item : ItemStack.EMPTY;
    }

    public void setItem(ItemStack stack) {
        this.item = stack == null ? ItemStack.EMPTY : stack;
    }

    public int getAge() {
        return 0;
    }

    public Entity getOwner() {
        return null;
    }
}
