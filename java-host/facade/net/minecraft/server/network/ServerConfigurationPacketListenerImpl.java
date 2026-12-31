package net.minecraft.server.network;

import java.util.List;
import net.minecraft.network.Connection;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.protocol.configuration.ServerboundFinishConfigurationPacket;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.network.config.SynchronizeRegistriesTask;
import net.minecraft.server.packs.repository.KnownPack;

/**
 * FACADE ServerConfigurationPacketListenerImpl: the server configuration-phase listener. Horizon does not
 * run the vanilla configuration phase, but Fabric networking/resource-loader inject into the configuration
 * start and finish hooks (SynchronizeRegistriesTask construction, RegistryFriendlyByteBuf.decorator).
 */
public abstract class ServerConfigurationPacketListenerImpl extends ServerCommonPacketListenerImpl {
    public ServerConfigurationPacketListenerImpl(MinecraftServer server, Connection connection, CommonListenerCookie cookie) {
        super(server, connection, cookie);
    }

    public void startConfiguration() {
        List<KnownPack> currentKnownPacks = List.of();
        new SynchronizeRegistriesTask(currentKnownPacks, null);
    }

    public void handleConfigurationFinished(ServerboundFinishConfigurationPacket packet) {
        RegistryFriendlyByteBuf.decorator(null);
    }
}
