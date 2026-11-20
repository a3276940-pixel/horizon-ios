package dev.horizon.facade;

import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

/** Called by every generated stub body: which facade members were hit but are not implemented yet. */
public final class Miss {
    public static final Map<String, int[]> HITS = new ConcurrentHashMap<>();
    public static boolean print = Boolean.getBoolean("horizon.printMiss");
    public static void hit(String member) {
        int[] c = HITS.computeIfAbsent(member, k -> new int[1]);
        if (c[0]++ == 0 && print) System.out.println("[facade-miss] " + member);
    }
    public static net.minecraft.world.level.block.state.BlockState blockState(net.minecraft.core.BlockPos p) { hit("Level.getBlockState (Horizon world query, not wired yet)"); return null; }
    public static String report() {
        StringBuilder sb = new StringBuilder();
        new TreeMap<>(HITS).forEach((k, v) -> sb.append(String.format("%6d  %s%n", v[0], k)));
        return sb.toString();
    }
}
