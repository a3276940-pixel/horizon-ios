package net.minecraft.world.level.chunk;

import dev.horizon.facade.HorizonBiomes;
import dev.horizon.facade.HorizonBlocks;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import java.util.function.BiConsumer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderLookup;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.levelgen.blending.BlendingData;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructureStart;
import net.minecraft.world.level.lighting.ChunkSkyLightSources;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.ticks.TickContainerAccess;

/**
 * FACADE ChunkAccess: a section-backed chunk model usable both by Horizon's client level stubs and
 * by Litematica's schematic chunks (which subclass LevelChunk / ChunkAccess and store their own data).
 * Sections are always non-null and lazily allocate block arrays on first non-air write.
 */
public abstract class ChunkAccess implements LevelHeightAccessor, LightChunk {
    public static final int NO_FILLED_SECTION = -1;

    protected final ChunkPos chunkPos;
    protected final LevelHeightAccessor levelHeightAccessor;
    protected final LevelChunkSection[] sections;
    protected final Map<BlockPos, BlockEntity> blockEntities = new HashMap<>();

    private volatile boolean unsaved;
    private long inhabitedTime;
    protected ChunkSkyLightSources horizonSkyLightSources;

    protected ChunkAccess(ChunkPos pos, LevelHeightAccessor heightAccessor) {
        this.chunkPos = pos != null ? pos : new ChunkPos(0, 0);
        this.levelHeightAccessor = heightAccessor != null ? heightAccessor : LevelHeightAccessor.create(-64, 384);
        int count = Math.max(0, this.levelHeightAccessor.getSectionsCount());
        this.sections = new LevelChunkSection[count];
        for (int i = 0; i < count; i++) {
            this.sections[i] = new LevelChunkSection();
        }
    }

    protected ChunkAccess(Level level, ChunkPos pos) {
        this(pos, (LevelHeightAccessor) level);
    }

    public ChunkPos getPos() {
        return this.chunkPos;
    }

    public LevelChunkSection[] getSections() {
        return this.sections;
    }

    public LevelChunkSection getSection(int index) {
        if (index < 0 || index >= this.sections.length) return null;
        return this.sections[index];
    }

    @Override
    public int getMinY() {
        return this.levelHeightAccessor.getMinY();
    }

    @Override
    public int getHeight() {
        return this.levelHeightAccessor.getHeight();
    }

    private LevelChunkSection horizonSection(int y) {
        int index = this.getSectionIndex(y);
        if (index < 0 || index >= this.sections.length) return null;
        return this.sections[index];
    }

    @Override
    public BlockState getBlockState(BlockPos pos) {
        if (pos == null) return HorizonBlocks.airState();
        int y = pos.getY();
        LevelChunkSection section = this.horizonSection(y);
        if (section == null || section.hasOnlyAir()) return HorizonBlocks.airState();
        return section.getBlockState(pos.getX() & 15, y & 15, pos.getZ() & 15);
    }

    public BlockState getBlockState(int x, int y, int z) {
        LevelChunkSection section = this.horizonSection(y);
        if (section == null || section.hasOnlyAir()) return HorizonBlocks.airState();
        return section.getBlockState(x & 15, y & 15, z & 15);
    }

    @Override
    public FluidState getFluidState(BlockPos pos) {
        return this.getBlockState(pos).getFluidState();
    }

    public FluidState getFluidState(int x, int y, int z) {
        return this.getBlockState(x, y, z).getFluidState();
    }

    @Override
    public BlockEntity getBlockEntity(BlockPos pos) {
        return pos == null ? null : this.blockEntities.get(pos);
    }

    public BlockState setBlockState(BlockPos pos, BlockState state) {
        return this.setBlockState(pos, state, 3);
    }

    public abstract BlockState setBlockState(BlockPos pos, BlockState state, int flags);

    public int getHeight(Heightmap.Types type, int x, int z) {
        int localX = x & 15;
        int localZ = z & 15;
        for (int y = this.getMaxY(); y >= this.getMinY(); y--) {
            if (!this.getBlockState(localX, y, localZ).isAir()) {
                return y + 1;
            }
        }
        return this.getMinY();
    }

    public int getHighestFilledSectionIndex() {
        LevelChunkSection[] sections = this.getSections();
        for (int i = sections.length - 1; i >= 0; i--) {
            LevelChunkSection section = sections[i];
            if (section != null && !section.hasOnlyAir()) return i;
        }
        return NO_FILLED_SECTION;
    }

    public boolean isYSpaceEmpty(int startY, int endY) {
        int from = Math.max(startY, this.getMinY());
        int to = Math.min(endY, this.getMaxY());
        for (int y = from; y <= to; y += 16) {
            LevelChunkSection section = this.horizonSection(y);
            if (section != null && !section.hasOnlyAir()) return false;
        }
        return true;
    }

    public Map<Structure, StructureStart> getAllStarts() {
        return Collections.emptyMap();
    }

    public Set<BlockPos> getBlockEntitiesPos() {
        return new HashSet<>(this.blockEntities.keySet());
    }

    public long getInhabitedTime() {
        return this.inhabitedTime;
    }

    public void setInhabitedTime(long time) {
        this.inhabitedTime = time;
    }

    public void incrementInhabitedTime(long delta) {
        this.inhabitedTime += delta;
    }

    public boolean isUnsaved() {
        return this.unsaved;
    }

    public void markUnsaved() {
        this.unsaved = true;
    }

    public boolean tryMarkSaved() {
        if (this.unsaved) {
            this.unsaved = false;
            return true;
        }
        return false;
    }

    public CompoundTag getBlockEntityNbt(BlockPos pos) {
        return null;
    }

    public CompoundTag getBlockEntityNbtForSaving(BlockPos pos, HolderLookup.Provider registries) {
        return null;
    }

    public void setBlockEntityNbt(CompoundTag tag) {
    }

    public Holder<Biome> getNoiseBiome(int quartX, int quartY, int quartZ) {
        return HorizonBiomes.empty();
    }

    @Override
    public ChunkSkyLightSources getSkyLightSources() {
        return this.horizonSkyLightSources;
    }

    public void initializeLightSources() {
    }

    @Override
    public void findBlockLightSources(BiConsumer<BlockPos, BlockState> consumer) {
    }

    public ChunkStatus getPersistedStatus() {
        return ChunkStatus.FULL;
    }

    public TickContainerAccess<Block> getBlockTicks() {
        return null;
    }

    public TickContainerAccess<Fluid> getFluidTicks() {
        return null;
    }

    public ChunkAccess.PackedTicks getTicksForSerialization(long gameTime) {
        return null;
    }

    public net.minecraft.world.level.chunk.UpgradeData getUpgradeData() {
        return null;
    }

    public BlendingData getBlendingData() {
        return null;
    }

    public LevelHeightAccessor getHeightAccessorForGeneration() {
        return this;
    }

    /** Vanilla stores packed tick lists here; facade chunks carry none. */
    public record PackedTicks(java.util.List blocks, java.util.List fluids) {
    }
}
