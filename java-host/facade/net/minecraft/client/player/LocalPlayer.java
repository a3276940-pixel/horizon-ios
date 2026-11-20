package net.minecraft.client.player;

import com.mojang.authlib.GameProfile;
import net.minecraft.client.ClientRecipeBook;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.stats.StatsCounter;
import net.minecraft.world.level.GameType;

/** FACADE LocalPlayer: Horizon's own player, mirrored once per tick. */
public class LocalPlayer extends AbstractClientPlayer {
    protected final Minecraft minecraft;
    public final ClientPacketListener connection;
    private final ClientRecipeBook recipeBook;
    public GameType horizonGameMode = GameType.SURVIVAL;

    public LocalPlayer(Minecraft mc, ClientLevel level, ClientPacketListener connection, StatsCounter stats, ClientRecipeBook recipeBook, boolean lastShift, boolean lastSprint) {
        super(level, connection == null ? new GameProfile(java.util.UUID.randomUUID(), "Player") : connection.horizonProfile());
        this.minecraft = mc;
        this.connection = connection;
        this.recipeBook = recipeBook;
    }
    public ClientRecipeBook getRecipeBook() { return this.recipeBook; }
    @Override public boolean isSpectator() { return this.horizonGameMode == GameType.SPECTATOR; }
    @Override public boolean isCreative() { return this.horizonGameMode == GameType.CREATIVE; }
}
