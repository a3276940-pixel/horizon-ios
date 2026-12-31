package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.chat.Component;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.inventory.MenuType;

/** FACADE ClientboundOpenScreenPacket: vanilla's open-container screen packet. */
public class ClientboundOpenScreenPacket implements Packet<PacketListener> {
    private final int containerId;
    private final MenuType<?> type;
    private final Component title;

    public ClientboundOpenScreenPacket(int containerId, MenuType<?> type, Component title) {
        this.containerId = containerId;
        this.type = type;
        this.title = title;
    }

    public int getContainerId() { return this.containerId; }
    public MenuType<?> getType() { return this.type; }
    public Component getTitle() { return this.title; }

    @Override public PacketType<ClientboundOpenScreenPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleOpenScreen(this);
    }
}
