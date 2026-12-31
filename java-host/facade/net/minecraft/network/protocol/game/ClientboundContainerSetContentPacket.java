package net.minecraft.network.protocol.game;

import java.util.List;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.item.ItemStack;

/** FACADE ClientboundContainerSetContentPacket: vanilla's full container content record, replayable via handle(). */
public record ClientboundContainerSetContentPacket(int containerId, int stateId, List<ItemStack> items,
                                                   ItemStack carriedItem) implements Packet<PacketListener> {
    public ClientboundContainerSetContentPacket {
        if (items == null) items = List.of();
        if (carriedItem == null) carriedItem = ItemStack.EMPTY;
    }

    @Override public PacketType<ClientboundContainerSetContentPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleContainerContent(this);
    }
}
