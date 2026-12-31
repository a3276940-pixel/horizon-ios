package net.minecraft.network.protocol.game;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.core.BlockPos;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE ClientboundBlockUpdatePacket: vanilla's single block update packet. */
public class ClientboundBlockUpdatePacket implements Packet<PacketListener> {
    private final BlockPos pos;
    private final BlockState blockState;

    public ClientboundBlockUpdatePacket(BlockPos pos, BlockState blockState) {
        this.pos = pos;
        this.blockState = blockState;
    }

    public BlockState getBlockState() { return this.blockState; }
    public BlockPos getPos() { return this.pos; }

    @Override public PacketType<ClientboundBlockUpdatePacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleBlockUpdate(this);
    }
}
