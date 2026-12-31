package net.minecraft.network.protocol.game;

import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/**
 * FACADE packet: plain data; Horizon encodes it (Outbox op 5). Matches vanilla's class shape
 * ({@code getItem()}) and also exposes the record-style {@code item()} accessor.
 */
public final class ServerboundSelectTradePacket implements Packet<ServerGamePacketListener> {
    private final int item;

    public ServerboundSelectTradePacket(int item) {
        this.item = item;
    }

    public int item() {
        return this.item;
    }

    public int getItem() {
        return this.item;
    }

    @Override public PacketType<ServerboundSelectTradePacket> type() { return null; }
    @Override public void handle(ServerGamePacketListener l) {}
    @Override public String toString() {
        return "SelectTrade{item=" + item + "}";
    }
}
