package net.minecraft.client.multiplayer;

import com.mojang.authlib.GameProfile;
import net.minecraft.client.Minecraft;
import net.minecraft.network.Connection;

/** FACADE ClientPacketListener: no packet decoding here; Horizon calls the handle* hooks only where mods inject. */
public class ClientPacketListener extends ClientCommonPacketListenerImpl {
    private final GameProfile horizonProfile;
    public ClientPacketListener(Minecraft mc, Connection connection, CommonListenerCookie cookie) {
        super(mc, connection, cookie);
        this.horizonProfile = new GameProfile(dev.horizon.host.Bridge.playerUuid, dev.horizon.host.Bridge.playerName);
    }
    public GameProfile horizonProfile() { return this.horizonProfile; }
    public GameProfile getLocalGameProfile() { return this.horizonProfile; }
    public Connection getConnection() { return this.connection; }
}
