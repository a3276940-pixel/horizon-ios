package net.minecraft.world.entity.item;

import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE FallingBlockEntity. */
public class FallingBlockEntity extends Entity {
    public FallingBlockEntity(EntityType<? extends FallingBlockEntity> type, Level level) {
        super(type, level);
    }

    public BlockState getBlockState() {
        return dev.horizon.facade.HorizonBlocks.defaultState("minecraft:air");
    }
}
