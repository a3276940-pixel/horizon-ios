package net.minecraft.world.level.lighting;

import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.world.level.chunk.DataLayer;

/** FACADE LayerLightEventListener: per-layer light queries used by Level.getBrightness. */
public interface LayerLightEventListener extends LightEventListener {
    DataLayer getDataLayerData(SectionPos pos);

    int getLightValue(BlockPos pos);
}
