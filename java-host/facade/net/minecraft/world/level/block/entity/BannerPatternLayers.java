package net.minecraft.world.level.block.entity;

import java.util.List;
import net.minecraft.core.Holder;
import net.minecraft.world.item.DyeColor;

/**
 * FACADE BannerPatternLayers: a banner's pattern layers (pattern holder + dye colour), bottom first.
 * Records like their vanilla counterparts so the facade classes keep the vanilla superclass and
 * constructor bytecode (the previous plain classes failed verification against java.lang.Record).
 */
public record BannerPatternLayers(List<Layer> layers) {
    public static final BannerPatternLayers EMPTY = new BannerPatternLayers(List.of());

    public BannerPatternLayers {
        layers = layers == null ? List.of() : List.copyOf(layers);
    }

    public List<Layer> layers() { return this.layers; }

    public BannerPatternLayers removeLast() {
        return this.layers.isEmpty() ? this
            : new BannerPatternLayers(this.layers.subList(0, this.layers.size() - 1));
    }

    @Override public String toString() { return "BannerPatternLayers[layers=" + this.layers + "]"; }

    /** One pattern layer. */
    public record Layer(Holder<BannerPattern> pattern, DyeColor color) {
        public Layer {
            color = color != null ? color : DyeColor.WHITE;
        }
    }
}
