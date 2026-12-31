package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/** FACADE ClientboundContainerClosePacket: vanilla's server-side container close for the current menu. */
public record ClientboundContainerClosePacket(int containerId) implements Packet<PacketListener> {
    public int getContainerId() { return this.containerId; }

    @Override public PacketType<ClientboundContainerClosePacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleContainerClose(this.containerId);
    }
}
