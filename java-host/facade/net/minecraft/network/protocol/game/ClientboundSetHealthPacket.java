package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;

/** FACADE ClientboundSetHealthPacket: vanilla's health/food/saturation update packet. */
public class ClientboundSetHealthPacket implements Packet<PacketListener> {
    private final float health;
    private final int food;
    private final float saturation;

    public ClientboundSetHealthPacket(float health, int food, float saturation) {
        this.health = health;
        this.food = food;
        this.saturation = saturation;
    }

    public float getHealth() { return this.health; }
    public int getFood() { return this.food; }
    public float getSaturation() { return this.saturation; }

    @Override public PacketType<ClientboundSetHealthPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleSetHealth(this);
    }
}
