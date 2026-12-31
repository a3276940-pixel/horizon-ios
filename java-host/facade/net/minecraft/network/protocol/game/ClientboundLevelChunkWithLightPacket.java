package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/** FACADE ClientboundLevelChunkWithLightPacket: vanilla's full chunk + light packet. */
public class ClientboundLevelChunkWithLightPacket implements Packet<PacketListener> {
    private int x;
    private int z;
    private ClientboundLevelChunkPacketData chunkData;
    private ClientboundLightUpdatePacketData lightData;

    public int getX() { return this.x; }
    public int getZ() { return this.z; }
    public ClientboundLevelChunkPacketData getChunkData() { return this.chunkData; }
    public ClientboundLightUpdatePacketData getLightData() { return this.lightData; }

    @Override public PacketType<ClientboundLevelChunkWithLightPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleLevelChunkWithLight(this);
    }
}
