package net.minecraft.network.protocol.game;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.UUID;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/** FACADE ClientboundPlayerInfoRemovePacket: vanilla's player-list removals (profile UUIDs). */
public record ClientboundPlayerInfoRemovePacket(List<UUID> profileIds) implements Packet<PacketListener> {
    public ClientboundPlayerInfoRemovePacket {
        profileIds = profileIds == null ? List.of() : Collections.unmodifiableList(new ArrayList<>(profileIds));
    }

    @Override public PacketType<ClientboundPlayerInfoRemovePacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handlePlayerInfoRemove(this);
    }
}
