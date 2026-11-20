package net.minecraft.client.multiplayer;

import net.minecraft.client.renderer.LevelRenderer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.dimension.DimensionType;

/** FACADE ClientLevel. Horizon creates one per joined dimension and keeps time/spawn current. */
public class ClientLevel extends Level {
    private final ClientPacketListener connection;
    public BlockPos horizonSpawn = BlockPos.ZERO;
    public int horizonEntityCount;

    public ClientLevel(ClientPacketListener connection, ClientLevel.ClientLevelData data, ResourceKey<Level> dimension, Holder<DimensionType> type,
                       int viewDistance, int simulationDistance, LevelRenderer renderer, boolean debug, long biomeZoomSeed, int seaLevel) {
        super(dimension, true);
        this.connection = connection;
    }
    public BlockPos horizonSpawnPos() { return this.horizonSpawn; }
    public int getEntityCount() { return this.horizonEntityCount; }
    public static class ClientLevelData { public ClientLevelData() {} }
    public String gatherChunkSourceStats() { return "Client Chunk Cache: (Horizon)"; }
}
