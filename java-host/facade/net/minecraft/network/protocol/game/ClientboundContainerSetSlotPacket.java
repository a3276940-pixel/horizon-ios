package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.item.ItemStack;

/** FACADE ClientboundContainerSetSlotPacket: vanilla's set-slot packet with getters and replayable handle(). */
public class ClientboundContainerSetSlotPacket implements Packet<PacketListener> {
    private final int containerId;
    private final int stateId;
    private final int slot;
    private final ItemStack itemStack;

    public ClientboundContainerSetSlotPacket(int containerId, int stateId, int slot, ItemStack itemStack) {
        this.containerId = containerId;
        this.stateId = stateId;
        this.slot = slot;
        this.itemStack = itemStack != null ? itemStack : ItemStack.EMPTY;
    }

    public int getContainerId() { return this.containerId; }
    public int getSlot() { return this.slot; }
    public ItemStack getItem() { return this.itemStack; }
    public int getStateId() { return this.stateId; }

    @Override public PacketType<ClientboundContainerSetSlotPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleContainerSetSlot(this);
    }
}
