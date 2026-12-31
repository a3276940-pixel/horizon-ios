package net.minecraft.world.level.block.piston;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.state.BlockState;

/**
 * FACADE PistonStructureResolver: enough of vanilla's push-order resolver for the mods that inspect or
 * extend the push limit (TweakerMore's pistorder / custom push limit mixin injects at the three {@code 12}
 * constants in {@link #addBlockLine}). A line longer than the limit is rejected as in vanilla.
 */
public class PistonStructureResolver {
    public static final int MAX_PUSH_DEPTH = 12;
    protected final Level level;
    protected final BlockPos pistonPos;
    protected final boolean extending;
    protected final BlockPos startPos;
    protected final Direction pushDirection;
    protected final List<BlockPos> toPush = new ArrayList<>();
    protected final List<BlockPos> toDestroy = new ArrayList<>();
    protected final Direction pistonDirection;

    public PistonStructureResolver(Level level, BlockPos pistonPos, Direction direction, boolean extending) {
        this.level = level;
        this.pistonPos = pistonPos;
        this.extending = extending;
        this.pistonDirection = direction;
        this.pushDirection = extending ? direction : direction.getOpposite();
        this.startPos = pistonPos.relative(this.pushDirection, 2);
    }

    public boolean resolve() {
        this.toPush.clear();
        this.toDestroy.clear();
        BlockState state = this.level != null ? this.level.getBlockState(this.startPos) : null;
        if (state == null || state.isAir()) return true;
        return this.addBlockLine(this.startPos, this.pushDirection);
    }

    /** Three limit checks carry literal 12 (the push limit) so TweakerMore's ModifyExpressionValue applies. */
    private boolean addBlockLine(BlockPos pos, Direction direction) {
        if (this.level == null || pos == null) return false;
        BlockState state = this.level.getBlockState(pos);
        if (state == null || state.isAir()) return true;
        int i = 1;
        if (i + this.toPush.size() > 12) return false;
        while (i > 0 && this.toPush.size() + i > 12) {
            i--;
        }
        if (this.toPush.size() + i > 12) return false;
        if (!this.toPush.contains(pos)) this.toPush.add(pos);
        return true;
    }

    public Direction getPushDirection() { return this.pushDirection; }
    public List<BlockPos> getToPush() { return this.toPush; }
    public List<BlockPos> getToDestroy() { return this.toDestroy; }
}
