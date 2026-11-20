package net.minecraft.client.player;

import com.mojang.authlib.GameProfile;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.world.entity.player.Player;

/** FACADE AbstractClientPlayer. */
public abstract class AbstractClientPlayer extends Player {
    public final ClientLevel clientLevel;
    public AbstractClientPlayer(ClientLevel level, GameProfile profile) {
        super(level, level.horizonSpawnPos(), 0.0F, profile);
        this.clientLevel = level;
    }
}
