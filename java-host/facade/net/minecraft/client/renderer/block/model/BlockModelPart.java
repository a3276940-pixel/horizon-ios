package net.minecraft.client.renderer.block.model;

import java.util.List;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.core.Direction;

/**
 * FACADE BlockModelPart: one renderable part of a {@link BlockStateModel}. Like vanilla's baked quad
 * collection, {@code getQuads(direction)} returns the quads that can be culled against that face
 * direction, and {@code getQuads(null)} returns the unculled (inset/always-drawn) quads. Renderers draw
 * every direction plus {@code null}.
 */
public interface BlockModelPart {
    List<BakedQuad> getQuads(Direction face);

    boolean useAmbientOcclusion();

    TextureAtlasSprite particleIcon();
}
