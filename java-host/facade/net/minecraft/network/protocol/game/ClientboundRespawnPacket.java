package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/** FACADE ClientboundRespawnPacket: vanilla's respawn record carrying the new spawn info and data mask. */
public record ClientboundRespawnPacket(CommonPlayerSpawnInfo commonPlayerSpawnInfo,
                                       byte dataToKeep) implements Packet<PacketListener> {
    public boolean shouldKeep(byte flag) {
        return (this.dataToKeep & flag) != 0;
    }

    @Override public PacketType<ClientboundRespawnPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleRespawn(this);
    }
}
