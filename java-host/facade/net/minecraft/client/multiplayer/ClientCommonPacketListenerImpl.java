package net.minecraft.client.multiplayer;

import net.minecraft.client.Minecraft;
import net.minecraft.network.Connection;
import net.minecraft.network.protocol.Packet;

/** FACADE ClientCommonPacketListenerImpl: send() hands packets to Horizon. */
public abstract class ClientCommonPacketListenerImpl {
    protected final Minecraft minecraft;
    protected final Connection connection;

    protected ClientCommonPacketListenerImpl(Minecraft mc, Connection connection, CommonListenerCookie cookie) {
        this.minecraft = mc; this.connection = connection;
    }
    public void send(Packet<?> packet) { dev.horizon.facade.Outbox.send(packet); }
}
