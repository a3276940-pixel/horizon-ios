package net.minecraft.network.protocol.game;

import java.util.Set;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.level.Level;

/**
 * FACADE ClientboundLoginPacket: vanilla's login record with real components. Horizon's joinWorld
 * constructs it with the level's simulation distance; Minihud's login mixin reads simulationDistance().
 */
public record ClientboundLoginPacket(
        int playerId,
        boolean hardcore,
        Set<ResourceKey<Level>> levels,
        int maxPlayers,
        int chunkRadius,
        int simulationDistance,
        boolean reducedDebugInfo,
        boolean showDeathScreen,
        boolean doLimitedCrafting,
        CommonPlayerSpawnInfo commonPlayerSpawnInfo,
        boolean enforcesSecureChat) implements Packet<PacketListener> {
    @Override public PacketType<ClientboundLoginPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleLogin(this);
    }
}
