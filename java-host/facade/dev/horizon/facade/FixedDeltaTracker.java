package dev.horizon.facade;

import net.minecraft.client.DeltaTracker;

/** Partial tick supplied by Horizon each frame. */
public final class FixedDeltaTracker implements DeltaTracker {
    public float partialTick = 1.0F;
    @Override public float getGameTimeDeltaTicks() { return 1.0F; }
    @Override public float getGameTimeDeltaPartialTick(boolean ignoreFrozen) { return partialTick; }
    @Override public float getRealtimeDeltaTicks() { return 1.0F; }
}
