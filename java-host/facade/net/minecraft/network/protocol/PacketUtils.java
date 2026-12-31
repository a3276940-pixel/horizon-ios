package net.minecraft.network.protocol;

import net.minecraft.network.PacketListener;
import net.minecraft.util.thread.BlockableEventLoop;

/**
 * FACADE PacketUtils: vanilla's NetworkThreadUtils replacement. Horizon calls every handler on the game
 * thread, so the main-thread hop is a no-op; the method exists with vanilla's descriptor because mods
 * inject at its call sites.
 */
public class PacketUtils {
    public PacketUtils() {}

    @SuppressWarnings("rawtypes")
    public static void ensureRunningOnSameThread(Packet packet, PacketListener listener, BlockableEventLoop loop) {
    }
}
