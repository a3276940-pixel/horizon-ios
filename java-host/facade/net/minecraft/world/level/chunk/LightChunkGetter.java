package net.minecraft.world.level.chunk;

import net.minecraft.core.SectionPos;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.LightLayer;

/** FACADE LightChunkGetter: what a LevelLightEngine reads chunks and the level through. */
public interface LightChunkGetter {
    LightChunk getChunkForLighting(int chunkX, int chunkZ);

    default void onLightUpdate(LightLayer layer, SectionPos pos) {}

    BlockGetter getLevel();
}
