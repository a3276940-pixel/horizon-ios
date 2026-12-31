package net.minecraft.world.level.dimension;

import dev.horizon.facade.HorizonWorld;
import net.minecraft.util.Mth;

/** FACADE DimensionType: dimension shape follows the last world snapshot (min Y, height, sky/ceiling). */
public record DimensionType() {
    public boolean hasSkyLight() { return HorizonWorld.skylightOr(true); }
    public boolean hasCeiling() { return HorizonWorld.ceilingOr(false); }
    public boolean ultraWarm() { return false; }
    public boolean natural() { return true; }
    public double coordinateScale() { return 1.0; }
    public boolean bedWorks() { return !HorizonWorld.ceilingOr(false); }
    public boolean respawnAnchorWorks() { return HorizonWorld.ceilingOr(false); }
    public int minY() { return HorizonWorld.minYOr(-64); }
    public int height() { return HorizonWorld.heightOr(384); }
    public int logicalHeight() { return HorizonWorld.logicalHeightOr(384); }
    public float ambientLight() { return HorizonWorld.ambientLightOr(0.0F); }
    public boolean piglinSafe() { return false; }
    public boolean hasRaids() { return true; }
    public int monsterSpawnBlockLightLimit() { return 0; }
    public boolean hasFixedTime() { return false; }
    public float timeOfDay(long dayTime) {
        double d = Mth.frac((double) dayTime / 24000.0 - 0.25);
        double e = 0.5 - Math.cos(d * Math.PI) / 2.0;
        return (float) ((d * 2.0 + e) / 3.0);
    }
}
