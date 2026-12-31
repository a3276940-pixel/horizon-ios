package dev.horizon.facade;

import java.util.List;
import java.util.Map;
import net.minecraft.client.renderer.block.model.BakedQuad;
import net.minecraft.client.renderer.block.model.BlockModelPart;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.core.Direction;

/**
 * One renderable part of a {@link HorizonBlockModel} (one fed {@link HorizonModels.BakedModel}, or
 * the facade AABB fallback for non-fed states). Kept separate from the model class because vanilla
 * maps {@code BlockModelPart.particleIcon} and {@code BlockStateModel.particleIcon} to different
 * intermediary names, so a single class cannot implement both interfaces.
 */
final class HorizonBlockModelPart implements BlockModelPart {
    private final List<BakedQuad> allQuads;
    private final List<BakedQuad> unculledQuads;
    private final Map<Direction, List<BakedQuad>> cullQuads;
    private final TextureAtlasSprite particleIcon;
    private final boolean ambientOcclusion;

    HorizonBlockModelPart(List<BakedQuad> allQuads, List<BakedQuad> unculledQuads,
                          Map<Direction, List<BakedQuad>> cullQuads, TextureAtlasSprite particleIcon) {
        this(allQuads, unculledQuads, cullQuads, particleIcon, true);
    }

    HorizonBlockModelPart(List<BakedQuad> allQuads, List<BakedQuad> unculledQuads,
                          Map<Direction, List<BakedQuad>> cullQuads, TextureAtlasSprite particleIcon,
                          boolean ambientOcclusion) {
        this.allQuads = allQuads != null ? allQuads : List.of();
        this.unculledQuads = unculledQuads != null ? unculledQuads : List.of();
        this.cullQuads = cullQuads != null ? cullQuads : Map.of();
        this.particleIcon = particleIcon;
        this.ambientOcclusion = ambientOcclusion;
    }

    List<BakedQuad> allQuads() {
        return this.allQuads;
    }

    List<BakedQuad> quadsFor(Direction face) {
        if (face == null) return this.unculledQuads;
        List<BakedQuad> list = this.cullQuads.get(face);
        return list != null ? list : List.of();
    }

    @Override public List<BakedQuad> getQuads(Direction face) {
        return this.quadsFor(face);
    }

    @Override public boolean useAmbientOcclusion() {
        return this.ambientOcclusion;
    }

    @Override public TextureAtlasSprite particleIcon() {
        return this.particleIcon;
    }
}
