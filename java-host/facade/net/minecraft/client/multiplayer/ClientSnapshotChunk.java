package net.minecraft.client.multiplayer;

import dev.horizon.facade.HorizonBiomes;
import dev.horizon.facade.HorizonBlocks;
import dev.horizon.facade.HorizonWorld;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeManager;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.material.FluidState;

/**
 * FACADE ClientSnapshotChunk: one 16x16 chunk column of Horizon's client world snapshot, served
 * through {@link ClientChunkCache} so mods asking ClientLevel/ClientChunkCache for a chunk (MiniHUD's
 * light-level overlay, Tweakeroo/Litematica block and block-entity helpers) see real snapshot data
 * instead of null.
 *
 * Block states, fluids, heights, biomes and block entities are answered live from HorizonWorld, so
 * they always match ClientLevel's snapshot queries. The inherited {@code sections[]} array is filled
 * lazily (non-air states only) on the first section access and refilled whenever HorizonWorld
 * publishes a new snapshot, so callers walking {@link #getSections()} or
 * {@link #getHighestFilledSectionIndex()} (e.g. MaLiLib's WorldUtils.getHighestSectionYOffset) observe
 * the snapshot's blocks and empty/unloaded chunks stay all-air. An "empty" instance stands in for
 * chunks outside the loaded snapshot region when a caller asks with {@code load=true}, mirroring
 * vanilla's EmptyLevelChunk.
 */
public class ClientSnapshotChunk extends LevelChunk implements BiomeManager.NoiseBiomeSource {
    private final boolean empty;
    /**
     * Identity of the HorizonWorld snapshot the sections were built from. HorizonWorld has no public
     * sequence accessor; its Snapshot allocates a fresh unmodifiable players list on every parse, so
     * the identity of {@link HorizonWorld#players()} changes exactly when the snapshot is replaced or
     * cleared.
     */
    private Object snapshotToken;
    private boolean populated;

    public ClientSnapshotChunk(ClientLevel level, ChunkPos pos) {
        this(level, pos, false);
    }

    public ClientSnapshotChunk(ClientLevel level, ChunkPos pos, boolean empty) {
        super(level, pos);
        this.empty = empty;
    }

    private static Object currentSnapshotToken() {
        return HorizonWorld.players();
    }

    private synchronized void ensurePopulated() {
        if (this.empty) return;
        Object token = currentSnapshotToken();
        if (this.populated && this.snapshotToken == token) return;
        this.populated = true;
        this.snapshotToken = token;
        for (int i = 0; i < this.sections.length; i++) {
            this.sections[i] = new LevelChunkSection();
        }
        if (!HorizonWorld.hasSnapshot() || !HorizonWorld.hasChunkAtChunk(this.chunkPos.x, this.chunkPos.z)) {
            return;
        }
        int minY = HorizonWorld.minYOr(-64);
        int height = HorizonWorld.heightOr(384);
        int minX = this.chunkPos.getMinBlockX();
        int minZ = this.chunkPos.getMinBlockZ();
        BlockPos.MutableBlockPos pos = new BlockPos.MutableBlockPos();
        int endY = minY + height;
        for (int y = minY; y < endY; y++) {
            int index = this.getSectionIndex(y);
            if (index < 0 || index >= this.sections.length) continue;
            LevelChunkSection section = this.sections[index];
            int localY = y & 15;
            for (int lz = 0; lz < 16; lz++) {
                for (int lx = 0; lx < 16; lx++) {
                    pos.set(minX + lx, y, minZ + lz);
                    BlockState state = HorizonWorld.getBlockState(pos);
                    if (!state.isAir()) {
                        section.setBlockState(lx, localY, lz, state);
                    }
                }
            }
        }
    }

    /** Maps a (possibly world or chunk-local, masked) horizontal position into this chunk column. */
    private BlockPos worldPos(int x, int y, int z) {
        return new BlockPos(this.chunkPos.getMinBlockX() + (x & 15), y,
                            this.chunkPos.getMinBlockZ() + (z & 15));
    }

    @Override
    public BlockState getBlockState(BlockPos pos) {
        if (pos == null || this.empty) return HorizonBlocks.airState();
        if ((pos.getX() >> 4) == this.chunkPos.x && (pos.getZ() >> 4) == this.chunkPos.z) {
            return HorizonWorld.getBlockState(pos);
        }
        return HorizonWorld.getBlockState(this.worldPos(pos.getX(), pos.getY(), pos.getZ()));
    }

    @Override
    public BlockState getBlockState(int x, int y, int z) {
        if (this.empty) return HorizonBlocks.airState();
        return HorizonWorld.getBlockState(this.worldPos(x, y, z));
    }

    @Override
    public FluidState getFluidState(BlockPos pos) {
        if (pos == null || this.empty) return HorizonBlocks.airState().getFluidState();
        if ((pos.getX() >> 4) == this.chunkPos.x && (pos.getZ() >> 4) == this.chunkPos.z) {
            return HorizonWorld.getFluidState(pos);
        }
        return HorizonWorld.getFluidState(this.worldPos(pos.getX(), pos.getY(), pos.getZ()));
    }

    @Override
    public int getHeight(Heightmap.Types type, int x, int z) {
        if (this.empty) return this.getMinY();
        return HorizonWorld.getHeight(type, this.chunkPos.getMinBlockX() + (x & 15),
                                      this.chunkPos.getMinBlockZ() + (z & 15));
    }

    @Override
    public Holder<Biome> getNoiseBiome(int quartX, int quartY, int quartZ) {
        if (this.empty) return HorizonBiomes.empty();
        int worldQuartX = (this.chunkPos.getMinBlockX() >> 2) + (quartX & 3);
        int worldQuartZ = (this.chunkPos.getMinBlockZ() >> 2) + (quartZ & 3);
        return HorizonWorld.getNoiseBiome(worldQuartX, quartY, worldQuartZ);
    }

    @Override
    public BlockEntity getBlockEntity(BlockPos pos) {
        if (pos == null || this.empty) return null;
        if ((pos.getX() >> 4) != this.chunkPos.x || (pos.getZ() >> 4) != this.chunkPos.z) return null;
        BlockEntity local = this.blockEntities.get(pos);
        if (local != null) return local;
        if (!HorizonWorld.hasChunkAtChunk(this.chunkPos.x, this.chunkPos.z)) return null;
        return HorizonWorld.getBlockEntity(pos);
    }

    @Override
    public BlockEntity getBlockEntity(BlockPos pos, EntityCreationType type) {
        BlockEntity existing = this.getBlockEntity(pos);
        if (existing != null) return existing;
        return type == EntityCreationType.IMMEDIATE ? super.getBlockEntity(pos, type) : null;
    }

    @Override
    public Map<BlockPos, BlockEntity> getBlockEntities() {
        Map<BlockPos, BlockEntity> map = new HashMap<>();
        if (this.empty) return map;
        if (HorizonWorld.hasChunkAtChunk(this.chunkPos.x, this.chunkPos.z)) {
            for (BlockEntity blockEntity : HorizonWorld.allBlockEntities()) {
                BlockPos pos = blockEntity.getBlockPos();
                if (pos != null && (pos.getX() >> 4) == this.chunkPos.x && (pos.getZ() >> 4) == this.chunkPos.z) {
                    map.put(pos, blockEntity);
                }
            }
        }
        map.putAll(this.blockEntities);
        return map;
    }

    @Override
    public Set<BlockPos> getBlockEntitiesPos() {
        Set<BlockPos> positions = new HashSet<>();
        if (this.empty) return positions;
        if (HorizonWorld.hasChunkAtChunk(this.chunkPos.x, this.chunkPos.z)) {
            for (BlockEntity blockEntity : HorizonWorld.allBlockEntities()) {
                BlockPos pos = blockEntity.getBlockPos();
                if (pos != null && (pos.getX() >> 4) == this.chunkPos.x && (pos.getZ() >> 4) == this.chunkPos.z) {
                    positions.add(pos);
                }
            }
        }
        positions.addAll(this.blockEntities.keySet());
        return positions;
    }

    @Override
    public LevelChunkSection[] getSections() {
        this.ensurePopulated();
        return this.sections;
    }

    @Override
    public LevelChunkSection getSection(int index) {
        this.ensurePopulated();
        if (index < 0 || index >= this.sections.length) return null;
        return this.sections[index];
    }

    @Override
    public boolean isEmpty() {
        if (this.empty) return true;
        this.ensurePopulated();
        for (LevelChunkSection section : this.sections) {
            if (section != null && !section.hasOnlyAir()) return false;
        }
        return true;
    }

    @Override
    public boolean isYSpaceEmpty(int startY, int endY) {
        if (this.empty) return true;
        this.ensurePopulated();
        return super.isYSpaceEmpty(startY, endY);
    }
}
