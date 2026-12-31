package net.minecraft.network.protocol.game;

import it.unimi.dsi.fastutil.ints.Int2ObjectMap;
import net.minecraft.network.HashedStack;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketType;
import net.minecraft.world.inventory.ClickType;

/** FACADE packet: plain data; Horizon encodes it. */
public record ServerboundContainerClickPacket(int containerId, int stateId, short slotNum, byte buttonNum, ClickType clickType,
                                              Int2ObjectMap<HashedStack> changedSlots, HashedStack carriedItem) implements Packet<ServerGamePacketListener> {
    @Override public PacketType<ServerboundContainerClickPacket> type() { return null; }
    @Override public void handle(ServerGamePacketListener l) {}
    @Override public String toString() {
        return "ContainerClick{container=" + containerId + " state=" + stateId + " slot=" + slotNum + " button=" + buttonNum + " type=" + clickType + " changed=" + changedSlots.keySet() + "}";
    }
}
