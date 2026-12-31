package net.minecraft.network.protocol.game;

import java.util.function.BiConsumer;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.level.block.state.BlockState;

/** FACADE ClientboundSectionBlocksUpdatePacket: vanilla's multi-block section update packet. */
public class ClientboundSectionBlocksUpdatePacket implements Packet<PacketListener> {
    private SectionPos sectionPos;
    private short[] positions;
    private BlockState[] states;

    public void runUpdates(BiConsumer<BlockPos, BlockState> consumer) {
    }

    @Override public PacketType<ClientboundSectionBlocksUpdatePacket> type() { return null; }

    @Override public void handle(PacketListener listener) {
        if (listener instanceof ClientPacketListener connection) connection.handleChunkBlocksUpdate(this);
    }
}
