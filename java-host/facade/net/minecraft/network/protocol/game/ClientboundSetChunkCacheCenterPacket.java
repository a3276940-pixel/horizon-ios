package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/** FACADE ClientboundSetChunkCacheCenterPacket: vanilla's chunk cache center update. */
public class ClientboundSetChunkCacheCenterPacket implements Packet<PacketListener> {
    private final int x;
    private final int z;

    public ClientboundSetChunkCacheCenterPacket(int x, int z) {
        this.x = x;
        this.z = z;
    }

    public int getX() { return this.x; }
    public int getZ() { return this.z; }

    @Override public PacketType<ClientboundSetChunkCacheCenterPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleSetChunkCacheCenter(this);
    }
}
