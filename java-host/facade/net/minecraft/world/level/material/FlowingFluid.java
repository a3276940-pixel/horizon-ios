package net.minecraft.world.level.material;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.phys.Vec3;

/**
 * FACADE FlowingFluid: {@code Fluids.WATER}/{@code FLOWING_WATER}/{@code LAVA}/{@code FLOWING_LAVA}
 * are instances of this class; queries answer from the carried FluidState.
 */
public class FlowingFluid extends Fluid {
    public FlowingFluid() { super(); }

    public Fluid getFlowing() { return this; }
    public Fluid getSource() { return this; }
    public FluidState getSource(boolean falling) {
        return new FluidState(this, 8, !falling, falling);
    }
    public FluidState getFlowing(int amount, boolean falling) {
        int a = Math.max(1, Math.min(8, amount));
        return new FluidState(this, a, a == 8 && !falling, falling);
    }
    public boolean isSource(FluidState state) { return state != null && state.isSource(); }
    public int getAmount(FluidState state) { return state != null ? state.getAmount() : 0; }
    public float getHeight(FluidState state, BlockGetter level, BlockPos pos) {
        return state != null ? state.getHeight(level, pos) : 0.0F;
    }
    public float getOwnHeight(FluidState state) { return state != null ? state.getOwnHeight() : 0.0F; }
    public float getExplosionResistance() { return 100.0F; }
    public int getTickDelay(LevelReader level) { return 5; }
    public Vec3 getFlow(BlockGetter level, BlockPos pos, FluidState state) { return Vec3.ZERO; }
    public int getSlopeFindDistance(LevelReader level) { return 4; }
    public int getDropOff(LevelReader level) { return 1; }
    public net.minecraft.world.phys.shapes.VoxelShape getShape(FluidState state, BlockGetter level, BlockPos pos) {
        return state != null ? state.getShape(level, pos) : net.minecraft.world.phys.shapes.Shapes.empty();
    }
}
