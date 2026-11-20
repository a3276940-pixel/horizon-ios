package dev.horizon.loader;

/**
 * On the JVM's class path, so Horizon finds it with JNI's FindClass: the host's Bridge class (loaded by Knot,
 * which JNI cannot see) is put here once the facade game is up, or the error that stopped it.
 */
public final class HostHandle {
    public static volatile Class<?> bridge;
    public static volatile String error;
    private HostHandle() {}
}
