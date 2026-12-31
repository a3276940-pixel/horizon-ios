package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.item.crafting.display.RecipeDisplay;

/** FACADE ClientboundPlaceGhostRecipePacket: vanilla's ghost recipe display packet record. */
public record ClientboundPlaceGhostRecipePacket(int containerId, RecipeDisplay recipeDisplay) implements Packet<PacketListener> {
    @Override public PacketType<ClientboundPlaceGhostRecipePacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handlePlaceRecipe(this);
    }
}
