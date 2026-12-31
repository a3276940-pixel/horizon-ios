package net.minecraft.client.multiplayer;

import java.util.function.Consumer;
import net.minecraft.network.protocol.login.ClientboundCustomQueryPacket;

/**
 * FACADE ClientHandshakePacketListenerImpl: Horizon connects through Bridge.joinWorld instead of the vanilla
 * login handshake, so handleCustomQuery only keeps the status-update Consumer.accept call site Fabric
 * networking injects its custom-query handler into.
 */
public class ClientHandshakePacketListenerImpl {
    public void handleCustomQuery(ClientboundCustomQueryPacket packet) {
        Consumer<Object> updateStatus = value -> { };
        if (packet != null) {
            updateStatus.accept(packet);
        }
    }
}
