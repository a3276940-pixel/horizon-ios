package net.minecraft.network.protocol.game;

import it.unimi.dsi.fastutil.objects.Object2IntMap;
import it.unimi.dsi.fastutil.objects.Object2IntOpenHashMap;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/** FACADE ClientboundAwardStatsPacket: vanilla's statistics award packet record. */
public record ClientboundAwardStatsPacket(Object2IntMap<?> stats) implements Packet<PacketListener> {
    public ClientboundAwardStatsPacket {
        if (stats == null) stats = new Object2IntOpenHashMap<>();
    }

    @Override public PacketType<ClientboundAwardStatsPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleAwardStats(this);
    }
}
