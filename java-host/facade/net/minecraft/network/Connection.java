package net.minecraft.network;

import io.netty.channel.Channel;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.SimpleChannelInboundHandler;
import net.minecraft.network.chat.Component;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketFlow;

/**
 * FACADE Connection: there is no netty pipeline; outgoing packets go straight to Horizon's outbox, and incoming
 * server payloads reach the listeners through Bridge. The channel field and sendPacket() keep vanilla's shape for
 * mods that count packets or disable auto-read.
 */
public class Connection extends SimpleChannelInboundHandler<Packet<?>> {
    private volatile Channel channel;
    private volatile boolean connected = true;
    private volatile PacketListener packetListener;
    private int sentPackets;

    public Connection(PacketFlow receiving) {
    }

    public void send(Packet<?> packet) {
        this.send(packet, null, false);
    }
    public void send(Packet<?> packet, PacketSendListener listener) {
        this.send(packet, listener, false);
    }
    public void send(Packet<?> packet, PacketSendListener listener, boolean flush) {
        this.sendPacket(packet, listener, flush);
    }

    private void sendPacket(Packet<?> packet, PacketSendListener listener, boolean flush) {
        this.sentPackets++;
        dev.horizon.facade.Outbox.send(packet);
    }

    /** Fabric's ClientConnectionMixin injects at HEAD and shadows packetListener/sentPackets. */
    private void validateListener(ProtocolInfo<?> protocol, PacketListener listener) {
    }

    public <T extends PacketListener> void setupInboundProtocol(ProtocolInfo<T> protocol, T listener) {
        this.validateListener(protocol, listener);
        this.packetListener = listener;
    }

    public PacketListener getPacketListener() { return this.packetListener; }

    /** Fabric's ClientConnectionMixin injects at vanilla's onDisconnect call here. */
    public void handleDisconnection() {
        PacketListener listener = this.packetListener;
        if (listener != null) {
            listener.onDisconnect(new DisconnectionDetails(Component.translatable("multiplayer.disconnect.generic")));
        }
    }

    @Override public void channelInactive(ChannelHandlerContext ctx) {
    }

    public boolean isConnected() { return this.connected; }
    public void disconnect(Component reason) { this.connected = false; }

    @Override protected void channelRead0(ChannelHandlerContext ctx, Packet<?> packet) {}
}
