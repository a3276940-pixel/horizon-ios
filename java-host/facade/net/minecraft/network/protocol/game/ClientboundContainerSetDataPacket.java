package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/** FACADE ClientboundContainerSetDataPacket: vanilla's container data-slot update (furnace progress, ...). */
public record ClientboundContainerSetDataPacket(int containerId, int id, int value) implements Packet<PacketListener> {
    public int getContainerId() { return this.containerId; }
    public int getId() { return this.id; }
    public int getValue() { return this.value; }

    @Override public PacketType<ClientboundContainerSetDataPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleContainerSetData(this.containerId, this.id, this.value);
    }
}
