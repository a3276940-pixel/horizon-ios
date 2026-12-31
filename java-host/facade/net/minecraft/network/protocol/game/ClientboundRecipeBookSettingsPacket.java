package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.stats.RecipeBookSettings;

/** FACADE ClientboundRecipeBookSettingsPacket: the server's recipe-book open/filtering flags. */
public record ClientboundRecipeBookSettingsPacket(RecipeBookSettings bookSettings) implements Packet<PacketListener> {
    /** Vanilla accessor alias (the component is named bookSettings in the facade contract). */
    public RecipeBookSettings settings() {
        return this.bookSettings;
    }

    @Override public PacketType<ClientboundRecipeBookSettingsPacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleRecipeBookSettings(this);
    }
}
