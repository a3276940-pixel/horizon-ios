package net.minecraft.world.level.chunk;

import java.util.function.BiConsumer;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.lighting.ChunkSkyLightSources;

/** FACADE LightChunk: the block-source view the light engine asks a chunk for. */
public interface LightChunk extends BlockGetter {
    void findBlockLightSources(BiConsumer<BlockPos, BlockState> consumer);

    ChunkSkyLightSources getSkyLightSources();
}
