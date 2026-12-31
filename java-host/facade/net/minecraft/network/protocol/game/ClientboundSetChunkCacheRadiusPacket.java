package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/** FACADE ClientboundSetChunkCacheRadiusPacket: vanilla's view radius update. */
public class ClientboundSetChunkCacheRadiusPacket implements Packet<PacketListener> {
    private final int radius;

    public ClientboundSetChunkCacheRadiusPacket(int radius) {
        this.radius = radius;
    }

    public int getRadius() { return this.radius; }

    @Override public PacketType<ClientboundSetChunkCacheRadiusPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleSetChunkCacheRadius(this);
    }
}
