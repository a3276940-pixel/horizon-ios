package net.minecraft.client.multiplayer;

import com.mojang.authlib.GameProfile;
import dev.horizon.host.Bridge;
import net.minecraft.client.Minecraft;
import net.minecraft.core.RegistryAccess;
import net.minecraft.network.Connection;
import net.minecraft.network.ConnectionProtocol;
import net.minecraft.network.protocol.configuration.ClientboundFinishConfigurationPacket;

/**
 * FACADE ClientConfigurationPacketListenerImpl: Horizon's configuration phase. Fabric's
 * ClientConfigurationNetworkHandlerMixin injects at the constructor RETURN and at the ClientPacketListener
 * NEW in handleConfigurationFinished; MaLiLib's MixinClientConfigurationNetworkHandler injects before
 * Connection.setupInboundProtocol and reads the RegistryAccess.Frozen local.
 */
public class ClientConfigurationPacketListenerImpl extends ClientCommonPacketListenerImpl {
    /** Vanilla field name (field_45597): Fabric's ClientConfigurationNetworkHandlerAccessor reads it. */
    private final GameProfile localGameProfile;

    public ClientConfigurationPacketListenerImpl(Minecraft mc, Connection connection, CommonListenerCookie cookie) {
        super(mc, connection, cookie);
        this.localGameProfile = new GameProfile(Bridge.playerUuid, Bridge.playerName);
    }

    @Override public ConnectionProtocol protocol() { return ConnectionProtocol.CONFIGURATION; }

    public void handleConfigurationFinished(ClientboundFinishConfigurationPacket packet) {
        RegistryAccess.Frozen immutable = RegistryAccess.EMPTY;
        ClientPacketListener play = new ClientPacketListener(this.minecraft, this.connection, null);
        Bridge.horizon$setPendingPlay(play);
        if (immutable != null) {
            this.connection.setupInboundProtocol(null, play);
        }
    }

    /** Horizon's abort/disconnect path: Fabric's ClientConnectionMixin runs its channelInactive hooks here. */
    public void horizon$disconnect() {
        this.connection.channelInactive(null);
    }
}
