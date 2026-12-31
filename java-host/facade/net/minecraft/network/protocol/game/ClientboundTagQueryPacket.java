package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/** FACADE ClientboundTagQueryPacket: vanilla's NBT query response packet. */
public class ClientboundTagQueryPacket implements Packet<PacketListener> {
    private final int transactionId;
    private final CompoundTag tag;

    public ClientboundTagQueryPacket(int transactionId, CompoundTag tag) {
        this.transactionId = transactionId;
        this.tag = tag;
    }

    public int getTransactionId() { return this.transactionId; }
    public CompoundTag getTag() { return this.tag; }

    @Override public boolean isSkippable() { return true; }

    @Override public PacketType<ClientboundTagQueryPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleTagQueryPacket(this);
    }
}
