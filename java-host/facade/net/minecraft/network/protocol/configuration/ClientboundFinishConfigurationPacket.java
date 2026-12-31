package net.minecraft.network.protocol.configuration;

/** FACADE ClientboundFinishConfigurationPacket: singleton marker; Horizon calls handleConfigurationFinished directly. */
public class ClientboundFinishConfigurationPacket {
    public static final ClientboundFinishConfigurationPacket INSTANCE = new ClientboundFinishConfigurationPacket();

    private ClientboundFinishConfigurationPacket() {}
}
