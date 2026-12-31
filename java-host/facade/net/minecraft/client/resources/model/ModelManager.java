package net.minecraft.client.resources.model;

import dev.horizon.facade.HorizonBlockModel;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Supplier;
import net.minecraft.client.color.block.BlockColors;
import net.minecraft.client.renderer.SpecialBlockModelRenderer;
import net.minecraft.client.renderer.block.BlockModelShaper;
import net.minecraft.client.renderer.block.model.BlockStateModel;
import net.minecraft.client.renderer.texture.TextureAtlas;
import net.minecraft.client.renderer.texture.TextureManager;
import net.minecraft.resources.ResourceLocation;

/**
 * FACADE ModelManager: owns the block model shaper and the special block model renderer.
 * Vanilla bakes models here; the facade builds {@link HorizonBlockModel}s lazily from block states.
 */
public class ModelManager {
    private final BlockModelShaper blockModelShaper;
    private final Supplier<SpecialBlockModelRenderer> specialRenderer;
    private final BlockStateModel missingBlockStateModel;
    private final Map<ResourceLocation, TextureAtlas> atlases = new ConcurrentHashMap<>();

    public ModelManager() {
        this(null, new BlockColors(), 0);
    }

    public ModelManager(TextureManager textureManager, BlockColors blockColors, int maxMipmapLevels) {
        this.blockModelShaper = new BlockModelShaper(this);
        SpecialBlockModelRenderer renderer = new SpecialBlockModelRenderer(Map.of());
        this.specialRenderer = () -> renderer;
        this.missingBlockStateModel = new HorizonBlockModel(null);
    }

    public BlockStateModel getMissingBlockStateModel() {
        return this.missingBlockStateModel;
    }

    public BlockModelShaper getBlockModelShaper() {
        return this.blockModelShaper;
    }

    public TextureAtlas getAtlas(ResourceLocation location) {
        ResourceLocation key = location != null ? location : TextureAtlas.LOCATION_BLOCKS;
        TextureAtlas atlas = this.atlases.get(key);
        if (atlas == null) {
            atlas = new TextureAtlas(key);
            TextureAtlas previous = this.atlases.putIfAbsent(key, atlas);
            if (previous != null) atlas = previous;
        }
        return atlas;
    }

    public Supplier<SpecialBlockModelRenderer> specialBlockModelRenderer() {
        return this.specialRenderer;
    }
}
