package net.minecraft.client.player;

import com.mojang.authlib.GameProfile;
import net.minecraft.client.multiplayer.ClientLevel;

/** FACADE RemotePlayer: another player in Horizon's entity snapshot. */
public class RemotePlayer extends AbstractClientPlayer {
    public RemotePlayer(ClientLevel level, GameProfile profile) { super(level, profile); }
}
