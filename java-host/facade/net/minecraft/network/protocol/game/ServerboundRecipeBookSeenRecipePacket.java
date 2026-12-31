package net.minecraft.network.protocol.game;

import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.item.crafting.display.RecipeDisplayId;

/** FACADE packet: plain data; Horizon encodes it (Outbox op 8). Matches vanilla's record shape. */
public record ServerboundRecipeBookSeenRecipePacket(RecipeDisplayId recipe) implements Packet<ServerGamePacketListener> {
    @Override public PacketType<ServerboundRecipeBookSeenRecipePacket> type() { return null; }
    @Override public void handle(ServerGamePacketListener l) {}
}
