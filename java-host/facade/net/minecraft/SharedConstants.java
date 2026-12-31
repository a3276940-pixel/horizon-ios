package net.minecraft;

/** FACADE SharedConstants: the game version Horizon implements. */
public final class SharedConstants {
    private SharedConstants() {}
    public static WorldVersion getCurrentVersion() { return DetectedVersion.BUILT_IN; }
    public static int getProtocolVersion() { return 770; }
}
