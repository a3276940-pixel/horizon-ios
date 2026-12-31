package net.minecraft.network.protocol.game;

import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.inventory.RecipeBookType;

/** FACADE packet: plain data; Horizon encodes it (Outbox op 7). Matches vanilla's class shape. */
public final class ServerboundRecipeBookChangeSettingsPacket implements Packet<ServerGamePacketListener> {
    private final RecipeBookType bookType;
    private final boolean isOpen;
    private final boolean isFiltering;

    public ServerboundRecipeBookChangeSettingsPacket(RecipeBookType bookType, boolean isOpen, boolean isFiltering) {
        this.bookType = bookType;
        this.isOpen = isOpen;
        this.isFiltering = isFiltering;
    }

    public RecipeBookType bookType() {
        return this.bookType;
    }

    public RecipeBookType getBookType() {
        return this.bookType;
    }

    public boolean isOpen() {
        return this.isOpen;
    }

    public boolean isFiltering() {
        return this.isFiltering;
    }

    @Override public PacketType<ServerboundRecipeBookChangeSettingsPacket> type() { return null; }
    @Override public void handle(ServerGamePacketListener l) {}
}
