package net.minecraft.client.renderer.block.model;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.util.RandomSource;

/**
 * FACADE BlockStateModel: the baked model interface (a model collects one or more parts; each part
 * exposes per-direction cull quads via {@code getQuads(direction)} and unculled quads via
 * {@code getQuads(null)}).
 */
public interface BlockStateModel {
    void collectParts(RandomSource random, List<BlockModelPart> parts);

    default List<BlockModelPart> collectParts(RandomSource random) {
        List<BlockModelPart> list = new ArrayList<>();
        this.collectParts(random, list);
        return list;
    }

    TextureAtlasSprite particleIcon();
}
