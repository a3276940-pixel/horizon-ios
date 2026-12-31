package net.minecraft;

import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.function.Consumer;
import java.util.stream.Collector;
import java.util.stream.Collectors;

/** FACADE Util: the small helpers mods and copied vanilla code call (the vanilla class drags executors, JFR and OS probing). */
public class Util {
    public static final UUID NIL_UUID = new UUID(0L, 0L);
    public static long getMillis() { return getNanos() / 1000000L; }
    public static long getNanos() { return System.nanoTime(); }
    public static long getEpochMillis() { return System.currentTimeMillis(); }
    public static <T> T make(T object, Consumer<? super T> init) { init.accept(object); return object; }
    public static <T> T make(java.util.function.Supplier<T> supplier) { return supplier.get(); }
    public static Util.OS getPlatform() { return Util.OS.WINDOWS; }
    /** Vanilla's mutable-list collector; NbtOps.createList reaches this through ListCodec. */
    public static <T> Collector<T, ?, List<T>> toMutableList() {
        return Collectors.toCollection(ArrayList::new);
    }
    /** Vanilla's equality lookup: list element to index, or -1 when absent (StringRepresentable.fromValues). */
    public static <T> java.util.function.ToIntFunction<T> createIndexLookup(List<T> list) {
        if (list == null) return value -> -1;
        if (list.size() < 8) {
            return value -> list.indexOf(value);
        }
        java.util.Map<T, Integer> map = new java.util.HashMap<>(list.size() * 2);
        for (int i = 0; i < list.size(); i++) map.put(list.get(i), i);
        return value -> {
            Integer index = map.get(value);
            return index == null ? -1 : index;
        };
    }
    /** Vanilla's identity lookup: reference equality, list element to index, or -1 when absent. */
    public static <T> java.util.function.ToIntFunction<T> createIndexIdentityLookup(List<T> list) {
        if (list == null) return value -> -1;
        java.util.IdentityHashMap<T, Integer> map = new java.util.IdentityHashMap<>(list.size() * 2);
        for (int i = 0; i < list.size(); i++) map.put(list.get(i), i);
        return value -> {
            Integer index = map.get(value);
            return index == null ? -1 : index;
        };
    }
    /** Vanilla's array-growth helper used by copied packrat parser caches/scopes. */
    public static int growByHalf(int old, int min) {
        return Math.max(min, old + (old >> 1));
    }

    public enum OS { LINUX, SOLARIS, WINDOWS, OSX, UNKNOWN }
}
