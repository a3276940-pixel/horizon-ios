package net.minecraft.network.protocol.game;

import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.item.crafting.display.RecipeDisplayId;

/** FACADE packet: plain data; Horizon encodes it (Outbox op 6). Matches vanilla's record components. */
public record ServerboundPlaceRecipePacket(int containerId, RecipeDisplayId recipe, boolean useMaxItems)
        implements Packet<ServerGamePacketListener> {
    @Override public PacketType<ServerboundPlaceRecipePacket> type() { return null; }
    @Override public void handle(ServerGamePacketListener l) {}
}
