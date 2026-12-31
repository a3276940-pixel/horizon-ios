package net.minecraft.client.renderer.block;

import dev.horizon.facade.HorizonBlockModel;
import dev.horizon.facade.HorizonModels;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.client.renderer.block.model.BlockStateModel;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.client.resources.model.ModelManager;
import net.minecraft.world.level.block.state.BlockState;

/**
 * FACADE BlockModelShaper: per-state model cache. States are turned into {@link HorizonBlockModel}
 * lazily on first use (on whichever schematic/chunk worker thread asks first), so concurrent lookups
 * are safe.
 */
public class BlockModelShaper {
    private final Map<BlockState, BlockStateModel> modelByStateCache = new ConcurrentHashMap<>();
    private final ModelManager modelManager;
    private volatile long horizonModelGeneration = -1;

    public BlockModelShaper(ModelManager modelManager) {
        this.modelManager = modelManager != null ? modelManager : new ModelManager();
    }

    public TextureAtlasSprite getParticleIcon(BlockState state) {
        BlockStateModel model = this.getBlockModel(state);
        TextureAtlasSprite sprite = model != null ? model.particleIcon() : null;
        return sprite != null ? sprite : TextureAtlasSprite.horizon$of(null);
    }

    public BlockStateModel getBlockModel(BlockState state) {
        long generation = HorizonModels.version();
        if (generation != this.horizonModelGeneration) {
            this.horizonModelGeneration = generation;
            this.modelByStateCache.clear();
        }
        if (state != null) {
            BlockStateModel model = this.modelByStateCache.get(state);
            if (model == null) {
                try {
                    BlockStateModel created = new HorizonBlockModel(state);
                    BlockStateModel previous = this.modelByStateCache.putIfAbsent(state, created);
                    model = previous != null ? previous : created;
                } catch (Throwable ignored) {
                    model = null;
                }
            }
            if (model != null) return model;
        }
        BlockStateModel missing = this.modelManager.getMissingBlockStateModel();
        return missing != null ? missing : new HorizonBlockModel(null);
    }

    public ModelManager getModelManager() {
        return this.modelManager;
    }

    public void replaceCache(Map<BlockState, BlockStateModel> cache) {
        this.modelByStateCache.clear();
        if (cache != null) {
            try {
                this.modelByStateCache.putAll(cache);
            } catch (Throwable ignored) {}
        }
    }
}
