package net.minecraft.world.level.chunk;

import dev.horizon.facade.HorizonBlocks;
import java.util.function.Predicate;
import net.minecraft.core.Holder;
import net.minecraft.core.Registry;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.FluidState;

/**
 * FACADE LevelChunkSection: a simple 16×16×16 block-state array backing schematic chunks. The
 * array is allocated on first non-air write, so empty sections cost only the object. Sky/block
 * light is served by {@code LevelLightEngine} from the world snapshot, not stored here.
 */
public class LevelChunkSection {
    public static final int SECTION_WIDTH = 16;
    public static final int SECTION_HEIGHT = 16;
    public static final int SECTION_SIZE = 4096;
    public static final int BIOME_CONTAINER_BITS = 2;

    private short nonEmptyBlockCount;
    private short tickingBlockCount;
    private short tickingFluidCount;
    private BlockState[] horizonStates;

    public LevelChunkSection() {}

    public LevelChunkSection(Registry<Biome> biomeRegistry) {
        this();
    }

    public LevelChunkSection(LevelChunkSection other) {
        this();
        if (other != null) {
            this.horizonStates = other.horizonStates != null ? other.horizonStates.clone() : null;
            this.nonEmptyBlockCount = other.nonEmptyBlockCount;
            this.tickingBlockCount = other.tickingBlockCount;
            this.tickingFluidCount = other.tickingFluidCount;
        }
    }

    private static int index(int x, int y, int z) {
        return (y & 15) << 8 | (z & 15) << 4 | (x & 15);
    }

    private static boolean inBounds(int x, int y, int z) {
        return x >= 0 && x < 16 && y >= 0 && y < 16 && z >= 0 && z < 16;
    }

    public BlockState getBlockState(int x, int y, int z) {
        if (!inBounds(x, y, z)) return HorizonBlocks.airState();
        if (this.horizonStates == null) return HorizonBlocks.airState();
        BlockState state = this.horizonStates[index(x, y, z)];
        return state != null ? state : HorizonBlocks.airState();
    }

    public FluidState getFluidState(int x, int y, int z) {
        return this.getBlockState(x, y, z).getFluidState();
    }

    public void acquire() {}

    public void release() {}

    public BlockState setBlockState(int x, int y, int z, BlockState state) {
        return this.setBlockState(x, y, z, state, false);
    }

    public BlockState setBlockState(int x, int y, int z, BlockState state, boolean useLocks) {
        if (state == null) state = HorizonBlocks.airState();
        if (!inBounds(x, y, z)) return HorizonBlocks.airState();
        int idx = index(x, y, z);
        BlockState old = this.horizonStates == null ? null : this.horizonStates[idx];
        if (old == null) old = HorizonBlocks.airState();
        if (old == state) return old;
        if (this.horizonStates == null) {
            if (state.isAir()) return old;
            this.horizonStates = new BlockState[SECTION_SIZE];
        }
        this.horizonStates[idx] = state.isAir() ? null : state;
        if (old.isAir() != state.isAir()) {
            if (state.isAir()) {
                this.nonEmptyBlockCount--;
            } else {
                this.nonEmptyBlockCount++;
            }
        }
        if (old.isRandomlyTicking() != state.isRandomlyTicking()) {
            if (state.isRandomlyTicking()) {
                this.tickingBlockCount++;
            } else {
                this.tickingBlockCount--;
            }
        }
        boolean oldFluid = !old.getFluidState().isEmpty();
        boolean newFluid = !state.getFluidState().isEmpty();
        if (oldFluid != newFluid) {
            if (newFluid) {
                this.tickingFluidCount++;
            } else {
                this.tickingFluidCount--;
            }
        }
        if (this.nonEmptyBlockCount < 0) this.nonEmptyBlockCount = 0;
        if (this.tickingBlockCount < 0) this.tickingBlockCount = 0;
        if (this.tickingFluidCount < 0) this.tickingFluidCount = 0;
        return old;
    }

    public boolean hasOnlyAir() {
        return this.nonEmptyBlockCount == 0 && this.horizonStates == null ? true : this.nonEmptyBlockCount == 0;
    }

    /** Yarn name for {@link #hasOnlyAir()}. */
    public boolean isEmpty() {
        return this.hasOnlyAir();
    }

    public boolean isRandomlyTicking() {
        return this.tickingBlockCount > 0 || this.tickingFluidCount > 0;
    }

    public boolean isRandomlyTickingBlocks() {
        return this.tickingBlockCount > 0;
    }

    public boolean isRandomlyTickingFluids() {
        return this.tickingFluidCount > 0;
    }

    public void recalcBlockCounts() {
        int nonEmpty = 0;
        int tickingBlocks = 0;
        int tickingFluids = 0;
        if (this.horizonStates != null) {
            for (BlockState state : this.horizonStates) {
                if (state == null) continue;
                if (!state.isAir()) nonEmpty++;
                if (state.isRandomlyTicking()) tickingBlocks++;
                if (!state.getFluidState().isEmpty()) tickingFluids++;
            }
        }
        this.nonEmptyBlockCount = (short) Math.min(nonEmpty, Short.MAX_VALUE);
        this.tickingBlockCount = (short) Math.min(tickingBlocks, Short.MAX_VALUE);
        this.tickingFluidCount = (short) Math.min(tickingFluids, Short.MAX_VALUE);
    }

    /** Minimal stub: facade sections keep a plain array, not a PalettedContainer. */
    public PalettedContainer<BlockState> getStates() {
        return null;
    }

    /** Minimal stub: facade sections carry no biome palette. */
    public PalettedContainerRO<Holder<Biome>> getBiomes() {
        return null;
    }

    public Holder<Biome> getNoiseBiome(int x, int y, int z) {
        return dev.horizon.facade.HorizonBiomes.empty();
    }

    public boolean maybeHas(Predicate<BlockState> predicate) {
        if (predicate == null) return false;
        if (this.horizonStates == null) return predicate.test(HorizonBlocks.airState());
        for (BlockState state : this.horizonStates) {
            if (state != null && predicate.test(state)) return true;
        }
        return false;
    }

    public LevelChunkSection copy() {
        return new LevelChunkSection(this);
    }
}
