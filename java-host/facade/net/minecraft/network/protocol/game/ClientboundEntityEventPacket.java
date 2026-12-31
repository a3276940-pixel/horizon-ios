package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.Level;

/** FACADE ClientboundEntityEventPacket: vanilla's entity event packet (event id 35 is the totem check). */
public class ClientboundEntityEventPacket implements Packet<PacketListener> {
    private final int entityId;
    private final byte eventId;

    public ClientboundEntityEventPacket(int entityId, byte eventId) {
        this.entityId = entityId;
        this.eventId = eventId;
    }

    public Entity getEntity(Level level) {
        if (level instanceof ClientLevel clientLevel) return clientLevel.getEntity(this.entityId);
        return null;
    }

    public byte getEventId() { return this.eventId; }
    public int getEntityId() { return this.entityId; }

    @Override public PacketType<ClientboundEntityEventPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleEntityEvent(this);
    }
}
