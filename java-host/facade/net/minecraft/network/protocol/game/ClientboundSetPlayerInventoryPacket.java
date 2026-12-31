package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.item.ItemStack;

/** FACADE ClientboundSetPlayerInventoryPacket: vanilla's direct player-inventory slot update (0..40). */
public record ClientboundSetPlayerInventoryPacket(int slot, ItemStack contents) implements Packet<PacketListener> {
    public ClientboundSetPlayerInventoryPacket {
        if (contents == null) contents = ItemStack.EMPTY;
    }

    public int getSlot() { return this.slot; }
    public ItemStack getContents() { return this.contents; }

    @Override public PacketType<ClientboundSetPlayerInventoryPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleSetPlayerInventory(this.slot, this.contents);
    }
}
