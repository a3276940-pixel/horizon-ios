package net.minecraft;

import java.util.UUID;
import java.util.function.Consumer;

/** FACADE Util: the small helpers mods call (the vanilla class drags executors, JFR and OS probing). */
public class Util {
    public static final UUID NIL_UUID = new UUID(0L, 0L);
    public static long getMillis() { return getNanos() / 1000000L; }
    public static long getNanos() { return System.nanoTime(); }
    public static long getEpochMillis() { return System.currentTimeMillis(); }
    public static <T> T make(T object, Consumer<? super T> init) { init.accept(object); return object; }
    public static Util.OS getPlatform() { return Util.OS.WINDOWS; }

    public enum OS { LINUX, SOLARIS, WINDOWS, OSX, UNKNOWN }
}
