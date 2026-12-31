package net.minecraft.client.multiplayer;

import net.minecraft.client.Minecraft;
import net.minecraft.network.Connection;
import net.minecraft.network.ConnectionProtocol;
import net.minecraft.network.DisconnectionDetails;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketFlow;
import net.minecraft.network.protocol.common.ClientboundCustomPayloadPacket;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload;

/** FACADE ClientCommonPacketListenerImpl: send() hands packets to Horizon. */
public abstract class ClientCommonPacketListenerImpl implements PacketListener {
    protected final Minecraft minecraft;
    protected final Connection connection;

    protected ClientCommonPacketListenerImpl(Minecraft mc, Connection connection, CommonListenerCookie cookie) {
        this.minecraft = mc; this.connection = connection;
    }
    public void send(Packet<?> packet) { dev.horizon.facade.Outbox.send(packet); }
    /** True: outgoing packets may be sent (MaLiLib's IPluginClientPlayHandler.sendPlayPayload gates on this). */
    public boolean shouldHandleMessage(Packet<?> packet) { return true; }
    public void handleCustomPayload(ClientboundCustomPayloadPacket packet) { this.handleCustomPayload(packet.payload()); }
    protected void handleCustomPayload(CustomPacketPayload payload) {}

    /** PacketListener plumbing: the configuration/play subclasses override protocol(). */
    @Override public PacketFlow flow() { return PacketFlow.CLIENTBOUND; }
    @Override public ConnectionProtocol protocol() { return ConnectionProtocol.CONFIGURATION; }
    @Override public void onDisconnect(DisconnectionDetails details) {}
    @Override public boolean isAcceptingMessages() { return true; }
}
