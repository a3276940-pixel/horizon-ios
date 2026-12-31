package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/** FACADE ClientboundCommandsPacket: the command tree packet (the facade carries no Brigadier tree). */
public class ClientboundCommandsPacket implements Packet<PacketListener> {
    public ClientboundCommandsPacket() {}

    @Override public PacketType<ClientboundCommandsPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleCommands(this);
    }
}
