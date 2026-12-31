package net.minecraft.client.multiplayer;

import dev.horizon.facade.HorizonWorld;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.BooleanSupplier;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LightLayer;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkSource;
import net.minecraft.world.level.chunk.DataLayer;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.lighting.LayerLightEventListener;
import net.minecraft.world.level.lighting.LayerLightSectionStorage;
import net.minecraft.world.level.lighting.LevelLightEngine;

/**
 * FACADE ClientChunkCache: the client level's chunk source. Chunks in the snapshot region are
 * materialized as cache entries backed by {@link ClientSnapshotChunk} (so mods reaching
 * {@code level.getChunk(...)} or the cache directly observe real snapshot sections, heights, biomes
 * and block entities). A shared empty chunk stands in for chunks outside the loaded snapshot region
 * when {@code load=true}, as vanilla's EmptyLevelChunk does. The light engine answers snapshot light
 * so callers reaching {@code level.getLightEngine()} or {@code getChunkSource().getLightEngine()}
 * observe the same values as ClientLevel.getBrightness/getRawBrightness.
 */
public class ClientChunkCache extends ChunkSource {
    final ClientLevel level;
    private final LevelLightEngine lightEngine;
    private final Object chunkLock = new Object();
    private final Map<Long, ClientSnapshotChunk> snapshotChunks = new HashMap<>();
    /**
     * Snapshot identity the cached chunks and empty chunk belong to. HorizonWorld has no public
     * sequence accessor; its Snapshot builds a fresh unmodifiable players list on every parse, so
     * {@link HorizonWorld#players()}'s identity changes exactly when the snapshot is replaced or
     * cleared.
     */
    private Object snapshotToken;
    private ClientSnapshotChunk emptyChunk;

    public ClientChunkCache(ClientLevel level) {
        this(level, 0);
    }

    public ClientChunkCache(ClientLevel level, int viewDistance) {
        this.level = level;
        this.lightEngine = new HorizonClientLightEngine(this);
    }

    @Override
    public LevelLightEngine getLightEngine() {
        return this.lightEngine;
    }

    @Override
    public LevelChunk getChunk(int chunkX, int chunkZ, ChunkStatus status, boolean load) {
        Object token = HorizonWorld.players();
        synchronized (this.chunkLock) {
            if (this.snapshotToken != token) {
                this.snapshotChunks.clear();
                this.emptyChunk = null;
                this.snapshotToken = token;
            }
            if (!HorizonWorld.hasChunkAtChunk(chunkX, chunkZ)) {
                if (!load) return null;
                if (this.emptyChunk == null) {
                    this.emptyChunk = new ClientSnapshotChunk(this.level, ChunkPos.ZERO, true);
                }
                return this.emptyChunk;
            }
            long key = ((long) chunkX << 32) | (chunkZ & 0xffffffffL);
            ClientSnapshotChunk chunk = this.snapshotChunks.get(key);
            if (chunk == null) {
                chunk = new ClientSnapshotChunk(this.level, new ChunkPos(chunkX, chunkZ));
                this.snapshotChunks.put(key, chunk);
            }
            return chunk;
        }
    }

    @Override
    public ClientLevel getLevel() {
        return this.level;
    }

    @Override
    public void tick(BooleanSupplier hasTimeLeft, boolean tickChunks) {
    }

    @Override
    public String gatherStats() {
        return "Client Chunk Cache: (Horizon)";
    }

    @Override
    public int getLoadedChunksCount() {
        List<Player> players = HorizonWorld.players();
        if (players == null || players.isEmpty()) return 0;
        Player center = null;
        for (Player player : players) {
            if (player instanceof LocalPlayer) {
                center = player;
                break;
            }
        }
        if (center == null) center = players.get(0);
        if (center == null) return 0;
        BlockPos pos = center.blockPosition();
        if (pos == null) return 0;
        int centerX = pos.getX() >> 4;
        int centerZ = pos.getZ() >> 4;
        int count = 0;
        for (int dx = -2; dx <= 2; dx++) {
            for (int dz = -2; dz <= 2; dz++) {
                if (HorizonWorld.hasChunkAtChunk(centerX + dx, centerZ + dz)) count++;
            }
        }
        return count;
    }

    @Override
    public boolean hasChunk(int chunkX, int chunkZ) {
        return HorizonWorld.hasChunkAtChunk(chunkX, chunkZ);
    }

    public static final class HorizonClientLightEngine extends LevelLightEngine {
        private final LayerLightEventListener skyListener;
        private final LayerLightEventListener blockListener;

        public HorizonClientLightEngine(ClientChunkCache cache) {
            super(cache, true, true);
            this.skyListener = new HorizonSnapshotListener(LightLayer.SKY);
            this.blockListener = new HorizonSnapshotListener(LightLayer.BLOCK);
        }

        @Override
        public LayerLightEventListener getLayerListener(LightLayer layer) {
            return layer == LightLayer.SKY ? this.skyListener : this.blockListener;
        }

        @Override
        public int getRawBrightness(BlockPos pos, int skyDarken) {
            return HorizonWorld.getRawBrightness(pos, skyDarken);
        }

        @Override
        public boolean lightOnInColumn(long sectionPos) {
            return true;
        }

        @Override
        public LayerLightSectionStorage.SectionType getDebugSectionType(LightLayer layer, SectionPos pos) {
            return LayerLightSectionStorage.SectionType.LIGHT_ONLY;
        }

        @Override
        public String getDebugData(LightLayer layer, SectionPos pos) {
            return "";
        }

        public static final class HorizonSnapshotListener implements LayerLightEventListener {
            private final LightLayer layer;

            public HorizonSnapshotListener(LightLayer layer) {
                this.layer = layer;
            }

            @Override
            public DataLayer getDataLayerData(SectionPos pos) {
                return null;
            }

            @Override
            public int getLightValue(BlockPos pos) {
                return HorizonWorld.getBrightness(this.layer, pos);
            }

            @Override
            public void checkBlock(BlockPos pos) {
            }

            @Override
            public boolean hasLightWork() {
                return false;
            }

            @Override
            public int runLightUpdates() {
                return 0;
            }

            @Override
            public void updateSectionStatus(SectionPos pos, boolean notEmitted) {
            }

            @Override
            public void setLightEnabled(ChunkPos pos, boolean enable) {
            }

            @Override
            public void propagateLightSources(ChunkPos pos) {
            }
        }
    }
}
