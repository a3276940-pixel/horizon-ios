package net.minecraft.world.level.chunk;

import it.unimi.dsi.fastutil.longs.LongSet;
import java.util.function.BooleanSupplier;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.lighting.LevelLightEngine;
import net.minecraft.world.level.chunk.status.ChunkStatus;

/**
 * FACADE ChunkSource: the minimal chunk manager base shared by ClientChunkCache and Litematica's
 * ChunkManagerSchematic / Tweakeroo's FakeChunkManager. Subclasses provide the actual chunks and light
 * engine; the helpers here mirror vanilla's default implementation.
 */
public abstract class ChunkSource implements LightChunkGetter, AutoCloseable {
    protected ChunkSource() {
    }

    public LevelChunk getChunk(int chunkX, int chunkZ, boolean load) {
        return (LevelChunk) this.getChunk(chunkX, chunkZ, ChunkStatus.FULL, load);
    }

    public LevelChunk getChunkNow(int chunkX, int chunkZ) {
        ChunkAccess chunk = this.getChunk(chunkX, chunkZ, ChunkStatus.FULL, false);
        return chunk instanceof LevelChunk levelChunk ? levelChunk : null;
    }

    public LightChunk getChunkForLighting(int chunkX, int chunkZ) {
        return this.getChunkNow(chunkX, chunkZ);
    }

    public boolean hasChunk(int chunkX, int chunkZ) {
        return this.getChunkNow(chunkX, chunkZ) != null;
    }

    public abstract ChunkAccess getChunk(int chunkX, int chunkZ, ChunkStatus status, boolean load);

    public abstract void tick(BooleanSupplier hasTimeLeft, boolean tickChunks);

    public void onSectionEmptinessChanged(int chunkX, int sectionY, int chunkZ, boolean empty) {
    }

    public abstract String gatherStats();

    public abstract int getLoadedChunksCount();

    @Override
    public void close() {
    }

    public abstract LevelLightEngine getLightEngine();

    public void setSpawnSettings(boolean spawnMonsters) {
    }

    public boolean updateChunkForced(ChunkPos pos, boolean forced) {
        return false;
    }

    public LongSet getForceLoadedChunks() {
        return LongSet.of();
    }
}
