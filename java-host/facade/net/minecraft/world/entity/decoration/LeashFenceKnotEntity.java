package net.minecraft.world.entity.decoration;

import net.minecraft.core.BlockPos;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.level.Level;

/** FACADE LeashFenceKnotEntity. */
public class LeashFenceKnotEntity extends BlockAttachedEntity {
    private BlockPos blockPos = BlockPos.ZERO;

    public LeashFenceKnotEntity(EntityType<? extends LeashFenceKnotEntity> type, Level level) {
        super(type, level);
    }

    public LeashFenceKnotEntity(Level level, BlockPos pos) {
        super(null, level);
        if (pos != null) {
            this.blockPos = pos;
            this.setPos(pos.getX() + 0.5, pos.getY() + 0.5, pos.getZ() + 0.5);
        }
    }
}
