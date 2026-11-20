package net.minecraft;

import java.util.Date;
import net.minecraft.server.packs.PackType;
import net.minecraft.world.level.storage.DataVersion;

/** FACADE DetectedVersion: the game version Horizon implements. */
public class DetectedVersion implements WorldVersion {
    public static final WorldVersion BUILT_IN = new DetectedVersion();
    private DetectedVersion() {}
    public static WorldVersion tryDetectVersion() { return BUILT_IN; }
    @Override public String getId() { return "1.21.5"; }
    @Override public String getName() { return "1.21.5"; }
    @Override public DataVersion getDataVersion() { return null; }
    @Override public int getProtocolVersion() { return 770; }
    @Override public int getPackVersion(PackType t) { return t == PackType.CLIENT_RESOURCES ? 55 : 71; }
    @Override public Date getBuildTime() { return new Date(0L); }
    @Override public boolean isStable() { return true; }
}
