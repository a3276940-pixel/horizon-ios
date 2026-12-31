package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.chat.Component;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/** FACADE ClientboundPlayerCombatKillPacket: vanilla's death message record. */
public record ClientboundPlayerCombatKillPacket(int playerId, Component message) implements Packet<PacketListener> {
    @Override public PacketType<ClientboundPlayerCombatKillPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handlePlayerCombatKill(this);
    }
}
