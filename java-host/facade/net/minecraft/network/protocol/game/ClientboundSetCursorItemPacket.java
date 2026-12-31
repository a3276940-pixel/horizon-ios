package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.item.ItemStack;

/** FACADE ClientboundSetCursorItemPacket: vanilla's carried (cursor) stack update, replayable via handle(). */
public record ClientboundSetCursorItemPacket(ItemStack contents) implements Packet<PacketListener> {
    public ClientboundSetCursorItemPacket {
        if (contents == null) contents = ItemStack.EMPTY;
    }

    public ItemStack getContents() { return this.contents; }

    @Override public PacketType<ClientboundSetCursorItemPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleSetCursorItem(this.contents);
    }
}
