package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.level.ChunkPos;

/** FACADE ClientboundForgetLevelChunkPacket: vanilla's unload chunk record. */
public record ClientboundForgetLevelChunkPacket(ChunkPos pos) implements Packet<PacketListener> {
    @Override public PacketType<ClientboundForgetLevelChunkPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleForgetLevelChunk(this);
    }
}
